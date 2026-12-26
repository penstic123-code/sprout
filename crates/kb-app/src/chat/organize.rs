//! 顶栏整理钮（view.rs `organize_button`）此刻的状态：空闲（星芒）→ 在跑（星芒慢慢明暗，点了开小面板看到哪一步、做了什么、可停止）
//! → 跑完（对勾，点了在同一块小面板里看结果；失败写原因）→ 看过（小面板收起）回到星芒。从不自己弹出任何东西。
//! 进度和结果由整理线程推来（organize_event.rs → `Reply::Organize` → `event`）；只存显示要的几样，不存会话。

use kb_ai::{Act, OrganizeStep};
use kb_domain::Id;
use kb_ui::Icon;

use crate::organize_event::{Event, Summary};

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Running(OrganizeStep),
    Done(Summary),
    Failed(String),
}

/// 结果行点了去哪：一张卡，或「整理」会话（待确认的项在那里点确认）。
pub enum Go {
    Card(Id),
    Log,
}

#[derive(Default)]
pub struct Organize {
    phase: Phase,
    /// 这一轮每类事做了几次（按第一次出现的先后）。
    did: Vec<(Act, usize)>,
    /// 小面板开着。
    pub open: bool,
}

impl Organize {
    pub fn event(&mut self, e: Event) {
        match e {
            Event::Step(s) => {
                if !self.running() {
                    self.did.clear();
                }
                self.phase = Phase::Running(s);
            }
            Event::Did(a) => match self.did.iter_mut().find(|(k, _)| *k == a) {
                Some((_, n)) => *n += 1,
                None => self.did.push((a, 1)),
            },
            Event::Done(r) => self.phase = r.map_or_else(Phase::Failed, Phase::Done),
        }
    }

    pub fn running(&self) -> bool {
        matches!(self.phase, Phase::Running(_))
    }

    pub fn icon(&self) -> Icon {
        match self.phase {
            Phase::Idle | Phase::Running(_) => Icon::Spark,
            Phase::Done(_) => Icon::Check,
            Phase::Failed(_) => Icon::Close,
        }
    }

    /// 点了整理钮：空闲时返回 true（去发 `Request::OrganizeNow`），其余是开 / 收小面板。
    pub fn click(&mut self) -> bool {
        if matches!(self.phase, Phase::Idle) {
            return true;
        }
        self.open = !self.open;
        if !self.open {
            self.seen();
        }
        false
    }

    /// 小面板收起：结果或失败看过了，钮回到星芒；在跑的不受影响。
    pub fn close(&mut self) {
        self.open = false;
        self.seen();
    }

    fn seen(&mut self) {
        if matches!(self.phase, Phase::Done(_) | Phase::Failed(_)) {
            self.phase = Phase::Idle;
        }
    }

    /// 小面板的头一行：在跑时是第几步，失败时是原因，结果没有头。
    pub fn head(&self) -> Option<String> {
        match &self.phase {
            Phase::Running(OrganizeStep::Connect) => Some("① 连接".into()),
            Phase::Running(OrganizeStep::Tidy) => Some("② 去重·过时·主题".into()),
            Phase::Failed(why) => Some(why.clone()),
            _ => None,
        }
    }

    /// 小面板的行：（字，点了去哪）。在跑时是各类事做了几次，跑完是结果数；没有去处的行不能点。
    pub fn rows(&self) -> Vec<(String, Option<Go>)> {
        match &self.phase {
            Phase::Running(_) => self.did.iter().map(|&(a, n)| (act_text(a, n), None)).collect(),
            Phase::Done(s) => {
                let rows: Vec<_> = [
                    (s.added, format!("转正 {} 张草稿", s.added), s.added_card.map(Go::Card)),
                    (s.linked, format!("连了 {} 条", s.linked), s.linked_card.map(Go::Card)),
                    (s.held, format!("待确认 {} 项", s.held), Some(Go::Log)),
                ]
                .into_iter()
                .filter(|(n, ..)| *n > 0)
                .map(|(_, text, go)| (text, go))
                .collect();
                if rows.is_empty() { vec![("无改动".into(), None)] } else { rows }
            }
            Phase::Idle | Phase::Failed(_) => Vec::new(),
        }
    }
}

fn act_text(a: Act, n: usize) -> String {
    match a {
        Act::Link => format!("连了 {n} 条"),
        Act::Excerpt => format!("摘了 {n} 张"),
        Act::Confirm => format!("转正 {n} 张草稿"),
        Act::Propose => format!("提了 {n} 项待确认"),
    }
}
