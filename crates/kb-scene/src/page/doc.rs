//! 编辑页上写什么（规则，不画）：一篇笔记从快照里取出标题、路径、元信息、块列表、照片的画面比例、关系的几行，和它的纸。
//! 块就是 kb-domain markdown.rs 的 `Block` 列表，这里只解析一次存着；纸是这张卡在白板上那份纸（卡片级样式，含实例覆盖）。
//! 关系分三组、按这个顺序：属于（被谁包含）→ 语义关系（两个方向都算）→ 被提到（谁的正文链到它）；类别词在主题 [ui.page] relation，没写词的组不列。

use std::{collections::HashMap, sync::Arc};

use kb_domain::{Id, RelationKind, RelationStatus, Snapshot, markdown::{self, Block, Kind}};
use kb_theme::{Lod, NodeStyle, Rgba, Theme};

use crate::content;

pub struct Doc {
    pub node: Id,
    pub title: String,
    /// 路径：从根空间到这张卡每层的名字（调用方按嵌套空间的面包屑算好传进来）；沉浸页画在纸外左上。
    pub crumbs: Vec<String>,
    /// 元信息一行的几项：日期（标题或正文里写着的）、功能名。
    pub meta: Vec<String>,
    /// 这张卡摆在哪块区域：名字和区域色（元信息行末的色签、引文竖条）；没摆在白板上是 None，区域没写色板时色是 None。
    pub region: Option<(String, Option<Rgba>)>,
    pub blocks: Vec<Block>,
    /// 正文多少字（去掉标记和空白）：状态行的字数。
    pub chars: usize,
    /// 块是从这份正文读的（块的 src 指它）：编辑页写回时按它定位。
    pub body: String,
    /// 图片块（下标 → 照片）：文件在库里的路径和画面比例（宽 / 高，按文件头先定，解好时版面不跳）。
    pub photos: HashMap<usize, Photo>,
    pub relations: Vec<Group>,
    /// 这张卡的纸（卡片级样式）：编辑页的纸、代码块的桌面色、红、细线都从它取。
    pub paper: NodeStyle,
    /// 照片微歪的种子。
    pub seed: u64,
}

pub struct Photo {
    /// 库里的相对路径；网址这类不在库里的是 None，只画空图位。
    pub src: Option<Arc<str>>,
    pub aspect: f32,
    /// 文件读不到（不在库里、读不出尺寸）：图位画淡墨的图片线图（[photo]），不是一块空白。
    pub missing: bool,
}

/// 关系的一行：类别词 + 几个名字。
pub struct Group {
    pub word: String,
    pub items: Vec<Item>,
}

pub struct Item {
    pub node: Id,
    pub title: String,
    /// AI 提议、还没确认：字更淡。
    pub suggested: bool,
}

impl Doc {
    /// node 的页；inst 是它在白板上的那张卡（纸的样式带实例覆盖；没有就是功能的默认纸）。
    /// aspect：库里的相对路径 → 画面比例（读不出是 None，按主题 [ui.page_print] blank）。节点不在快照里是 None。
    pub fn build(snap: &Snapshot, theme: &Theme, node: Id, inst: Option<Id>, crumbs: Vec<String>, aspect: &mut dyn FnMut(&str) -> Option<f32>) -> Option<Doc> {
        let n = snap.nodes.get(&node)?;
        let at_inst = inst.and_then(|i| snap.instance(i)).or_else(|| snap.instances.iter().find(|i| i.node == node));
        // 继承区域色和所在框的"跟框走"色板，和白板 Looks::get 保持完全一致，避免放大后丢失晨色等继承色变回默认黄色。
        let reg_patch = at_inst
            .and_then(|i| snap.regions.get(&i.region))
            .and_then(|r| r.style.as_deref())
            .and_then(|t| theme.parse_patch(t).ok());
        let parent_tint = at_inst
            .and_then(|i| i.parent)
            .and_then(|p| snap.instance(p))
            .and_then(|p| p.style.as_deref())
            .and_then(|t| theme.parse_patch(t).ok())
            .and_then(|p| p.tint)
            .map(|t| kb_theme::NodePatch { tint: Some(t), ..Default::default() });
        let own = at_inst.and_then(|i| i.style.as_deref()).and_then(|t| theme.parse_patch(t).ok());
        let base: Vec<&kb_theme::NodePatch> = reg_patch.as_ref().into_iter().chain(parent_tint.as_ref()).collect();
        let paper = theme.look(Lod::Card, &n.kind, &base, own.as_ref(), Some(n.status.word()), &[]).style;
        let date = content::date(&n.title).or_else(|| content::date(&n.body));
        // 功能名只给特别的功能（闪卡、书、待办……）写；普通笔记是默认，不标（主人 2026-11-26）。
        let kind = (n.kind != kb_domain::node::NOTE).then(|| theme.kind_name(&n.kind).to_string());
        let meta = date.into_iter().chain(kind).filter(|m| !m.is_empty()).collect();
        let at = inst.and_then(|i| snap.instance(i)).or_else(|| snap.instances.iter().find(|i| i.node == node));
        let region = at.and_then(|i| snap.regions.get(&i.region)).map(|r| (r.name.clone(), theme.region_solid(r.style.as_deref())));
        let blocks = markdown::parse(&n.body);
        let blank = theme.ui.page_print.blank;
        let photos = blocks
            .iter()
            .enumerate()
            .filter_map(|(i, b)| match &b.kind {
                Kind::Image { dest } => {
                    let src = kb_domain::media::path(dest).map(Arc::<str>::from);
                    let known = src.as_deref().and_then(&mut *aspect);
                    Some((i, Photo { src, aspect: known.unwrap_or(blank), missing: known.is_none() }))
                }
                _ => None,
            })
            .collect();
        let chars = blocks.iter().map(|b| b.plain().chars().filter(|c| !c.is_whitespace()).count()).sum();
        Some(Doc { node, title: n.title.clone(), crumbs, meta, blocks, chars, region, body: n.body.clone(), photos, relations: relations(snap, theme, node), paper, seed: node.seed() })
    }
}

/// 三组关系，组内按出现顺序、同一张卡只列一次。被拒绝的不算。
fn relations(snap: &Snapshot, theme: &Theme, node: Id) -> Vec<Group> {
    let words = &theme.ui.page.relation;
    let live = || snap.relations.iter().filter(|r| r.live());
    let contains = live().filter(|r| r.kind == RelationKind::Contains && r.to == node).map(|r| (r.from, r.status));
    let semantic = live().filter(|r| matches!(r.kind, RelationKind::Semantic(_)) && (r.from == node || r.to == node)).map(|r| (if r.from == node { r.to } else { r.from }, r.status));
    let reference = live().filter(|r| r.kind == RelationKind::Reference && r.to == node).map(|r| (r.from, r.status));
    let groups: [(&str, Vec<(Id, RelationStatus)>); 3] = [("contains", contains.collect()), ("semantic", semantic.collect()), ("reference", reference.collect())];
    groups
        .into_iter()
        .filter_map(|(key, ends)| {
            let word = words.get(key)?.clone();
            let mut items: Vec<Item> = Vec::new();
            for (other, status) in ends {
                let Some(n) = snap.nodes.get(&other).filter(|_| other != node && !items.iter().any(|i| i.node == other)) else { continue };
                items.push(Item { node: other, title: n.title.clone(), suggested: status == RelationStatus::Suggested });
            }
            (!items.is_empty()).then_some(Group { word, items })
        })
        .collect()
}
