//! Embedded pictures are changed by a single undoable patch, never by overwriting an attachment.
use super::Worker;
use kb_domain::{Id, Import, Snapshot, markdown, media};
use std::{ops::Range, path::PathBuf};

pub enum PictureEdit {
    Width(f32),
    Move(usize),
    Delete,
    Replace(PathBuf),
    Crop([f32; 4]),
}

fn width(raw: &str, value: f32) -> Option<String> {
    let stem = raw.strip_suffix(')')?;
    let no_tag = stem
        .strip_suffix('"')
        .and_then(|s| s.rsplit_once(" \"sprout-width="))
        .filter(|(_, v)| v.parse::<u16>().is_ok())
        .map_or(stem, |(s, _)| s);
    let n = (value * 1000.).round().clamp(1., 1000.) as u16;
    let result = if n == 1000 {
        format!("{no_tag})")
    } else {
        format!("{no_tag} \"sprout-width={n}\")")
    };
    let orig = markdown::refs(raw);
    let check = markdown::refs(&result);
    (orig.len() == 1 && check.len() == 1 && check[0].src == (0..result.len()) && check[0].dest == orig[0].dest).then_some(result)
}

fn moved(body: &str, r: Range<usize>, at: usize) -> Option<String> {
    if !body.is_char_boundary(at) || (r.start..=r.end).contains(&at) {
        return None;
    }
    let (l, h) = if at < r.start { (at, r.start) } else { (r.end, at) };
    if body[l..h].trim().is_empty() {
        return None;
    }
    let mut result = body.to_owned();
    let mut cut = r.clone();
    let left = body[..r.start].trim_end_matches(['\n', '\r']).len();
    let right = body.len() - body[r.end..].trim_start_matches(['\n', '\r']).len();
    if right == body.len() {
        cut.start = left;
        cut.end = right
    } else if r.start == 0 || left < r.start {
        cut.end = right
    }
    let dest = if at > r.end { at.checked_sub(cut.len())? } else { at };
    result.replace_range(cut, "");
    let before = if dest == 0 || result[..dest].ends_with("\n\n") {
        ""
    } else if result[..dest].ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    let after = if dest == result.len() { "" } else { "\n\n" };
    result.insert_str(dest, &format!("{before}{}{after}", &body[r]));
    Some(result)
}

impl Worker {
    pub(super) fn edit_picture(&mut self, snap: &Snapshot, node: Id, body: &str, i: usize, edit: PictureEdit) -> Result<(), String> {
        if !snap.nodes.get(&node).is_some_and(|n| n.body == body) {
            return Err("笔记已更新，请重新选图".into());
        }
        let blocks = markdown::parse(body);
        let block = blocks.get(i).ok_or("图片位置已改变")?;
        let markdown::Kind::Image { dest } = &block.kind else {
            return Err("图片已改变".into());
        };
        let src = media::path(dest).ok_or("图片路径无效")?;
        let nth = blocks[..i].iter().rev().take_while(|b| b.src == block.src).count();
        let link = markdown::refs(&body[block.src.clone()])
            .into_iter()
            .filter(|r| r.embed)
            .nth(nth)
            .filter(|r| r.dest == *dest)
            .ok_or("请重新选图")?;
        let r = block.src.start + link.src.start..block.src.start + link.src.end;
        let raw = &body[r.clone()];
        let mut result = body.to_owned();
        match edit {
            PictureEdit::Move(at) => {
                let Some(s) = moved(body, r, at) else { return Ok(()) };
                result = s;
            }
            PictureEdit::Delete => {
                if body[block.src.clone()].trim() == raw {
                    let mut cut = block.src.clone();
                    if let Some(next) = blocks.get(i + 1) {
                        cut.end = next.src.start
                    } else {
                        cut.start = body[..cut.start].trim_end_matches(['\n', '\r']).len();
                    }
                    result.replace_range(cut, "");
                } else {
                    result.replace_range(r, "");
                }
            }
            PictureEdit::Width(v) => result.replace_range(r, &width(raw, v).ok_or("这张图的 Markdown 标题不支持改宽度")?),
            op => {
                let store = self.engine.store();
                let file = match op {
                    PictureEdit::Replace(path) => {
                        image::image_dimensions(&path).map_err(|_| "无法读取新图片")?;
                        store.import_file(Import::Path(&path))
                    }
                    PictureEdit::Crop([l, t, h, b]) => {
                        let img = image::open(self.vault.join(src)).map_err(|_| "无法读取原图")?;
                        let w = img.width() as f32;
                        let height = img.height() as f32;
                        let (x, y) = ((l * w).floor() as u32, (t * height).floor() as u32);
                        let (x1, y1) = ((h * w).ceil() as u32, (b * height).ceil() as u32);
                        if x1 <= x || y1 <= y || x1 > img.width() || y1 > img.height() {
                            return Err("请重新框选裁剪区域".into());
                        }
                        let mut data = std::io::Cursor::new(Vec::new());
                        img.crop_imm(x, y, x1 - x, y1 - y)
                            .write_to(&mut data, image::ImageFormat::Png)
                            .map_err(|_| "无法保存裁剪图")?;
                        store.import_file(Import::Bytes {
                            name: "裁剪.png",
                            data: data.get_ref(),
                        })
                    }
                    _ => unreachable!(),
                }
                .map_err(|e| e.to_string())?;
                let new = media::line(&file, &block.plain());
                let scale = kb_scene::page::photo::width_scale(raw);
                result.replace_range(r, &width(&new, scale).unwrap_or(new));
            }
        }
        if result == body || self.typed("patch", serde_json::json!({"node":node,"body":result}), false) {
            Ok(())
        } else {
            Err("图片修改未保存".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn move_preserves_other_blocks() {
        let a = "甲\n\n![](a.png)\n\n乙";
        let i = a.find('!').unwrap();
        let r = i..i + "![](a.png)".len();
        assert_eq!(moved(a, r.clone(), 0).unwrap(), "![](a.png)\n\n甲\n\n乙");
        assert_eq!(moved(a, r.clone(), a.len()).unwrap(), "甲\n\n乙\n\n![](a.png)");
        assert!(moved(a, r, a.find('乙').unwrap()).is_none());
    }
    #[test]
    fn resized_link_round_trips() {
        let s = "![图](<../files/图 1.png>)";
        let n = width(s, 0.5).unwrap();
        assert_eq!(kb_scene::page::photo::width_scale(&n), 0.5);
        assert_eq!(media::first(s), media::first(&n));
        assert_eq!(width(&width(&n, 0.3).unwrap(), 1.).unwrap(), s);
    }
}
