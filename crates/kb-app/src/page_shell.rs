//! 沉浸编辑页纸外的外壳（design/ui-redesign.md「编辑页规矩」）：左上返回 + 路径、右上"⋯"、纸底一行状态（已保存、字数；
//! 收集盒的新纸换成三颗记录钮：图片、语音、附件）。纸和桌面在 page_view.rs，这里只摆控件、把点了什么变成意图。
//! 摆放每样一个函数（`back`、`more`、`foot`、`pen`），输入窗口和纸的矩形，数全在主题 [ui.page]；主人改布局时只动这几个函数。
//! 画笔条（page_pen.rs）也在这里摆：纸下居中，能拖开。

use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Measure as _, Ui, font_of, id::Id as UiId};

use crate::measure::Measure;

/// 外壳上点了什么。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Back,
    More,
    Record(Record),
}

/// 新纸底下的三颗记录钮。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Record {
    Image,
    Voice,
    File,
}

const RECORDS: [(Record, Icon, &str); 3] = [(Record::Image, Icon::Image, "image"), (Record::Voice, Icon::Mic, "voice"), (Record::File, Icon::Clip, "file")];

fn id(part: &str) -> UiId {
    UiId::new("page_shell").part(part)
}

/// 左上的返回钮（圆钮 [ui.round_button]）：离窗口左、上 bar。
pub fn back(theme: &Theme, d: f32) -> Rect {
    let (r, [w, h]) = (&theme.ui.page, theme.ui_style("round_button", &[]).size.map(|v| v * d));
    let (x, y) = (r.bar[0] * d, r.bar[1] * d);
    [x, y, x + w, y + h]
}

/// 右上的"⋯"：和返回钮同一行，离窗口右边 bar[0]。
pub fn more(theme: &Theme, win: [f32; 2], d: f32) -> Rect {
    let b = back(theme, d);
    let w = b[2] - b[0];
    [win[0] - b[0] - w, b[1], win[0] - b[0], b[3]]
}

/// 纸底的状态行：左右对齐纸上的版心（纸的矩形 paper 去掉 pad[0]），底离窗口底 foot，高取 [ui.page_status]。
pub fn foot(theme: &Theme, paper: Rect, win: [f32; 2], d: f32) -> Rect {
    let (r, h) = (&theme.ui.page, theme.ui_style("page_status", &[]).size[1] * d);
    let bottom = win[1] - r.foot * d;
    [paper[0] + r.pad[0] * d, bottom - h, paper[2] - r.pad[0] * d, bottom]
}

/// 页上的画笔条（大小 size）：纸下居中，坐在状态行上面、隔 [ui.page_pen] padding；再挪拖开的位移 offset，整条留在窗口里。
pub fn pen(theme: &Theme, paper: Rect, win: [f32; 2], size: [f32; 2], offset: [f32; 2], d: f32) -> Rect {
    let row = foot(theme, paper, win, d);
    let gap = theme.ui_style("page_pen", &[]).padding * d;
    let x = ((paper[0] + paper[2] - size[0]) / 2.0 + offset[0]).clamp(0.0, (win[0] - size[0]).max(0.0));
    let y = (row[1] - gap - size[1] + offset[1]).clamp(0.0, (win[1] - size[1]).max(0.0));
    [x, y, x + size[0], y + size[1]]
}

/// 这一帧外壳上写什么。path：路径每段的名字；inbox：收集盒的新纸（路径前一个黄点，状态行右边是记录钮）；
/// status：状态行左边那句（空 = 不写）；count：右边的字数。
pub struct Shell<'a> {
    pub path: &'a [String],
    pub inbox: bool,
    pub status: &'a str,
    pub count: &'a str,
}

#[derive(Default)]
pub struct PageShell {
    measure: Measure,
}

impl PageShell {
    /// 摆外壳的控件（编辑页那一层里，纸画完之后）。paper：纸此刻的矩形。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, win: [f32; 2], paper: Rect, d: f32, s: &Shell) {
        let b = back(theme, d);
        ui.icon_button_as(id("back"), b, Icon::ChevronLeft, "round_button", Flags::default());
        let names: Vec<&str> = s.path.iter().map(String::as_str).collect();
        ui.path([b[2] + theme.ui.page.bar_gap * d, (b[1] + b[3]) / 2.0], &names, s.inbox, &mut self.measure);
        ui.icon_button_as(id("more"), more(theme, win, d), Icon::More, "round_button", Flags::default());
        let row = foot(theme, paper, win, d);
        ui.label(row, s.status, "page_status");
        if s.inbox {
            // 三颗记录钮从版心右边往左排。
            let [w, h] = ui.size("page_record").map(|v| v * d);
            let (gap, mid) = (theme.ui.page.foot_gap * d, (row[1] + row[3]) / 2.0);
            for (k, (_, icon, name)) in RECORDS.iter().rev().enumerate() {
                let x1 = row[2] - k as f32 * (w + gap);
                ui.icon_button_as(id(name), [x1 - w, mid - h / 2.0, x1, mid + h / 2.0], *icon, "page_record", Flags::default());
            }
        } else if !s.count.is_empty() {
            // 字数贴版心右边：量出宽再从右边往左摆（label 只会左对齐）；多给一个记录钮间距，舍入差不截字。
            let t = theme.ui_style("page_status", &[]).title;
            let w = self.measure.width(s.count, font_of(&t, &theme.global.font), t.size, t.weight, t.tracking) * d;
            ui.label([row[2] - w, row[1], row[2] + theme.ui.page.foot_gap * d, row[3]], s.count, "page_status");
        }
    }

    /// 这一帧外壳上点了什么（kb-ui 的事件在摆完之后才有）。
    pub fn handle(events: &[Event]) -> Option<Intent> {
        events.iter().find_map(|e| {
            let Event::Clicked(i) = *e else { return None };
            if i == id("back") {
                Some(Intent::Back)
            } else if i == id("more") {
                Some(Intent::More)
            } else {
                RECORDS.iter().find(|(_, _, n)| i == id(n)).map(|(r, _, _)| Intent::Record(*r))
            }
        })
    }
}
