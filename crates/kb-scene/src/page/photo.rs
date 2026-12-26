//! 页上的照片（design/editor.md「插入图片」、restyle-v3.md 2.4 满版照片）：图比版心左右各宽出 bleed，
//! 裁成圆角（sheet::photo），竖图按高不超过窗口高 × max_h 收窄、居中。照片下一行小字是说明（Markdown 的 alt）。
//! 图位先铺纸的桌面色 fill2：图在后台解码（kb-render images.rs），解好之前、文件读不到时这一块正中画淡墨的图片线图（同白板上的照片卡，slots.rs `placeholder`）；比例在 doc.rs 按文件头先定，解好时版面不跳。

use kb_domain::media::Media;

use super::{Col, doc::Photo, fill, frame, line, text};
use crate::{draw::{Prim, Rect, contains}, painter::Painter, sheet};

/// 可移植的 Markdown 图片标题。其余标题一律保持原样。
pub fn width_scale(s: &str) -> f32 {
    s.trim_end().strip_suffix("\")").and_then(|x| x.rsplit_once(" \"sprout-width="))
        .and_then(|(_, n)| n.parse::<u16>().ok()).filter(|v| (1..=1000).contains(v))
        .map_or(1., |n| f32::from(n) / 1000.)
}

/// 悬停在图片/音视频块上时右上角画圆形删除钮（×），并把热区记进 c.photo_del。
fn media_buttons(p: &mut Painter, c: &Col, rect: Rect, image: Option<&std::sync::Arc<str>>) {
    if p.dry {
        return;
    }
    let d = c.d;
    let h = rect[3] - rect[1];
    let sz = (c.r.check_box * d * 2.0).min(h);
    let gap = (c.r.todo_gap * d).min((h - sz) / 2.0).max(0.0);
    let btn = [rect[2] - gap - sz, rect[1] + gap, rect[2] - gap, rect[1] + gap + sz];
    c.photo_del.set(Some(btn));
    let copy = [btn[0] - gap - sz, btn[1], btn[0] - gap, btn[3]];
    let image = image.filter(|_| copy[0] >= rect[0] + gap);
    if let Some(src) = image {
        c.media_open.set(Some((copy, src.clone(), Media::Image)));
    }
    let hovered = c.pointer.is_some_and(|pt| contains(rect, pt));
    if !hovered {
        return;
    }
    fill(p, btn, sz / 2.0, c.paper.rule.color);
    let q = sz / 2.0 / 2.0;
    let [x0, y0, x1, y1] = [btn[0] + q, btn[1] + q, btn[2] - q, btn[3] - q];
    let w = c.r.check_width * d;
    if image.is_some() {
        fill(p, copy, sz / 2.0, c.paper.rule.color);
        let x = copy[0] + q;
        let y = copy[1] + q;
        let step = q / 2.0;
        let edge = q * 2.0;
        line(p, vec![[x, y + edge - step], [x, y], [x + edge - step, y]], c.paper.fill, w);
        frame(p, [x + step, y + step, x + edge, y + edge], c.paper.fill, w);
    }
    line(p, vec![[x0, y0], [x1, y1]], c.paper.fill, w);
    line(p, vec![[x1, y0], [x0, y1]], c.paper.fill, w);
}

/// 从 y 起放一张照片或音视频附件块，返回高度（含说明）。
pub fn paint(p: &mut Painter, c: &Col, ph: &Photo, alt: &str, y: f32) -> f32 {
    if let Some(Media::Audio) = ph.media {
        let d = c.d;
        let [px, py] = c.r.code_pad.map(|v| v * d);
        let gap = c.r.todo_gap * d;
        let btn_sz = c.t.body.line(d);
        let snd = ph.src.as_deref().map(|s| c.sounds.of_src(s)).unwrap_or_default();
        let active_playing = snd.at.is_some() && !snd.paused;
        let title = if alt.is_empty() { ph.name.clone() } else { format!("{alt} ({})", ph.name) };
        let time_str = match (snd.shape, snd.at) {
            (Some(sh), Some(at)) => format!("{} / {}", crate::skins::wave::format_time(at.clamp(0.0, 1.0) * sh.secs), crate::skins::wave::format_time(sh.secs)),
            (Some(sh), None) => crate::skins::wave::format_time(sh.secs),
            _ => String::new(),
        };
        let label = if time_str.is_empty() {
            format!("音频 · {title}")
        } else {
            format!("{title}   {time_str}")
        };
        let text_x = c.x + px + btn_sz + gap;
        let text_w = (c.x + c.w - px - text_x).max(d);
        let dry = std::mem::replace(&mut p.dry, true);
        let th = text(p, &label, &c.t.body, text_x, y + py, text_w);
        p.dry = dry;
        let row1_h = th.max(btn_sz);
        let track_h = c.t.small.line(d);
        let total_h = py + row1_h + gap + track_h + py;
        let rect = [c.x, y, c.x + c.w, y + total_h];
        let r = (c.print.radius * d).min((rect[3] - rect[1]) / 2.0);
        if !p.dry {
            p.out.push(Prim::Fill { rect, radius: r, corner: sheet::corner(c.paper.corner, r, rect, p.corner_min), color: c.paper.fill2.alpha(p.opacity) });
        }
        frame(p, rect, c.paper.edge.color, c.paper.edge.width * d);
        // 顶行：左侧播放/暂停圆钮 + 名称与时间
        let btn_y = y + py + (row1_h - btn_sz) / 2.0;
        let btn_r = [c.x + px, btn_y, c.x + px + btn_sz, btn_y + btn_sz];
        if !p.dry {
            crate::skins::wave::draw_play_button(p, btn_r, active_playing, c.paper.accent, c.paper.title.color, c.paper.fill);
        }
        text(p, &label, &c.t.body, text_x, y + py + (row1_h - th) / 2.0, text_w);
        // 底行：波形 / 独立进度条（支持点击与横向拖动跳转进度）
        let track_y = y + py + row1_h + gap;
        let track_r = [c.x + px, track_y, c.x + c.w - px, track_y + track_h];
        let tw = (track_r[2] - track_r[0]).max(1.0);
        let cy = (track_r[1] + track_r[3]) / 2.0;
        let frac = snd.at.unwrap_or(0.0).clamp(0.0, 1.0);
        let knob_x = track_r[0] + tw * frac;
        if !p.dry {
            // 若已探测到波形峰值，沿进度条画出轻盈的小竖条波形；未探测或叠加处画出干净圆角进度轨道。
            let peaks = snd.shape.map_or(&[][..], |s| &s.peaks[..]);
            let rail_h = c.r.check_width * d * 2.0;
            let rail = [track_r[0], cy - rail_h / 2.0, track_r[2], cy + rail_h / 2.0];
            fill(p, rail, rail_h / 2.0, c.paper.edge.color);
            if peaks.len() >= 2 {
                let half_h = track_h / 2.0;
                let bar_w = (c.r.check_width * d).max(1.0);
                let n = peaks.len() - 1;
                for (idx, pk) in peaks.iter().enumerate() {
                    let bx = track_r[0] + tw * idx as f32 / n as f32;
                    let bh = (pk * half_h).max(rail_h / 2.0);
                    let col = if snd.at.is_some() && bx <= knob_x { c.paper.accent } else { c.paper.tag.color.with_alpha(0.5) };
                    fill(p, [bx - bar_w / 2.0, cy - bh, bx + bar_w / 2.0, cy + bh], bar_w / 2.0, col);
                }
            }
            if snd.at.is_some() {
                let played = [track_r[0], cy - rail_h / 2.0, knob_x.max(track_r[0] + rail_h), cy + rail_h / 2.0];
                fill(p, played, rail_h / 2.0, c.paper.accent);
                let kr = rail_h;
                fill(p, [knob_x - kr, cy - kr, knob_x + kr, cy + kr], kr, c.paper.accent);
            }
        }
        if !p.dry
            && let Some(src) = ph.src.as_ref()
        {
            let top_hit = [rect[0], rect[1], rect[2], track_y];
            c.media_open.set(Some((top_hit, src.clone(), Media::Audio)));
            c.audio_seek.set(Some((track_r, src.clone())));
        }
        media_buttons(p, c, rect, None);
        return total_h;
    }
    if let Some(Media::Video) = ph.media {
        let d = c.d;
        let [px, py] = c.r.code_pad.map(|v| v * d);
        let label = if alt.is_empty() { format!("视频 · {}", ph.name) } else { format!("视频 · {alt} ({})", ph.name) };
        let dry = std::mem::replace(&mut p.dry, true);
        let th = text(p, &label, &c.t.body, c.x + px, y + py, (c.w - px * 2.0).max(d));
        p.dry = dry;
        let rect = [c.x, y, c.x + c.w, y + th + py * 2.0];
        let r = (c.print.radius * d).min((rect[3] - rect[1]) / 2.0);
        if !p.dry {
            p.out.push(Prim::Fill { rect, radius: r, corner: sheet::corner(c.paper.corner, r, rect, p.corner_min), color: c.paper.fill2.alpha(p.opacity) });
        }
        frame(p, rect, c.paper.edge.color, c.paper.edge.width * d);
        text(p, &label, &c.t.body, c.x + px, y + py, (c.w - px * 2.0).max(d));
        if !p.dry
            && let Some(src) = ph.src.as_ref()
        {
            c.media_open.set(Some((rect, src.clone(), Media::Video)));
        }
        media_buttons(p, c, rect, None);
        return th + py * 2.0;
    }
    let (pr, d) = (c.print, c.d);
    let bleed = pr.bleed * d;
    let mut w = c.w + bleed * 2.0;
    let mut h = w / ph.aspect;
    let cap = c.screen_h * pr.max_h;
    if h > cap {
        (h, w) = (cap, cap * ph.aspect);
    }
    let full = w;
    w *= ph.scale;
    h *= ph.scale;
    let x = c.x + c.w / 2.0 - w / 2.0;
    let rect = [x, y, x + w, y + h];
    let r = (pr.radius * d).min(w / 2.0).min(h / 2.0);
    // 图位的底和照片同一个角形（纸的 corner）。
    let shape = [r, sheet::corner(c.paper.corner, r, rect, p.corner_min)];
    if !p.dry {
        p.out.push(Prim::Fill { rect, radius: r, corner: shape[1], color: c.paper.fill2.alpha(p.opacity) });
    }
    if p.dry {
    } else if ph.missing {
        crate::slots::placeholder(p, rect);
    } else if let Some(src) = ph.src.as_ref() {
        c.picture.set(Some((rect, full)));
        sheet::photo(p.out, rect, shape, src, p.opacity);
    }
    media_buttons(p, c, rect, ph.src.as_ref().filter(|_| !ph.missing));
    let mut total = h;
    if !alt.is_empty() {
        total += pr.caption_gap * d + text(p, alt, &c.t.small, c.x + pr.caption_x * d, rect[3] + pr.caption_gap * d, c.w);
    }
    total
}
