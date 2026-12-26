//! 命令 attach：文件变卡、文件插进笔记，全程序唯一的入口（design/canvas-objects.md「交互」）。
//! 先经 `Store::import_file` 把文件复制进 files/（同名同内容复用那份，重复做无害），再出改动：
//! 建一篇照片 / 录音 / 视频笔记（正文一行指向 ../files/ 的图片行），给了 pos 就同时摆上白板，不给就进收集盒；
//! 给了 into 就不建卡，往那篇笔记里插一行。改动是一次写入、一次撤销；撤销不删 files/ 里的文件（原始材料不删）。

use std::path::Path;

use kb_domain::{markdown, media::{self, Media}, Change, Import, Node, Note, Status};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_or_given, notes::{node_id, note_of}};

use super::place::put;

pub struct Attach;

#[derive(Deserialize)]
struct Args {
    file: String,
    pos: Option<[f64; 2]>,
    region: Option<String>,
    parent: Option<String>,
    /// 实例尺寸：界面按画面比例算好（只读了文件头）；不写用皮肤的默认大小。
    size: Option<[f64; 2]>,
    #[serde(default)]
    caption: String,
    into: Option<Into>,
    /// 新卡的 id（导入按文件时间生成的 ULID）；不写新生成。
    id: Option<String>,
    /// 新卡的状态：记录和投递口是草稿（默认），库外批量导入是 confirmed（design/inbox.md 5.3）。
    #[serde(default)]
    status: Status,
}

#[derive(Deserialize)]
struct Into {
    note: String,
    /// 插在第几块（从 0 数）后面；不写或超出就接在最后。
    after_block: Option<usize>,
}

impl Command for Attach {
    fn name(&self) -> &'static str {
        "attach"
    }

    fn schema(&self) -> Value {
        obj(
            "把图片、音频、视频复制进库建成卡（给 pos 摆上白板，否则进收集盒）；给 into 则往已有笔记插一行。返回卡或笔记 id。",
            &[
                ("file", string("文件的完整路径")),
                ("pos", pair("中心位置 [x, y]；不写就只建卡、进收集盒")),
                ("region", id("白板（区域、子白板或地图的 id 或名字），不写放用户眼前那块")),
                ("parent", id("放进哪个框（框的实例 id），pos 是框里的局部坐标")),
                ("size", pair("尺寸 [w, h]，可省略")),
                ("caption", string("说明文字（图片的替代文字），可省略")),
                ("id", string("指定新卡的 id（26 位 ULID，库里还没有的），可省略")),
                ("status", one_of("新卡的状态，默认 draft", &["draft", "confirmed"])),
                ("into", obj("插进这篇笔记，不建新卡", &[("note", id("笔记 id 或标题")), ("after_block", integer("插在第几块后面（从 0 数），不写接在最后"))], &["note"])),
            ],
            &["file"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let path = Path::new(&a.file);
        let media = path.file_name().and_then(|n| Media::of(&n.to_string_lossy())).ok_or("只收图片、音频、视频文件")?;
        if let Some(into) = &a.into {
            // 先查目标再复制：找不到笔记就不往 files/ 里放东西。
            node_id(cx.snap, &into.note)?;
        }
        let name = cx.store.import_file(Import::Path(path)).map_err(|e| e.to_string())?;
        let line = media::line(&name, &a.caption);
        if let Some(into) = a.into {
            let id = node_id(cx.snap, &into.note)?;
            let before = note_of(cx.snap, id);
            let mut after = before.clone();
            after.node.body = insert(&before.node.body, into.after_block, &line);
            return Ok(Plan::write(vec![Change::Note { before: Some(before), after: Some(after) }], json!({ "id": id, "file": name })));
        }
        let id = new_or_given(cx.snap, a.id.as_deref())?;
        let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
        let title = if a.caption.trim().is_empty() { stem.to_string() } else { a.caption.trim().to_string() };
        let node = Node { id, kind: media.kind().into(), status: a.status, title, body: line, aliases: vec![] };
        let mut changes = vec![Change::Note { before: None, after: Some(Note { node, relations: vec![], props: vec![] }) }];
        let mut out = json!({ "id": id, "file": name });
        if let Some(pos) = a.pos {
            let (space, made) = crate::target::space(cx, a.region.as_deref(), a.parent.as_deref())?;
            let (placed, inst) = put(cx, id, space, pos, a.size, None)?;
            changes.extend(made.into_iter().chain(placed));
            out["instance"] = json!(inst);
            out["region"] = json!(space.region());
        }
        Ok(Plan::write(changes, out))
    }
}

/// 正文里第 after 块后面插一行（前后各空一行，自成一块）；None 或超出接在最后。
fn insert(body: &str, after: Option<usize>, line: &str) -> String {
    let blocks = markdown::parse(body);
    let at = after.and_then(|i| blocks.get(i)).map_or(body.trim_end().len(), |b| b.src.end);
    let (head, tail) = body.split_at(at);
    let head = head.trim_end();
    let tail = tail.trim_start();
    let sep = if head.is_empty() { "" } else { "\n\n" };
    if tail.is_empty() { format!("{head}{sep}{line}\n") } else { format!("{head}{sep}{line}\n\n{tail}") }
}

#[cfg(test)]
mod tests {
    use super::insert;

    #[test]
    fn insert_after_block() {
        assert_eq!(insert("一\n\n二", Some(0), "![](<../files/a.png>)"), "一\n\n![](<../files/a.png>)\n\n二");
        assert_eq!(insert("一", None, "L"), "一\n\nL\n");
        assert_eq!(insert("", Some(3), "L"), "L\n");
    }
}
