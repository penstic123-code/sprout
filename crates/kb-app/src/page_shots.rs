//! 编辑页的离屏截图（`kb-app <库> --shots page <目录>`，design/editor.md「编辑页」）：白板上关系最多的那张卡换上一篇样文
//! （各种块都有：小节标题、列表、待办、引文两段、代码、照片、分隔），沉浸打开 → 纸、翻到底，两种窗口；
//! 打开就在第一块开头打字：打字后的光标、拉出来的选区、Shift+点击接着选、输入法组字各一张；方向键一路走到最后一块再回车打字（页跟着光标滑到底，光标在屏幕下方）一张；
//! 翻到中间看照片和代码块一张；收集盒的新纸（路径"收集盒"、纸底一颗图片钮）一张，按 ↑ 进标题（灰的"无标题"和光标）一张、打了标题一张；再一张打开途中的一帧。
//! 页上画（E5）：圈住一个词、页边一支带字的箭头、列表右边一道大括号、最后一段左边一笔，纸下的画笔条；换一张框里的普通卡：编辑页和收起后白板上那张卡（笔迹缩在卡上）各一张；
//! 再把正文改一下（前面插一段、词前加字、删掉最后一段，挂点按 kb_domain::page_anchor::rehome 搬，和 patch 同一份规则）一张：前三样跟着字走，最后一笔变淡。每帧的步骤和窗口一样：白板（stage.rs）→ kb-ui 一帧里编辑页那一层（page_view.rs）和导航栏 → 合成。
//! 光标那块露出 Markdown 符号（光标在标题、加粗、双链里）各一张，没有断点的长串折行一张。

use std::{collections::HashSet, sync::Arc, time::Duration};

use egui::{Event, ImeEvent, Key, Modifiers};

use kb_domain::{Id, Snapshot, Stroke, page_anchor::{self, At, BlockKey, PageAnchor}, shape};
use kb_scene::{DrawList, cull::Job};
use kb_theme::Theme;
use kb_ui::{Input, UiState};

use crate::{
    layers::{self, Pass},
    page::Nav,
    page_view::{In, Origin, PageView},
    shots::{Env, SIZES, Shooter, plain},
    stage::{self, Stage},
};

/// 样文：每种块至少一个；照片是演示库自带的 cup.png（笔记文件夹里，相对写法）。
const BODY: &str = "并列的几项用同一种语法形式写，读起来有节奏，意思也更清楚。[[排比]]是它在修辞上的近亲。

## 为什么好用

- 读者一眼看出几项是同一级的
- 省掉重复的连接词
- 长句不散，停顿落在同样的位置

> Omit needless words.
> — Strunk & White，《风格的要素》

![图书馆窗边，抄例句的那个下午](cup.png)

## 例句

```
She likes reading, writing, and to swim.
She likes reading, writing, and swimming.
```

- [x] 找三个例句
- [ ] 仿写两段
- [ ] 改一篇旧文

---

下次和对偶放在一起比：一个管语法，一个管字数。

> 第二个引文：引号是墨色的，红只给第一个。
";

/// 露出符号和长串折行的样文：小节标题、带加粗和双链的一段、没有断点的一长串数字。
const MARKS: &str = "## 小节标题

一段里有**加粗的字**，也有[[排比]]。

12321412444444444444444444444444444444444444444444444444444444444444444444444444444444444444444444444444
";

/// 滚动位置条的样文：h1 到 h3 的标题隔开的几大段，比一屏长得多。
fn long_body() -> String {
    let mut s = String::from("# 并列与对偶

先说一句话，让页超过一屏。

");
    for (i, t) in ["并列的写法", "对偶的写法", "排比与递进", "常见的错", "怎么改", "练习一", "练习二", "参考"].iter().enumerate() {
        let mark = ["##", "###", "##"][i % 3];
        s += &format!("{mark} {t}

{}", "这一节讲的是怎样把几项并排写得整齐，读起来有节奏，意思也更清楚，长句不散，停顿落在同样的位置。

".repeat(3));
    }
    s
}

/// 收集盒新纸的样文（同样张 s=new）。
const NEW: (&str, &str) = ("", "文庙那边每周六早上有旧书摊，七点开始，九点以后好书就没了。

想找：兰小欢的另一本、一套旧版《读库》、给阿青的钢笔字帖。");

/// 每次静下来至少画这么久（模拟时间，秒）：白板的级别过渡、后台缓存都走完。
const SETTLE: f64 = 1.5;

/// 1280 宽那一档里，滚了半屏后某个刻度的屏幕 y（看图定的，只截一张悬停签）。
const RAIL_TICK_Y: f32 = 289.0;

struct Shot<'a> {
    theme: &'a Theme,
    snap: &'a Arc<Snapshot>,
    root: &'a std::path::Path,
    stage: Stage,
    ui: UiState,
    nav: Nav,
    page: PageView,
    selected: HashSet<Id>,
    now: f64,
    /// 下一帧按一下主键（值：按着 Shift 没有）。
    press: Option<bool>,
    /// 指针放哪（None = 纸中间偏右）。
    at: Option<[f32; 2]>,
    /// 画笔、颜色（页上的画笔条画当前画笔的样条）。
    sk: crate::sketch::Sketcher,
}

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let root = crate::shots::demo_root("page");
    // 框里关系最多的卡（关系那几行有字）换上样文；镜头先飞进它所在的框，再以缩放 1 对着它（局部坐标）。
    let degree = |n: Id| c.snap.relations.iter().filter(|r| r.from == n || r.to == n).count();
    let inst = c.snap.instances.iter().filter(|i| i.parent.is_some()).max_by_key(|i| degree(i.node)).expect("演示库里有卡").clone();
    let new = c.snap.instances.iter().find(|i| i.node != inst.node).expect("演示库里不止一张卡").clone();
    let tall = c.snap.instances.iter().find(|i| i.node != inst.node && i.node != new.node).expect("演示库里不止两张卡").clone();
    let mut snap = (*c.snap).clone();
    snap.nodes.get_mut(&inst.node).expect("卡的笔记").body = BODY.to_string();
    snap.nodes.get_mut(&tall.node).expect("卡的笔记").body = long_body();
    let n = snap.nodes.get_mut(&new.node).expect("卡的笔记");
    (n.title, n.body) = (NEW.0.to_string(), NEW.1.to_string());
    let snap = Arc::new(snap);
    let mut s = Shooter::new(&snap, c.dir);
    s.images(root.clone());
    let cull = Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None }.run());
    for (w, h, dpr) in SIZES {
        let tag = format!("{w}x{h}");
        let mut sh = Shot::new(&theme, &snap, &root, &cull, &inst, (w, h, dpr));
        sh.settle(None);
        sh.page.open(inst.node, Origin::Card(inst.id));
        sh.settle(None);
        // 双击打开就在第一块开头打字：打几个字（光标）、往回拉选几个字（选区）、输入法组字（下划线），再 Esc 收掉。
        sh.keys(vec![Event::Text("就是".into())]);
        sh.shoot(&mut s, &format!("{tag}-caret"));
        sh.keys(vec![shift(Key::ArrowLeft); 6]);
        sh.shoot(&mut s, &format!("{tag}-select"));
        // Shift+点击：从光标接着选到点的地方（点在别的块就选到这块的尾）。
        sh.keys(vec![key(Key::ArrowRight, Modifiers::NONE)]);
        sh.click(true);
        sh.shoot(&mut s, &format!("{tag}-shiftclick"));
        sh.keys(vec![key(Key::ArrowRight, Modifiers::NONE), Event::Ime(ImeEvent::Preedit { text: "pai'bi".into(), active_range_chars: None })]);
        sh.shoot(&mut s, &format!("{tag}-compose"));
        sh.keys(vec![Event::Ime(ImeEvent::Preedit { text: String::new(), active_range_chars: None }), key(Key::Escape, Modifiers::NONE)]);
        sh.shoot(&mut s, &format!("{tag}-full"));
        // 照片和代码块在中间：往下翻半屏多。
        sh.scroll(h as f32 * 0.9);
        sh.shoot(&mut s, &format!("{tag}-photo-code"));
        sh.scroll(-(h as f32) * 10.0);
        // 方向键一路走到最后一块的末尾，回车接一段、打几个字：页跟着光标滑下去，光标停在纸底淡出带上面。
        sh.page.open(inst.node, Origin::Card(inst.id));
        sh.settle(None);
        sh.keys(vec![key(Key::ArrowDown, Modifiers::NONE); 60]);
        sh.keys(vec![key(Key::End, Modifiers::NONE), key(Key::Enter, Modifiers::NONE), Event::Text("回车之后接着写".into()), key(Key::Enter, Modifiers::NONE), Event::Text("再一段".into())]);
        sh.shoot(&mut s, &format!("{tag}-bottom"));
        sh.keys(vec![key(Key::Escape, Modifiers::NONE)]);
        // 翻到底（滚动有上限）：关系那几行。
        sh.scroll(h as f32 * 10.0);
        sh.shoot(&mut s, &format!("{tag}-full-end"));
        // 滚动位置条（长文，h1–h3 各有刻度）：静下来时极淡；滚动后清楚；指针靠近清楚；停在刻度上出标题名。
        let paper = kb_scene::page::layout::paper(&theme.ui.page, [w as f32, h as f32], false, dpr as f32);
        let track = theme.ui_style("page_scroll", &[]);
        let rail_x = paper[2] - (track.padding + track.size[0] / 2.0) * dpr as f32;
        sh.page.close();
        sh.settle(None);
        sh.page.open(tall.node, Origin::Note);
        sh.settle(None);
        sh.shoot(&mut s, &format!("{tag}-rail-rest"));
        sh.scroll(h as f32 * 0.5);
        sh.shoot(&mut s, &format!("{tag}-rail-scroll"));
        sh.settle(None);
        sh.at = Some([rail_x, h as f32 * 0.5]);
        sh.shoot(&mut s, &format!("{tag}-rail-near"));
        if w == 1280 {
            sh.at = Some([rail_x, RAIL_TICK_Y]);
            sh.settle(None);
            sh.shoot(&mut s, &format!("{tag}-rail-tag"));
        }
        sh.at = None;
        // 收集盒的新纸：换一张短的、还没写标题的笔记当"刚记下的"（标题位灰的"无标题"），路径是收集盒，纸底一颗图片钮。
        sh.page.close();
        sh.settle(None);
        sh.page.open(new.node, Origin::Inbox);
        sh.settle(None);
        sh.keys(vec![key(Key::Escape, Modifiers::NONE)]);
        sh.shoot(&mut s, &format!("{tag}-new"));
        // 再打开：光标在正文开头，按 ↑ 进标题（灰的"无标题"前面一道光标），打几个字"无标题"就换成字。
        sh.page.open(new.node, Origin::Inbox);
        sh.settle(None);
        sh.keys(vec![key(Key::ArrowUp, Modifiers::NONE)]);
        sh.shoot(&mut s, &format!("{tag}-new-title"));
        sh.keys(vec![Event::Text("旧书摊".into())]);
        sh.shoot(&mut s, &format!("{tag}-new-titled"));
        sh.keys(vec![key(Key::Escape, Modifiers::NONE)]);
    }
    for size in SIZES {
        let tag = crate::shots::tag(size);
        for (name, snap) in [("ink", ink(&theme, &snap, inst.node, false)), ("ink-edited", ink(&theme, &snap, inst.node, true))] {
            let mut sh = Shot::new(&theme, &snap, &root, &cull, &inst, size);
            sh.settle(None);
            sh.page.open(inst.node, Origin::Card(inst.id));
            sh.settle(None);
            sh.keys(vec![key(Key::Escape, Modifiers::NONE)]);
            sh.shoot(&mut s, &format!("{tag}-{name}"));
        }
    }
    // 白板卡上的页上笔迹（kb-scene card_ink.rs）：上面那张是框（展开时露孩子、不露正文），换一张框里的普通卡写上样文和同样四笔，
    // 编辑页一张（-ink-leaf）、收起后白板上这张卡一张（-ink-card：页的开头缩在卡上，笔迹跟着缩、裁在卡里）。
    let parents: HashSet<Id> = c.snap.instances.iter().filter_map(|i| i.parent).collect();
    let leaf = c.snap.instances.iter().filter(|i| i.parent.is_some() && !parents.contains(&i.id) && i.node != new.node).max_by_key(|i| degree(i.node)).expect("演示库里有框里的卡").clone();
    let mut with = (*c.snap).clone();
    // 去掉照片：有图的卡排图片槽，看不出正文和笔迹的对应。
    with.nodes.get_mut(&leaf.node).expect("卡的笔记").body = BODY.replace("![图书馆窗边，抄例句的那个下午](cup.png)

", "");
    let snap = ink(&theme, &Arc::new(with), leaf.node, false);
    // 白板按这一份快照（带页上笔迹）建裁剪缓存：卡上的内容槽、页上笔迹都从它来。
    let cull = Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None }.run());
    for size in SIZES {
        let tag = crate::shots::tag(size);
        let mut sh = Shot::new(&theme, &snap, &root, &cull, &leaf, size);
        sh.page.open(leaf.node, Origin::Card(leaf.id));
        sh.settle(None);
        sh.keys(vec![key(Key::Escape, Modifiers::NONE)]);
        sh.shoot(&mut s, &format!("{tag}-ink-leaf"));
        sh.page.close();
        sh.settle(None);
        sh.shoot(&mut s, &format!("{tag}-ink-card"));
    }
    // 光标那块露出 Markdown 符号（design/editor.md「所见即所得的编辑」）：光标在标题、加粗、双链里各一张（-mark-heading / -mark-bold / -mark-link）；
    // 没有断点的一长串数字折行：读的时候一张（-longline）。白板卡上的折行是 kb-scene measure.rs 的 wrap，那里有测试。
    let mut with = (*c.snap).clone();
    with.nodes.get_mut(&leaf.node).expect("卡的笔记").body = MARKS.to_string();
    let snap = Arc::new(with);
    let cull = Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None }.run());
    let right = |n: usize| vec![key(Key::ArrowRight, Modifiers::NONE); n];
    for size in SIZES {
        let tag = crate::shots::tag(size);
        let mut sh = Shot::new(&theme, &snap, &root, &cull, &leaf, size);
        sh.page.open(leaf.node, Origin::Card(leaf.id));
        sh.settle(None);
        sh.shoot(&mut s, &format!("{tag}-mark-heading"));
        sh.keys(vec![key(Key::ArrowDown, Modifiers::NONE)]);
        sh.keys(right(7));
        sh.shoot(&mut s, &format!("{tag}-mark-bold"));
        sh.keys(right(12));
        sh.shoot(&mut s, &format!("{tag}-mark-link"));
        sh.keys(vec![key(Key::Escape, Modifiers::NONE)]);
        sh.shoot(&mut s, &format!("{tag}-longline"));
    }
    // 空行里画涂鸦（2026-12）：第一段后面连空六行，涂鸦画在空行里（挂点是这块空行块的页边，点相对它的块顶）。
    // -gap-bare：没有笔迹，看空行在页上留多高；-gap-ink：涂鸦在空隙里；-gap-ink-edited：第一段加长两行后涂鸦跟着空行往下挪、仍在空隙里；
    // -gap-trail-ink：空行在文末；-gap-enter：光标放到第一段末尾按四次回车（编辑中的样子）；-gap-card / -gap-trail-card：白板卡上同一份。
    let first = "标题下的第一段，写得稍长一些，用来看折行以后这一块的高度怎么变，涂鸦又跟着谁走。";
    let gap_body = format!("{first}\n\n\n\n\n\n\n\n第二段紧跟在空行之后，涂鸦原本画在它们中间。\n");
    let gap_with = |body: &str, ink_on: Option<[f64; 3]>, rehome: Option<&str>| {
        let mut with = (*c.snap).clone();
        with.nodes.get_mut(&leaf.node).expect("卡的笔记").body = body.to_string();
        let mut snap = Arc::new(with);
        if let Some([top, height, round]) = ink_on {
            let b = &theme.ui.page_text.body;
            let (em, lh) = (b.size as f64, (b.size * b.line_height) as f64);
            let t = &theme.ui.page_text.title;
            let y0 = t.size * t.line_height * 2.0;
            // 圈在空隙里（top、height 是离块顶多少行、多少行高；round 为 1 时画成正圆，宽 = 高，卡上看缩放有没有压扁）：点相对空行块的块顶，块的钥匙是空行块记号（page_anchor::GAP）、第 0 个空行块；页边的挂点横向在版心左边。
            let right = if round > 0.0 { em + lh * (height - top) } else { em * 7.0 };
            let mut st = Stroke::new(Id(7100), Id(0), "pen", shape::ellipse([em, lh * top, right, lh * height]));
            st.page = Some(PageAnchor { note: leaf.node, at: At::Margin { key: BlockKey { text: page_anchor::GAP.into(), nth: 0 }, right: false }, home: [0.0, y0] });
            if let Some(new) = rehome {
                if let Some(a) = page_anchor::rehome(body, new, st.page.as_ref().expect("刚给的")) {
                    st.page = Some(a);
                }
            }
            let mut m = (*snap).clone();
            if let Some(new) = rehome {
                m.nodes.get_mut(&leaf.node).expect("卡的笔记").body = new.to_string();
            }
            m.strokes.insert(st.id, st);
            snap = Arc::new(m);
        }
        snap
    };
    let longer = gap_body.replace(first, &format!("{first}加了两行字：{first}"));
    let trail_body = format!("{first}\n\n第二段紧跟在后面，空行在文末。\n\n\n\n\n\n\n");
    // 白板卡只露开头几行：卡上看涂鸦用短正文（空行块两行 / 文末三行），圈在空行里。
    let card_body = "第一段。\n\n\n\n第二段。\n";
    let card_trail = "第一段。\n\n\n\n";
    let wide = Some([0.6, 4.2, 0.0]);
    // （名字，快照，是白板卡上的一张：只拍卡）
    for (name, snap, card) in [
        ("gap-bare", gap_with(&gap_body, None, None), false),
        ("gap-ink", gap_with(&gap_body, wide, None), false),
        ("gap-ink-edited", gap_with(&gap_body, wide, Some(&longer)), false),
        ("gap-trail-ink", gap_with(&trail_body, wide, None), false),
        ("gap-card", gap_with(&card_body, Some([0.1, 1.5, 1.0]), None), true),
        ("gap-trail-card", gap_with(&card_trail, Some([0.1, 2.8, 1.0]), None), true),
    ] {
        let cull = Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None }.run());
        for size in SIZES {
            let tag = crate::shots::tag(size);
            let mut sh = Shot::new(&theme, &snap, &root, &cull, &leaf, size);
            sh.page.open(leaf.node, Origin::Card(leaf.id));
            sh.settle(None);
            sh.keys(vec![key(Key::Escape, Modifiers::NONE)]);
            if card {
                sh.page.close();
                sh.settle(None);
            }
            sh.shoot(&mut s, &format!("{tag}-{name}"));
        }
    }
    {
        let snap = gap_with(&gap_body, wide, None);
        let cull = Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None }.run());
        for size in SIZES {
            let tag = crate::shots::tag(size);
            let mut sh = Shot::new(&theme, &snap, &root, &cull, &leaf, size);
            sh.page.open(leaf.node, Origin::Card(leaf.id));
            sh.settle(None);
            // 光标从第一段开头逐字右移到段末（End 只到折行那一行的行尾，落在软折行上，回车就不是段末回车）。
            let mut moves = vec![key(Key::ArrowRight, Modifiers::NONE); first.chars().count() + 1];
            moves.extend(vec![key(Key::Enter, Modifiers::NONE); 4]);
            sh.keys(moves);
            sh.shoot(&mut s, &format!("{tag}-gap-enter"));
            sh.keys(vec![key(Key::Escape, Modifiers::NONE)]);
        }
    }
    // 卡面：放大的页和卡同一张纸（底色、纹样、墨色），牛皮纸 / 方格纸 / 深色各一张（-face-<名>），深色再按住选一段字、打一个字看光标和选区，
    // 开到一半的过渡再一张（-face-kraft-mid：纸是牛皮纸的颜色长上来，不是白纸）。
    for face in ["kraft", "grid", "dark"] {
        let mut with = (*c.snap).clone();
        with.nodes.get_mut(&leaf.node).expect("卡的笔记").body = BODY.replace("![图书馆窗边，抄例句的那个下午](cup.png)

", "");
        with.instances.iter_mut().find(|i| i.id == leaf.id).expect("卡的实例").style = Some(format!("face = \"{face}\""));
        let snap = Arc::new(with);
        let cull = Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None }.run());
        for size in SIZES {
            let tag = crate::shots::tag(size);
            let mut sh = Shot::new(&theme, &snap, &root, &cull, &leaf, size);
            sh.settle(None);
            sh.page.open(leaf.node, Origin::Card(leaf.id));
            sh.settle(None);
            sh.keys(vec![Event::Text("就是".into()), shift(Key::ArrowLeft), shift(Key::ArrowLeft)]);
            sh.shoot(&mut s, &format!("{tag}-face-{face}"));
        }
    }
    // 长成整页途中：过渡时长一半处。
    let (w, h, _) = SIZES[0];
    let mut sh = Shot::new(&theme, &snap, &root, &cull, &inst, SIZES[0]);
    sh.settle(None);
    sh.page.open(inst.node, Origin::Card(inst.id));
    let half = theme.transition("page").ms as f64 / 2000.0;
    let end = sh.now + half;
    // 每帧停一下：页在后台取，真窗口里两帧之间也有这么久。
    while sh.now < end {
        sh.step(None);
        std::thread::sleep(Duration::from_millis(16));
    }
    sh.shoot(&mut s, &format!("{w}x{h}-opening"));
}

impl<'a> Shot<'a> {
    /// 白板以卡片级（缩放 1）对着这张卡、选中它。
    fn new(theme: &'a Theme, snap: &'a Arc<Snapshot>, root: &'a std::path::Path, cull: &Arc<kb_scene::cull::Cull>, inst: &kb_domain::Instance, (w, h, dpr): (u32, u32, f64)) -> Self {
        let view = stage::start_view(theme, snap, dpr, [w as f64, h as f64]);
        let mut stage = Stage::new(kb_scene::Board::new(cull.spaces.config).background(), view);
        // 截图没有知识库设置：自动链接用默认门槛（和打开知识库时 board_page 给的同一份来源）。
        stage.board.set_link(crate::settings::default_link());
        stage.install(cull.clone());
        let mut sh = Shot { theme, snap, root, stage, ui: UiState::default(), nav: Nav::new(), page: PageView::default(), selected: [inst.id].into(), now: 0.0, press: None, at: None, sk: Default::default() };
        sh.settle(None);
        let parent = inst.parent.expect("框里的卡");
        sh.stage.fit(parent, [0.0, 0.0, w as f64, h as f64], sh.now, theme);
        sh.settle(None);
        sh.stage.view.zoom = 1.0;
        let c = sh.stage.board.drawn().expect("缓存已换上");
        let at = crate::camera::placed(c, c.spaces.at[&inst.id], None).0;
        sh.stage.view.center_on(at);
        sh
    }

    /// 指针（纸中间偏右）处按一下再松开；shift：按着 Shift。
    fn click(&mut self, shift: bool) {
        self.press = Some(shift);
        self.step(None);
        self.settle(None);
    }

    /// 一帧：白板 + 编辑页那一层；wheel 是这一帧的滚轮（指针放在纸中间）。返回合成好的清单和编辑页还忙不忙。
    fn step(&mut self, wheel: Option<f32>) -> (DrawList, bool) {
        let theme = self.theme;
        self.stage.take_built();
        self.stage.begin(self.now, false);
        let frame = self.stage.draw(self.snap, theme, &kb_scene::Ui { selected: &self.selected, ..plain(None) }, self.now);
        let [w, h] = [self.stage.view.size[0] as f32, self.stage.view.size[1] as f32];
        let press = self.press.take();
        let input = Input { pointer: Some(self.at.unwrap_or([w * 0.75, h * 0.5])), wheel: wheel.unwrap_or(0.0), pressed: press.is_some(), shift: press == Some(true), ..Input::default() };
        let dpr = self.stage.view.dpr as f32;
        let pass = Pass { theme, input: &input, dpr, now: self.now, reduced: false, win: [w, h], search: None, zen: true, peek: false };
        let mut busy = false;
        let page = &mut self.page;
        let f = In { theme, snap: self.snap, win: [w, h], input: &input, root: Some(self.root), now: self.now, reduced: false, dpr, sk: &self.sk, sounds: Default::default(), mentions: self.stage.board.drawn().map(|c| &c.basis.mentions) };
        let (_, mut out) = layers::run(&pass, &mut self.ui, &mut self.nav, |ui| busy = page.frame(ui, &f));
        self.page.handle(&out.events, theme, &mut self.sk);
        let mut list = frame.list;
        list.items.append(&mut out.list.items);
        self.now += 1.0 / 60.0;
        (list, busy)
    }

    /// 画到编辑页静下来（页在后台取好、过渡走完），白板的过渡也至少走够 SETTLE 秒（同 full_shots 的做法）。
    fn settle(&mut self, wheel: Option<f32>) {
        let mut first = wheel;
        let end = self.now + SETTLE;
        loop {
            let (_, busy) = self.step(first.take());
            if !busy && self.now >= end {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// 往下翻 px（负数往上），再画到静下来。
    fn scroll(&mut self, px: f32) {
        self.settle(Some(px));
    }

    /// egui 那一趟交来这些键盘、输入法事件（和窗口里同一条路：page_view → page_keys），写回请求丢掉（截图不写库），再画到静下来。
    fn keys(&mut self, events: Vec<Event>) {
        let ctx = egui::Context::default();
        let dpr = self.stage.view.dpr as f32;
        let page = &mut self.page;
        // 不画 egui：它交出的字体纹理更新照规矩清掉。
        ctx.run_pass(egui::RawInput { events, ..Default::default() }, |ctx| _ = page.keys(ctx, dpr)).textures_delta.clear();
        self.page.take_requests();
        self.settle(None);
    }

    fn shoot(&mut self, s: &mut Shooter, name: &str) {
        let (list, _) = self.step(None);
        s.save(name, &list, [self.stage.view.size[0] as u32, self.stage.view.size[1] as u32]);
    }
}

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

fn shift(k: Key) -> Event {
    key(k, Modifiers::SHIFT)
}

/// 样文上的四笔（editor.md 样张）：字上的圈、页边带字的箭头、列表右边的大括号、最后一段左边一笔。
/// edited：正文改过一遍、挂点按 rehome 搬过（截"改块之后"）。点是相对挂点的页面单位，按正文字号估大小。
fn ink(theme: &Theme, snap: &Arc<Snapshot>, note: Id, edited: bool) -> Arc<Snapshot> {
    let b = &theme.ui.page_text.body;
    let (em, lh) = (b.size as f64, (b.size * b.line_height) as f64);
    let key = |text: &str| BlockKey { text: text.into(), nth: 0 };
    let first = "并列的几项用同一种语法形式写，读起来有节奏，意思也更清楚。排比是它在修辞上的近亲。";
    // home：画下时挂点在页上的位置（块找不到时留在这儿变淡；白板卡上按它缩着画，kb-scene card_ink.rs）。
    // 按版心宽、标题行高、正文行高估一个接近排版的位置；最后一笔给一屏之内的高度，看得见变淡的那一笔。
    let col = kb_scene::page::layout::column(theme, theme.ui.page.paper_w, kb_scene::page::Mode::Full, 1.0).1;
    let t = &theme.ui.page_text.title;
    let y0 = t.size * t.line_height * 2.0;
    let (emf, lhf) = (em as f32, lh as f32);
    let mut strokes = vec![
        // "同一种语法形式"七个字：挂在"同"上，圈比字大一圈。
        ("pen", At::Text { key: key(first), char: 6 }, shape::ellipse([-em * 0.4, -lh * 0.1, em * 7.4, lh * 1.05]), false, None, [emf * 6.0, y0]),
        ("pen", At::Margin { key: key(first), right: true }, vec![[em * 3.2, lh * 2.2, 1.0], [em * 1.6, lh * 1.4, 1.0], [em * 0.3, lh * 0.5, 1.0]], true, Some("记这句"), [col, y0]),
        ("pen", At::Margin { key: key("读者一眼看出几项是同一级的"), right: true }, brace(em, lh * 3.4), false, None, [col, y0 + lhf * 4.0]),
        ("marker", At::Margin { key: key("下次和对偶放在一起比：一个管语法，一个管字数。"), right: false }, shape::line([-em * 1.2, 0.0], [-em * 1.2, lh]), false, None, [0.0, 520.0 - theme.ui.page.pad[1]]),
    ]
    .into_iter()
    .enumerate()
    .map(|(k, (brush, at, points, arrow, label, home))| {
        let mut s = Stroke::new(Id(7000 + k as u128), Id(0), brush, points);
        (s.arrow, s.label) = (arrow, label.map(String::from));
        s.page = Some(PageAnchor { note, at, home });
        s
    })
    .collect::<Vec<_>>();
    let mut snap = (**snap).clone();
    if edited {
        let new = format!("先抄一句再说。\n\n我发现，{}", BODY.replace("\n下次和对偶放在一起比：一个管语法，一个管字数。\n", ""));
        for s in &mut strokes {
            if let Some(a) = page_anchor::rehome(BODY, &new, s.page.as_ref().expect("刚给的")) {
                s.page = Some(a);
            }
        }
        snap.nodes.get_mut(&note).expect("卡的笔记").body = new;
    }
    snap.strokes.extend(strokes.into_iter().map(|s| (s.id, s)));
    Arc::new(snap)
}

/// 一道竖着的大括号（右边那一侧），高 h，中间的尖朝右。
fn brace(em: f64, h: f64) -> Vec<[f64; 3]> {
    let (x, w) = (em * 0.6, em * 0.5);
    [[x, 0.0], [x + w, em * 0.3], [x + w, h / 2.0 - em * 0.4], [x + w * 2.0, h / 2.0], [x + w, h / 2.0 + em * 0.4], [x + w, h - em * 0.3], [x, h]].iter().map(|p| [p[0], p[1], 1.0]).collect()
}
