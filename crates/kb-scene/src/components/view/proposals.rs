//! 待确认画法（ui-redesign.md「主页规矩」提议；主页的"待确认"，配 `waiting` 来源）：一行 = 提议那句话 + 右边两颗圆钮（确认、不要）。
//! 点钮报 `Hit::Answer`，kb-app 发 accept / decline（只有用户本人点得到）；处理完的提议不在行里了（来源只出没点的）。
//! 点过的行往右淡出（`BuildCx::leave`，走多远在 `[component.view_leave]` size[0]），淡完 kb-app 才真发命令。
//! 圆钮的样子在 `[component.view_round]`：size 是直径，band 是里面图标的边长，strike 是图标的线。

use kb_domain::view::Show;

use crate::{
    components::Hit,
    draw::{Align, Rect},
    painter::Painter,
    sheet,
};

use super::{parts, Drawing, Vx};

pub struct Proposals;

/// 这一行淡出走了多少（0 = 没点过）。
fn leaving(vx: &Vx, row: &kb_domain::view::Row) -> f32 {
    vx.cx.leave.iter().find(|(m, i, _)| *m == row.id && Some(*i) == row.index).map_or(0.0, |l| l.2)
}

/// 一行的圆钮：（确认的格, 不要的格），不要在最右。
/// `d` 是圆钮直径（屏幕像素）。
fn buttons(vx: &Vx, d: f32, row: Rect) -> [Rect; 2] {
    let gap = vx.st.padding * vx.cx.k / 2.0;
    let y = (row[1] + row[3]) / 2.0 - d / 2.0;
    let no = [row[2] - d, y, row[2], y + d];
    let yes = [no[0] - gap - d, y, no[0] - gap, y + d];
    [yes, no]
}

/// 提议是哪种工具提的 → 行首的线描图标名。
fn kind_icon(tool: Option<&str>) -> Option<&'static str> {
    Some(match tool? {
        "merge" => "copy",
        "supersede" => "swap",
        "propose_topic" => "folder_move",
        _ => return None,
    })
}

impl Drawing for Proposals {
    fn show(&self) -> Show {
        Show::Proposals
    }

    fn paint(&self, vx: &Vx, p: &mut Painter, hits: &mut Vec<(Rect, Hit)>) {
        let (st, k) = (vx.st, p.k);
        let round = vx.cx.theme.component_style(kb_domain::view::KIND, "round");
        let base = p.opacity;
        let (b, pitch) = (vx.body, parts::pitch(st, k));
        let (n, more) = parts::fit(b, pitch, vx.feed.rows.len());
        let half = round.band * k / 2.0;
        let shift = vx.cx.theme.component_style(kb_domain::view::KIND, "leave").size[0] * k;
        for (i, row) in vx.feed.rows[..n].iter().enumerate() {
            let y = b[1] + i as f32 * pitch;
            let gone = leaving(vx, row);
            // 走了 gone：整行右移、变淡；分隔线不动（行没了它才跟着上移）。
            p.opacity = base * (1.0 - gone);
            let dx = shift * gone;
            let line = [b[0] + dx, y, b[2] + dx, y + pitch];
            let sub = i as u32 * 4;
            if i > 0 {
                p.opacity = base;
                parts::sep(p, st, b[0], b[2], y, sub);
                p.opacity = base * (1.0 - gone);
            }
            let [yes, no] = buttons(vx, round.size[0] * k, line);
            // 淡出中的行不再收点击。
            if gone == 0.0
                && let Some(index) = row.index
            {
                hits.extend([(yes, Hit::Answer(row.id, index, true)), (no, Hit::Answer(row.id, index, false))]);
            }
            // 关系用不同图标区分（合并、取代、归入主题）；没认出的工具不画。
            let lead = kind_icon(row.tool.as_deref()).map_or(0.0, |name| {
                let size = half * 2.0;
                p.doodle(name, [line[0], y + (pitch - size) / 2.0], size, round.strike.color, round.fill, None, round.strike.width * k);
                size + st.padding * k / 2.0
            });
            p.title(&row.title, &st.body, line[0] + lead, parts::text_top(&st.body, k, y, pitch), (yes[0] - line[0] - lead - st.padding * k).max(0.0), Align::Start, 1.0);
            for (r, tick) in [(yes, true), (no, false)] {
                sheet::paint(p, r, &round, round.fill);
                // 勾 / 叉是主题里的线描图标，占 band 见方、居中。
                let at = [(r[0] + r[2]) / 2.0 - half, (r[1] + r[3]) / 2.0 - half];
                p.doodle(if tick { "check" } else { "close" }, at, half * 2.0, round.strike.color, round.fill, None, round.strike.width * k);
            }
        }
        p.opacity = base;
        if more {
            let y = b[1] + n as f32 * pitch;
            p.text(&parts::more(vx.feed.rows.len() - n), &st.tag, b[0], parts::text_top(&st.tag, k, y, pitch), b[2] - b[0], Align::Start, 1.0);
        }
    }
}
