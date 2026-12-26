//! 编辑页上写什么（规则，不画）：一篇笔记从快照里取出标题、路径、元信息、块列表、照片的画面比例、关系的几行，和它的纸。
//! 块就是 kb-domain markdown.rs 的 `Block` 列表，这里只解析一次存着；纸是这张卡在白板上那份纸（卡片级样式，含实例覆盖）。
//! 关系分三组、按这个顺序：属于（被谁包含）→ 语义关系（两个方向都算）→ 被提到（谁的正文链到它：双链，加上正文里写到它标题的卡，
//! 即反链，kb-domain mention.rs）；类别词在主题 [ui.page] relation，没写词的组不列。
//! 正文里认出的别的卡的标题（自动链接）按块记下范围，页上画淡墨下划线、点了跳过去（mod.rs body）。

use std::{collections::HashMap, sync::Arc};

use kb_domain::{Id, Mentions, RelationKind, RelationStatus, Snapshot, markdown::{self, Block, Kind, Run}};
use kb_theme::{Lod, NodeStyle, Rgba, Skin, Theme};

use crate::content;

/// 预解析好的 Markdown 表格（表头行 + 各数据行），建文档时解析一次，每帧绘制不再重解析 Markdown。
pub struct ParsedTable {
    pub headers: Vec<Vec<Run>>,
    pub rows: Vec<Vec<Vec<Run>>>,
}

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
    /// 表格块（下标 → 预解析好的单元格），避免滚动/打字每帧重新解析表格 Markdown。
    pub tables: HashMap<usize, ParsedTable>,
    pub relations: Vec<Group>,
    /// 每块正文里认出的别的卡的标题（块下标 → （在 `content::styled(块.runs)` 那段字里的字节范围，卡片））：没有的块不记。
    pub mentions: HashMap<usize, Vec<(std::ops::Range<usize>, Id)>>,
    /// 摘录来源（例如 PDF 书名与页码），展示在卡片背面顶部。
    pub source: Option<String>,
    /// 这张卡的纸（卡片级样式）：编辑页与聚焦看的纸色、字色、标题装饰、字号档都从它取。
    pub paper: NodeStyle,
    /// 这张卡的皮肤（保留装饰与角标，供聚焦看一致渲染）。
    pub skin: Skin,
    /// 透明无纸卡片所在父白板的底色（例如黑板底色，供聚焦看反白托底）。
    pub backdrop: Option<Rgba>,
    /// 照片微歪的种子。
    pub seed: u64,
}

#[derive(Clone)]
pub struct Photo {
    /// 相对于默认版心的宽度。只改笔记，不改附件。
    pub scale: f32,
    /// 库里的相对路径；网址这类不在库里的是 None，只画空图位。
    pub src: Option<Arc<str>>,
    pub aspect: f32,
    /// 文件读不到（不在库里、读不出尺寸）：图位画淡墨的图片线图（[photo]），不是一块空白。
    pub missing: bool,
    /// 附件类型（图片 / 音频 / 视频）与显示文件名。
    pub media: Option<kb_domain::media::Media>,
    pub name: String,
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
    /// mentions：自动链接和反链（白板后台缓存里那一份，kb-scene basis.rs）。
    pub fn build(snap: &Snapshot, theme: &Theme, mentions: &Mentions, node: Id, inst: Option<Id>, crumbs: Vec<String>, aspect: &mut dyn FnMut(&str) -> Option<f32>) -> Option<Doc> {
        let n = snap.nodes.get(&node)?;
        let at_inst = inst.and_then(|i| snap.instance(i)).or_else(|| kb_domain::board::placed(snap, node).next());
        // 纸的样式严格走和白板 Looks::get 同一套合并顺序：区域覆盖 → 树分支配色（basis.colors）→ 所在框的 tint → 实例覆盖 → 节点状态。
        let reg_patch = at_inst
            .and_then(|i| snap.regions.get(&i.region))
            .and_then(|r| r.style.as_deref())
            .and_then(|t| theme.parse_patch(t).ok());
        let tree = crate::tree::Tree::new(snap);
        let branch_patch = tree.role.get(&node).map(|role| {
            let rule = &theme.tree;
            let tint = match *role {
                crate::tree::Role::Root => None,
                crate::tree::Role::Branch(k) | crate::tree::Role::Leaf(k) if !rule.tints.is_empty() => Some(rule.tints[k % rule.tints.len()].clone()),
                _ => None,
            };
            let base = match *role {
                crate::tree::Role::Root => &rule.root.card,
                crate::tree::Role::Branch(_) => &rule.branch.card,
                crate::tree::Role::Leaf(_) => &rule.leaf.card,
            };
            kb_theme::NodePatch { tint: tint.or_else(|| base.tint.clone()), ..base.clone() }
        });
        let own = at_inst.and_then(|i| i.style.as_deref()).and_then(|t| theme.parse_patch(t).ok());
        let base: Vec<&kb_theme::NodePatch> = reg_patch.as_ref().into_iter().chain(branch_patch.as_ref()).collect();
        let mut look = theme.look(Lod::Card, &n.kind, &base, own.as_ref(), Some(n.status.word()), &[]);
        // 与 Looks::get 保持完全一致：透明无纸卡片落在深色材质父白板（如黑板）内时套用粉笔反白并记住父白板底色。
        let parent_patch = at_inst
            .and_then(|i| i.parent)
            .and_then(|p| snap.instance(p))
            .and_then(|p| p.style.as_deref())
            .and_then(|t| theme.parse_patch(t).ok());
        let chalk = theme.chalk(parent_patch.as_ref());
        let backdrop = if look.style.fill.0[3] <= 0.0 {
            if let Some(c) = chalk {
                for t in [&mut look.style.title, &mut look.style.body, &mut look.style.tag] {
                    t.color = c.with_alpha(t.color.0[3]);
                }
                let frame = theme.frame_for(parent_patch.as_ref());
                let tint = parent_patch.as_ref().and_then(|p| p.tint.as_deref());
                Some(crate::frame::fill_of(&frame, tint, theme))
            } else {
                None
            }
        } else {
            None
        };
        let (paper, skin) = (look.style, look.skin);
        let date = content::date(&n.title).or_else(|| content::date(&n.body));
        // 功能名只给特别的功能（闪卡、书、待办……）写；普通笔记是默认，不标（主人 2026-11-26）。
        let kind = (n.kind != kb_domain::node::NOTE).then(|| theme.kind_name(&n.kind).to_string());
        let meta = date.into_iter().chain(kind).filter(|m| !m.is_empty()).collect();
        let at = inst.and_then(|i| snap.instance(i)).or_else(|| kb_domain::board::placed(snap, node).next());
        let region = at.and_then(|i| snap.regions.get(&i.region)).map(|r| (r.name.clone(), theme.region_solid(r.style.as_deref())));
        let blocks = markdown::parse(&n.body);
        let blank = theme.ui.page_print.blank;
        let photos = blocks
            .iter()
            .enumerate()
            .filter_map(|(i, b)| match &b.kind {
                Kind::Image { dest } => {
                    let src = kb_domain::media::path(dest).map(Arc::<str>::from);
                    let media = src.as_deref().and_then(kb_domain::media::Media::of);
                    let name = src.as_deref().and_then(|s| s.rsplit('/').next()).unwrap_or(dest).to_string();
                    let known = src.as_deref().filter(|_| !matches!(media, Some(kb_domain::media::Media::Audio | kb_domain::media::Media::Video))).and_then(&mut *aspect);
                    let scale = super::photo::width_scale(&n.body[b.src.clone()]);
                    Some((i, Photo { scale, src, aspect: known.unwrap_or(blank), missing: known.is_none(), media, name }))
                }
                _ => None,
            })
            .collect();
        let tables = blocks
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                (b.kind == Kind::Table)
                    .then(|| markdown::table_cells(&b.plain()).map(|(headers, rows)| (i, ParsedTable { headers, rows })))
                    .flatten()
            })
            .collect();
        let chars = blocks.iter().map(|b| b.plain().chars().filter(|c| !c.is_whitespace()).count()).sum();
        let source = excerpt_source(snap, node);
        let found = blocks.iter().enumerate().map(|(i, b)| (i, mentions.in_block(b, Some(node)))).filter(|(_, m)| !m.is_empty()).collect();
        Some(Doc { node, title: n.title.clone(), crumbs, meta, blocks, chars, region, body: n.body.clone(), photos, tables, relations: relations(snap, theme, mentions, node), mentions: found, source, paper, skin: skin.clone(), backdrop, seed: node.seed() })
    }
}

/// 摘录卡的来源文案（书名 + 页码），从 `excerpt_of` 关系和 `excerpt_at` 属性组装。
fn excerpt_source(snap: &Snapshot, node: Id) -> Option<String> {
    let book_id = snap
        .relations
        .iter()
        .find(|r| r.live() && r.from == node && matches!(&r.kind, RelationKind::Semantic(k) if k == kb_domain::excerpt::RELATION))
        .map(|r| r.to)?;
    let book_title = snap.nodes.get(&book_id).map(|b| b.title.as_str()).filter(|s| !s.is_empty())?;
    let page = snap
        .props
        .get(&node)
        .and_then(|p| kb_domain::Excerpt::of(p))
        .and_then(|e| e.page);
    Some(match page {
        Some(p) => format!("{book_title} · 第 {p} 页"),
        None => book_title.to_string(),
    })
}

/// 三组关系，组内按出现顺序、同一张卡只列一次。被拒绝的不算。被提到：先双链，再只在正文里写到标题的（反链）。
fn relations(snap: &Snapshot, theme: &Theme, mentions: &Mentions, node: Id) -> Vec<Group> {
    let words = &theme.ui.page.relation;
    let live = || snap.relations.iter().filter(|r| r.live());
    let contains = live().filter(|r| r.kind == RelationKind::Contains && r.to == node).map(|r| (r.from, r.status));
    let semantic = live().filter(|r| matches!(r.kind, RelationKind::Semantic(_)) && (r.from == node || r.to == node)).map(|r| (if r.from == node { r.to } else { r.from }, r.status));
    let reference = live().filter(|r| r.kind == RelationKind::Reference && r.to == node).map(|r| (r.from, r.status)).chain(mentions.of(node).iter().map(|&from| (from, RelationStatus::Confirmed)));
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

#[cfg(test)]
mod tests {
    use kb_domain::{Instance, Node, Region, Status};

    use super::*;

    /// P0-7：黑板上的自由文字卡在聚焦看中构建 Doc 时保留黑板底色 backdrop 与粉笔白文字色，确保高对比可读。
    #[test]
    fn focus_doc_on_blackboard_card_preserves_contrast_and_backdrop() {
        let theme = kb_theme::load(&[]).unwrap();
        let reg = Id(1);
        let board_node = Id(10);
        let board_inst = Id(100);
        let text_node = Id(11);
        let text_inst = Id(101);
        let snap = Snapshot {
            regions: [(reg, Region { id: reg, name: "main".into(), bounds: [0.0; 4], style: None, page: None })].into(),
            nodes: [
                (board_node, Node { id: board_node, kind: "group".into(), status: Status::Confirmed, title: "黑板".into(), body: String::new(), aliases: Vec::new() }),
                (text_node, Node { id: text_node, kind: "text".into(), status: Status::Confirmed, title: String::new(), body: "粉笔字".into(), aliases: Vec::new() }),
            ]
            .into(),
            instances: vec![
                Instance { id: board_inst, node: board_node, region: reg, parent: None, pos: [0.0, 0.0], size: Some([600.0, 500.0]), style: Some("frame = \"blackboard\"".into()), pad: None, z: None },
                Instance { id: text_inst, node: text_node, region: reg, parent: Some(board_inst), pos: [0.0, 0.0], size: None, style: None, pad: None, z: None },
            ],
            ..Snapshot::default()
        };
        let doc = Doc::build(&snap, &theme, &Mentions::default(), text_node, Some(text_inst), Vec::new(), &mut |_| None).expect("Doc 构建成功");
        let bg = doc.backdrop.expect("黑板子白板内的自由文字聚焦看应保留深色父容器底色");
        assert!(bg.0[3] > 0.5 && bg.0[0] < 0.4, "黑板底色应为不透明深色：{:?}", bg.0);
        assert!(doc.paper.body.color.0[0] > 0.7 && doc.paper.body.color.0[1] > 0.7, "黑板自由文字聚焦看正文应为粉笔白：{:?}", doc.paper.body.color.0);
    }
}
