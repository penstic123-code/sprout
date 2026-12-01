//! 全局状态条：整个窗口唯一的一句安静的话，右上角、导航下面，哪一页都看得见（画在每页那个 Ui 里，layers.rs `run`）。
//! 两种：只有一句话（后台失败 `Reply::Failed`、打开时的提示），或"已…"加一枚撤销图标（点一下等于 Ctrl+Z，悬停出名字）。
//! 谁都不直接画它：外壳（window.rs）和页面只调 `show`；过一会儿自己消失（时长在主题 `[motion] notice_hold`），
//! 到点由页面把 `wake` 并进下一次重绘的时刻，条不会留在静止的屏上。各动作接不接"已…　撤销"，在各自的体验包里决定。

use std::time::{Duration, Instant};

use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Measure as _, Ui, font_of, id::Id as UiId};

use crate::measure::Measure;

/// 句子后面跟的图标：撤销（点一下等于 Ctrl+Z）或跳过去（页面自己接，`jump_clicked`）。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tail {
    Plain,
    Undo,
    Jump,
    /// 去设置（没有密钥也没装 Claude Code 时点"现在整理"）：聊天栏接（`settings_clicked`），打开设置页。
    Settings,
}

struct Shown {
    text: String,
    since: Instant,
    tail: Tail,
}

#[derive(Default)]
pub struct Notice(Option<Shown>);

fn id(name: &str) -> UiId {
    UiId::new("notice").part(name)
}

impl Notice {
    /// 说一句话（顶掉上一句）。undo 为真：旁边一枚撤销图标，点它 `undo_clicked` 为真，页面发一次撤销（"已…　撤销"）。
    pub fn show(&mut self, text: impl Into<String>, undo: bool) {
        self.say(text, if undo { Tail::Undo } else { Tail::Plain });
    }

    /// 说一句话并指定尾巴（"已加入　跳过去"用 `Tail::Jump`）。
    pub fn say(&mut self, text: impl Into<String>, tail: Tail) {
        self.0 = Some(Shown { text: text.into(), since: Instant::now(), tail });
    }

    /// 还要多久消失（页面并进下一次重绘的时刻）；没有条就是 None。
    pub fn wake(&self, theme: &Theme) -> Option<Duration> {
        let s = self.0.as_ref()?;
        Some(hold(theme).saturating_sub(s.since.elapsed()))
    }

    /// 这一帧点了撤销图标没有。
    pub fn undo_clicked(&self, events: &[Event]) -> bool {
        events.iter().any(|e| matches!(e, Event::Clicked(i) if *i == id("undo")))
    }

    /// 这一帧点了"跳过去"没有（哪页弹的条哪页接）。
    pub fn jump_clicked(events: &[Event]) -> bool {
        events.iter().any(|e| matches!(e, Event::Clicked(i) if *i == id("jump")))
    }

    /// 这一帧点了"去设置"没有（聊天栏收，各页都画同一条）。
    pub fn settings_clicked(events: &[Event]) -> bool {
        events.iter().any(|e| matches!(e, Event::Clicked(i) if *i == id("settings")))
    }

    /// 摆在窗口右上、导航条下面（跟白板右上那句旧状态句同一处）；到点就收。strip：导航那一条。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, strip: Rect, win: [f32; 2], d: f32, m: &mut Measure) {
        let Some(s) = &self.0 else { return };
        if s.since.elapsed() >= hold(theme) {
            self.0 = None;
            return;
        }
        let style = theme.ui_style("notice", &[]);
        let (gap, [w, h]) = (style.padding * d, [style.size[0] * d, style.size[1] * d]);
        let top = strip[3] + gap + h + gap / 2.0;
        let row = [win[0] - gap - w, top, win[0] - gap, top + h];
        // 字靠右（有撤销图标时贴在图标左边）：宽度量出来，字和图标是一整条，不散在两头。
        let (icon, hint) = (ui.size("icon_button"), theme.ui_style("input_hint", &[]));
        let tw = (m.width(&s.text, font_of(&hint.title, &theme.global.font), hint.title.size, hint.title.weight, hint.title.tracking) * d).ceil();
        let mut right = row[2];
        let button = match s.tail {
            Tail::Plain => None,
            Tail::Undo => Some(("undo", Icon::Undo)),
            Tail::Jump => Some(("jump", Icon::ChevronRight)),
            Tail::Settings => Some(("settings", Icon::Settings)),
        };
        if let Some((name, glyph)) = button {
            let at = [right - icon[0], row[1], right, row[1] + icon[1]];
            ui.icon_button(id(name), at, glyph, Flags::default());
            // 名字悬停才出，落在钮下面（小签的锚点在签的下边）。
            let tag = ui.size("toolbar_tag")[1];
            ui.hover_tag(id(name), at, [(at[0] + at[2]) / 2.0, at[3] + gap / 2.0 + tag], theme.toolbar.tag(name), "toolbar_tag", m);
            right = at[0] - gap / 2.0;
        }
        ui.label([(right - tw).max(row[0]), row[1], right, row[3]], &s.text, "input_hint");
    }
}

fn hold(theme: &Theme) -> Duration {
    Duration::from_secs_f64(theme.transition("notice_hold").secs())
}
