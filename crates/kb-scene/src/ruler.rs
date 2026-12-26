//! 白板以外量卡多高（design/canvas-objects.md「卡多高」）：命令层放卡、让位、长高时顶边不动，都要知道一张卡此刻多高。
//! 量法只有 fit.rs `size` 一份；这里只备它要的派生数据（内容槽、样式覆盖、树配色，basis.rs），和白板后台重建同一套输入，
//! 所以命令层量的和白板画的是同一个尺寸。kb-command 看不到主题，软件把 `Sizer` 包成量法装进 Engine。

use std::{cell::RefCell, sync::{Arc, Mutex}};

use kb_domain::{Instance, Node, Snapshot};
use kb_theme::{Lod, Theme};

use crate::{basis::Basis, cull::Aspect, fit, looks::Looks};

/// 量卡的人：拿着当前主题（白板换主题时跟着换，board.rs `ask`）和图片比例的查法（和白板同一个，记住的比例共用）。
pub struct Sizer {
    theme: Mutex<Option<Arc<Theme>>>,
    aspect: Option<Aspect>,
}

impl Sizer {
    pub fn new(aspect: Option<Aspect>) -> Sizer {
        Sizer { theme: Mutex::default(), aspect }
    }

    pub fn aspect(&self) -> Option<Aspect> {
        self.aspect.clone()
    }

    /// 白板拿到新主题时调；还没拿到主题之前 `ruler` 是 None（调用方按槽估）。
    pub fn set_theme(&self, theme: Arc<Theme>) {
        *self.theme.lock().expect("量卡主题锁坏了") = Some(theme);
    }

    /// 为这份快照备一把尺子（派生数据建一次，量多少张都行）。
    pub fn ruler(&self, snap: &Snapshot) -> Option<Ruler> {
        let theme = self.theme.lock().expect("量卡主题锁坏了").clone()?;
        // 自动链接只给正文加下划线、不改高，量高不用它（建它要一整个自动机）。
        let basis = Basis::new(snap, &theme, Arc::default(), self.aspect.as_ref());
        Some(Ruler { theme, basis, looks: RefCell::default() })
    }
}

/// 一份快照的尺子：卡的实例可以还不在快照里（同一批里正要放的那张），节点得在。
pub struct Ruler {
    theme: Arc<Theme>,
    basis: Basis,
    looks: RefCell<Looks>,
}

impl Ruler {
    /// 这张卡此刻多大（局部单位），同白板（space.rs 量卡那一处）。
    pub fn card(&self, inst: &Instance, node: &Node) -> [f64; 2] {
        let mut looks = self.looks.borrow_mut();
        let (style, skin, _) = looks.get(&self.theme, Lod::Card, &self.basis, inst, node, [false; 3]);
        fit::size(&self.theme, &style, skin, &self.basis.contents[&node.id], &node.kind, inst.size)
    }
}
