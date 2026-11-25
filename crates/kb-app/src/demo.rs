//! 第一次打开空知识库时写进一套演示笔记（assets/demo/notes.txt，格式见文件开头）。
//! 全部走命令层：create → place → style → connect，和用户、AI、命令行用的是同一条路。
//! 排法：每个区域一棵树，中心主题在上，分支排成一行，每个分支下面的卡（含卡下面的卡）按顺序两列往下排，分支正好在两列中间；
//! 包含关系按缩进深度来（卡下面还能有卡），位置只排到分支这一层，更深的归属靠包含关系，等嵌套空间画成框。
//! 格子的步长取内置默认主题的 [layout] tree（标签级的胶囊在最小缩放下也不相碰，见主题里的说明）。

use kb_command::{Ctx, Engine};
use kb_domain::Actor;
use serde_json::{json, Value};

const TEXT: &str = include_str!("../../../assets/demo/notes.txt");
/// 一个分支占几列格子（两列卡片 + 半格空隙）。
const BRANCH_COLS: f64 = 2.5;
/// 区域排成几列，区域之间隔几格（四个分支宽 10 格、最深七八行，再留出地名的地方）。
const REGION_COLS: usize = 2;
const REGION_CELLS: [f64; 2] = [12.0, 12.0];

struct Card {
    /// 缩进深度：0 中心主题，1 分支，更深是卡下面的卡。
    depth: usize,
    kind: String,
    /// 单独换的皮肤（写在功能后面 /皮肤）。
    skin: Option<String>,
    title: String,
    body: String,
    /// （类型, 目标标题）
    links: Vec<(String, String)>,
}

struct Region {
    name: String,
    tint: String,
    /// 第一张是中心主题。
    cards: Vec<Card>,
}

fn parse() -> Vec<Region> {
    let mut out: Vec<Region> = Vec::new();
    for raw in TEXT.lines().filter(|l| !l.trim().is_empty() && !l.trim().starts_with('#')) {
        let line = raw.trim();
        let indent = raw.len() - raw.trim_start().len();
        assert!(indent % 2 == 0, "缩进必须是 2 的倍数：{raw}");
        let depth = indent / 2;
        if let Some(head) = line.strip_prefix("= ") {
            let (name, tint) = head.split_once(" | ").expect("区域行：= 名字 | 色板");
            out.push(Region { name: name.into(), tint: tint.into(), cards: Vec::new() });
            continue;
        }
        let mut parts = line.split(" | ");
        let (head, title) = parts.next().and_then(|h| h.split_once(' ')).expect("卡片行：功能 标题 | 正文");
        let (kind, skin) = head.split_once('/').map_or((head, None), |(k, s)| (k, Some(s.to_string())));
        let body = parts.next().unwrap_or_default().replace("\\n", "\n");
        let links = parts
            .next()
            .map(|l| l.split(", ").filter_map(|r| r.split_once(':')).map(|(t, to)| (t.into(), to.into())).collect())
            .unwrap_or_default();
        out.last_mut().expect("卡片要写在区域行下面").cards.push(Card { depth, kind: kind.into(), skin, title: title.into(), body, links });
    }
    out
}

/// 每张卡的位置，和它直接属于哪张卡（中心主题没有）。位置只排到分支这一层：分支下面的卡不分深浅，按顺序两列往下。
fn layout(r: usize, cards: &[Card], cell: [f64; 2]) -> Vec<([f64; 2], Option<usize>)> {
    let origin = [(r % REGION_COLS) as f64 * REGION_CELLS[0] * cell[0], (r / REGION_COLS) as f64 * REGION_CELLS[1] * cell[1]];
    let branches = cards.iter().filter(|c| c.depth == 1).count() as f64;
    // 中心主题在第一个和最后一个分支的正中间。
    let mid = ((branches - 1.0).max(0.0) * BRANCH_COLS / 2.0 + 1.0) * cell[0];
    let mut out = vec![([origin[0] + mid, origin[1]], None)];
    // 祖先链：stack[d] 是当前深度 d 的最近一张卡。
    let (mut stack, mut col, mut row) = (vec![0usize], -1.0, 0.0);
    for (i, c) in cards.iter().enumerate().skip(1) {
        stack.truncate(c.depth);
        let parent = *stack.last().expect("缩进不能跳层");
        stack.push(i);
        if c.depth == 1 {
            col += 1.0;
            row = 0.0;
            let x = origin[0] + (col * BRANCH_COLS + 1.0) * cell[0];
            out.push(([x, origin[1] + cell[1]], Some(parent)));
        } else {
            let k = row as usize;
            let x = origin[0] + (col * BRANCH_COLS + 0.5 + (k % 2) as f64) * cell[0];
            let y = origin[1] + (2.0 + (k / 2) as f64) * cell[1];
            out.push(([x, y], Some(parent)));
            row += 1.0;
        }
    }
    out
}

/// 把一张卡挪到 pos（截图里造"又改过一次"用）。
pub fn shift(engine: &Engine, instance: kb_domain::Id, pos: [f64; 2]) {
    exec(engine, vec![json!({ "name": "move", "args": { "instance": instance, "pos": pos } })]);
}

/// 以用户身份执行一条命令（截图里造"整理之后、用户确认过"用）。
pub fn act(engine: &Engine, name: &str, args: Value) {
    exec(engine, vec![json!({ "name": name, "args": args })]);
}

fn exec(engine: &Engine, commands: Vec<Value>) -> Vec<Value> {
    if commands.is_empty() {
        return Vec::new();
    }
    let out = engine.exec("batch", json!({ "commands": commands }), &Ctx::new(Actor::User)).expect("写演示笔记失败");
    out["results"].as_array().cloned().unwrap_or_default()
}

pub fn seed(engine: &Engine) {
    let regions = parse();
    let cell = kb_theme::load_styled(&[], None, &[]).expect("内置主题有错").layout.tree;
    let all: Vec<&Card> = regions.iter().flat_map(|r| &r.cards).collect();
    let made = exec(engine, all.iter().map(|c| json!({ "name": "create", "args": { "title": c.title, "kind": c.kind, "body": c.body, "status": "confirmed" } })).collect());
    let ids: Vec<String> = made.iter().map(|o| o["id"].as_str().expect("create 返回 id").to_string()).collect();

    // 每张卡在 ids 里的序号；同一批里两次 place 到一个新区域会建两个区域，所以先放中心主题（建出区域），再放其余。
    let mut at = 0;
    let mut topics = Vec::new();
    let mut rest = Vec::new();
    // (rest 里的序号, 皮肤)：中心主题不进 rest，所以序号和 place 返回值一一对应。
    let mut skin_of: Vec<(usize, String)> = Vec::new();
    let mut parents: Vec<(usize, usize)> = Vec::new();
    for (r, region) in regions.iter().enumerate() {
        for (j, (pos, parent)) in layout(r, &region.cards, cell).into_iter().enumerate() {
            let place = json!({ "name": "place", "args": { "node": ids[at + j], "region": region.name, "pos": pos } });
            if j == 0 {
                topics.push(place)
            } else {
                if let Some(k) = &region.cards[j].skin {
                    skin_of.push((rest.len(), k.clone()));
                }
                rest.push(place)
            }
            if let Some(p) = parent {
                parents.push((at + p, at + j));
            }
        }
        at += region.cards.len();
    }
    let placed = exec(engine, topics);
    let rest_instances: Vec<Value> = exec(engine, rest).iter().map(|o| o["instance"].clone()).collect();
    let tints = regions.iter().zip(&placed).map(|(r, p)| json!({ "name": "style", "args": { "target": p["region"], "style": format!("tint = \"{}\"", r.tint) } }));
    exec(engine, tints.collect());
    // 单独换皮肤的卡：样式写在实例上，实例 id 取自 rest 的 place 返回。
    let skins: Vec<Value> = skin_of
        .iter()
        .map(|(i, k)| json!({ "name": "style", "args": { "target": rest_instances[*i], "style": format!("skin = \"{k}\"") } }))
        .collect();
    exec(engine, skins);

    // 关系写在出发那篇笔记里；一次操作里同一篇只能改一次，所以按"每篇的第 k 条"分批。
    let index = |title: &str| all.iter().position(|c| c.title == title).unwrap_or_else(|| panic!("演示数据里没有：{title}"));
    let mut edges: Vec<(usize, usize, String)> = parents.into_iter().map(|(p, c)| (p, c, "child".to_string())).collect();
    for (i, c) in all.iter().enumerate() {
        edges.extend(c.links.iter().map(|(ty, to)| (i, index(to), ty.clone())));
    }
    let mut round = vec![0usize; all.len()];
    let mut batches: Vec<Vec<Value>> = Vec::new();
    for (from, to, ty) in edges {
        let k = round[from];
        round[from] += 1;
        batches.resize_with(batches.len().max(k + 1), Vec::new);
        batches[k].push(json!({ "name": "connect", "args": { "from": ids[from], "to": ids[to], "type": ty } }));
    }
    for b in batches {
        exec(engine, b);
    }
}

/// 演示库的版本：改了演示内容（比如笔记状态）就加一。
const VERSION: u32 = 5;
const MARK: &str = ".kb/demo-version";

/// 默认演示库如果是旧版本生成的（没有版本标记，或版本不对），连笔记带派生数据全清掉重新生成。
/// 只清库里的东西，留下 settings.toml（模型、整理时间是用户设的）。只对默认演示库调用，用户自己的库不碰。
pub fn reset_if_stale(folder: &std::path::Path) {
    let current = std::fs::read_to_string(folder.join(MARK)).ok().and_then(|s| s.trim().parse::<u32>().ok());
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    if current == Some(VERSION) {
        return;
    }
    for e in entries.flatten().filter(|e| e.file_name() != "settings.toml") {
        let p = e.path();
        let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
    }
}

/// 演示笔记里用到的图（出处见 assets/demo/SOURCE.txt），放进笔记文件夹：`![](cup.png)` 按笔记所在的文件夹找。
const IMAGES: &[(&str, &[u8])] = &[("cup.png", include_bytes!("../../../assets/demo/cup.png"))];

pub fn images(folder: &std::path::Path) {
    let notes = folder.join(kb_domain::note::NOTES_DIR);
    std::fs::create_dir_all(&notes).expect("建笔记文件夹");
    for (name, bytes) in IMAGES {
        std::fs::write(notes.join(name), bytes).expect("写演示图片");
    }
}

/// 写进演示笔记之后记下版本。
pub fn mark(folder: &std::path::Path) {
    let p = folder.join(MARK);
    let _ = std::fs::create_dir_all(p.parent().expect("有上级目录"));
    let _ = std::fs::write(p, VERSION.to_string());
}

/// 截图用：往白板上放几张草稿（整理会话的素材）。和演示笔记一样在开窗口之前写，所以也放在这里。
pub fn drafts(engine: &Engine, titles: &[&str]) {
    for t in titles {
        exec(engine, vec![json!({ "name": "create", "args": { "title": t } }), json!({ "name": "place", "args": { "node": "$0", "region": "main", "pos": [0, 0] } })]);
    }
}
