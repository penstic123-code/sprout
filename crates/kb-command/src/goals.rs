//! 目标层级的读法（design/views.md「目标层级」）：哪一级看属性 `horizon`，谁收谁只看包含关系。
//! 视图出行（view_rows.rs）用它给每行填所属目标（色签、点亮筛选）和目标自己的那份（颜色、进度）；换父（commands/reparent.rs）
//! 用它认"旧的目标父级"。纯函数，只读快照和一份建好的包含关系表。

use std::collections::HashSet;

use kb_domain::prop::{value, Value};
use kb_domain::view::{Goal, Horizon, Level};
use kb_domain::{Id, Snapshot};

use crate::query::Containment;

/// 目标的颜色写在这个属性里（区域色名，同卡包的 `color`，design/recall.md「卡包」）。
pub const COLOR_KEY: &str = "color";

pub struct Goals<'a> {
    pub snap: &'a Snapshot,
    pub tree: &'a Containment,
    /// `horizon` 在卡上叫什么（视图可以改名）。
    pub horizon_key: &'a str,
    /// 没写颜色的顶层目标从这里按 id 取一个（设置 `[view] goal_colors`）。
    pub colors: &'a [String],
}

/// 按 id 从色板名里取一个：同一个 id 每次取到同一个（目标、白板的颜色都这样取，不写回库里）。
pub fn pick(colors: &[String], id: Id) -> Option<String> {
    (!colors.is_empty()).then(|| colors[(id.0 % colors.len() as u128) as usize].clone())
}

impl Goals<'_> {
    fn prop(&self, id: Id, key: &str) -> Option<Value> {
        self.snap.props.get(&id)?.iter().find(|(k, _)| k == key).map(|(_, raw)| value(raw))
    }

    pub fn horizon(&self, id: Id) -> Option<Horizon> {
        Horizon::parse(&self.prop(id, self.horizon_key)?)
    }

    /// 直接包含它的目标（没写 horizon 的父级不算：主题、枢纽收这张卡不是目标层级）。
    pub fn goal_parents(&self, id: Id) -> impl Iterator<Item = Id> + '_ {
        self.tree.parents(id).iter().copied().filter(|&p| self.horizon(p).is_some())
    }

    /// 它属于哪个目标：往上最近的长期或中期目标，短期那层跳过（四象限里的待办带的是中期的色签）。
    /// 一层一层往上找，同一层先写的父级先；包含成了圈也停得下。
    pub fn owner(&self, id: Id) -> Option<Id> {
        let mut seen = HashSet::from([id]);
        let mut layer: Vec<Id> = self.goal_parents(id).collect();
        while !layer.is_empty() {
            let mut next = Vec::new();
            for p in layer {
                if !seen.insert(p) {
                    continue;
                }
                if self.horizon(p).is_some_and(Horizon::owns) {
                    return Some(p);
                }
                next.extend(self.goal_parents(p));
            }
            layer = next;
        }
        None
    }

    /// 目标的颜色：自己写了 `color` 就用；没写就用上层目标的（一路往上，长期的颜色传到下面每一层）；
    /// 到顶都没写，就按顶层那张的 id 从 `colors` 里取一个（不写回卡上，同一张卡每次取到同一个）。
    pub fn tint(&self, id: Id) -> Option<String> {
        let mut seen = HashSet::new();
        let mut at = id;
        loop {
            if let Some(Value::Text(c)) = self.prop(at, COLOR_KEY) {
                return Some(c);
            }
            seen.insert(at);
            match self.goal_parents(at).find(|p| !seen.contains(p)) {
                Some(p) => at = p,
                None => return pick(self.colors, at),
            }
        }
    }

    /// 一行的所属目标（色签、点亮筛选）。
    pub fn goal(&self, id: Id) -> Option<Goal> {
        let g = self.owner(id)?;
        Some(Goal { id: g, title: self.snap.nodes.get(&g)?.title.clone(), tint: self.tint(g) })
    }

    /// 这张卡本身是目标时的那份：哪一级、颜色、下面做完几张。
    pub fn level(&self, id: Id, done_key: &str) -> Option<Level> {
        let horizon = self.horizon(id)?;
        let (done, total) = crate::query::tally(self.snap, self.tree, id, done_key);
        Some(Level { horizon, tint: self.tint(id), done, total })
    }
}
