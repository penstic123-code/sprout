//! 把白板的量卡法（kb-scene ruler.rs）包成命令层要的样子（kb-command measure.rs `Measure`）：kb-command 看不到主题，只在这里接线。

use std::sync::Arc;

use kb_domain::{Instance, Node, Snapshot};
use kb_scene::ruler::Sizer;

pub fn of(sizer: Arc<Sizer>) -> kb_command::Measure {
    Arc::new(move |snap: &Snapshot| sizer.ruler(snap).map(|r| Box::new(move |i: &Instance, n: &Node| r.card(i, n)) as kb_command::Card))
}
