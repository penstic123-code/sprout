//! 只随（主题版本、快照版本）变的派生数据：区域和实例的样式覆盖、每个节点的内容槽、层级树、树的配色。
//! 和数据量成正比，所以只在裁剪缓存的重建里算（cull.rs，界面在后台线程上跑它），白板每帧只读。

use std::collections::HashMap;

use std::sync::Arc;

use kb_domain::{Id, Mentions, RelationKind, RelationStatus, Snapshot};
use kb_theme::{NodePatch, Theme, TreeRole};

use crate::{
    content::Content,
    measure,
    tree::{Role, Tree},
};

pub struct Basis {
    /// 区域、实例的样式覆盖解析结果。
    pub patches: HashMap<Id, Option<NodePatch>>,
    /// 每个节点的内容槽（从标题、正文、包含关系认出来）。
    pub contents: HashMap<Id, Content>,
    /// 层级和分支（按实例的空间父级）。
    pub tree: Tree,
    /// 树的配色（主题 [tree]）。
    pub colors: Colors,
    /// 带批注的语义关系（按关系下标）：截断好的一行字和它的宽度（世界单位）。
    pub notes: HashMap<usize, Note>,
    /// 自动链接和反链（kb-domain mention.rs）：卡面认关键词、编辑页和聚焦看列"被提到"、聊天栏的标题链接都取这一份。
    pub mentions: Arc<Mentions>,
}

pub struct Note {
    pub text: String,
    pub width: f32,
    /// 字距（em）：批注的字号按 [type] 取档，量和画用同一个。
    pub tracking: f32,
}

impl Basis {
    /// aspect：图片的宽高比怎么查（cull.rs `Aspect`）；没给就都不知道，图片槽按 [photo] ratio。
    pub fn new(snap: &Snapshot, theme: &Theme, mentions: Arc<Mentions>, aspect: Option<&crate::cull::Aspect>) -> Self {
        let tree = Tree::new(snap);
        let colors = colors(&tree, theme);
        let mut contents = contents(snap, theme, &mentions);
        if let Some(aspect) = aspect {
            for c in contents.values_mut() {
                c.aspect = c.image_src.as_deref().and_then(|src| aspect(src));
            }
        }
        Basis { patches: parse_patches(snap, theme), contents, tree, colors, notes: notes(snap, theme), mentions }
    }
}

/// 线上的批注：一行，太长截断加省略号（主题 [edge] note_size / note_width）。
fn notes(snap: &Snapshot, theme: &Theme) -> HashMap<usize, Note> {
    let s = &theme.edge;
    let semantic = |k: &RelationKind| matches!(k, RelationKind::Semantic(_));
    let noted = snap.relations.iter().enumerate().filter(|(_, r)| semantic(&r.kind)).filter_map(|(i, r)| Some((i, r.note.as_deref().filter(|n| !n.trim().is_empty())?)));
    noted
        .map(|(i, text)| {
            let tr = theme.type_rule.tracking(s.note_size);
            let row = measure::wrap(text, s.note_size, tr, s.note_width, 1)[0].clone();
            (i, Note { width: measure::width(&row, s.note_size, tr), text: row, tracking: tr })
        })
        .collect()
}

/// 树的配色：每种（位置、色板）一份覆盖，节点只记它的号——样式缓存按号做键，一万个节点仍只合并几十次。
#[derive(Default)]
pub struct Colors {
    pub roles: Vec<TreeRole>,
    pub of: HashMap<Id, u32>,
}

/// 区域和实例的覆盖文本解析一次。写错的覆盖当作没有（主题文件本身的错误在加载时就拦下了）。
fn parse_patches(snap: &Snapshot, theme: &Theme) -> HashMap<Id, Option<NodePatch>> {
    let regions = snap.regions.values().map(|r| (r.id, r.style.as_deref()));
    let instances = snap.instances.iter().map(|i| (i.id, i.style.as_deref()));
    regions.chain(instances).filter_map(|(id, text)| Some((id, theme.parse_patch(text?).ok()))).collect()
}

/// 分支按序号轮换主题 [tree] tints 里的色板，后代跟它的分支；中心主题不换色板（用区域的）。
/// 号：0 是中心，1 + 2k 是第 k 种色板的分支，2 + 2k 是它的后代。
fn colors(tree: &Tree, theme: &Theme) -> Colors {
    let rule = &theme.tree;
    let n = rule.tints.len().max(1);
    let tinted = |r: &TreeRole, k: usize| {
        let one = |p: &NodePatch| NodePatch { tint: rule.tints.get(k).cloned(), ..p.clone() };
        TreeRole { label: one(&r.label), card: one(&r.card) }
    };
    let roles = std::iter::once(rule.root.clone()).chain((0..n).flat_map(|k| [tinted(&rule.branch, k), tinted(&rule.leaf, k)])).collect();
    let slot = |role: &Role| match *role {
        Role::Root => 0,
        Role::Branch(k) => 1 + 2 * (k % n) as u32,
        Role::Leaf(k) => 2 + 2 * (k % n) as u32,
    };
    Colors { roles, of: tree.role.iter().map(|(id, role)| (*id, slot(role))).collect() }
}

/// 每个节点的内容槽。页上笔迹 = 这篇编辑页上画的（card_ink.rs）；数量 = 它包含的子节点数；链接数 = 两头都在的已确认关系线（不含包含，白板上画出来的那些线）。
fn contents(snap: &Snapshot, theme: &Theme, mentions: &Mentions) -> HashMap<Id, Content> {
    let mut children: HashMap<Id, usize> = HashMap::new();
    for (from, _) in snap.member_edges() {
        *children.entry(from).or_default() += 1;
    }
    let mut links: HashMap<Id, usize> = HashMap::new();
    let live = |id: &Id| snap.nodes.get(id).is_some_and(|n| !n.status.retired());
    for r in &snap.relations {
        if r.status == RelationStatus::Confirmed && !r.kind.is_structure() && r.from != r.to && live(&r.from) && live(&r.to) {
            *links.entry(r.from).or_default() += 1;
            *links.entry(r.to).or_default() += 1;
        }
    }
    let mut ink = crate::card_ink::gather(snap);
    // 标题 / 别名索引：解析卡片正文双链 `[[...]]` 目标节点 Id（design/map.md 第 5 节）。
    let mut by_title: HashMap<&str, Vec<Id>> = HashMap::new();
    let mut by_alias: HashMap<&str, Vec<Id>> = HashMap::new();
    for n in snap.nodes.values().filter(|n| !n.status.retired() && n.findable()) {
        if !n.title.is_empty() {
            by_title.entry(n.title.as_str()).or_default().push(n.id);
        }
        for a in &n.aliases {
            if !a.is_empty() {
                by_alias.entry(a.as_str()).or_default().push(n.id);
            }
        }
    }
    let resolve_link = |from: Id, target: &str| -> Option<Id> {
        let pick = |ids: &[Id]| -> Option<Id> {
            match ids {
                [only] => Some(*only),
                many => snap
                    .relations
                    .iter()
                    .find(|r| r.from == from && r.kind == RelationKind::Reference && many.contains(&r.to))
                    .map(|r| r.to),
            }
        };
        by_title.get(target).and_then(|v| pick(v)).or_else(|| by_alias.get(target).and_then(|v| pick(v)))
    };
    snap.nodes
        .values()
        .map(|n| {
            // 自由文字、手写批注依赖原行的位置，保留换行。
            let reflow = n.kind != crate::marks::TEXT && !ink.contains_key(&n.id);
            let mut c = Content::card(&n.title, &n.body, children.get(&n.id).copied().unwrap_or(0), Some((mentions, n.id)), reflow);
            for link in c.body_links.iter_mut().filter(|l| !l.auto) {
                link.node = resolve_link(n.id, &link.target);
            }
            c.locked = kb_domain::prop::flag(snap, n.id, kb_domain::prop::LOCKED);
            c.flash = kb_domain::deck::mark(snap, n) == Some(kb_domain::deck::Mark::Card);
            c.links = links.get(&n.id).map(usize::to_string).unwrap_or_default();
            c.ink = ink.remove(&n.id).unwrap_or_default();
            if n.kind != kb_domain::node::NOTE {
                c.kind = theme.kind_name(&n.kind).to_string();
            }
            (n.id, c)
        })
        .collect()
}
