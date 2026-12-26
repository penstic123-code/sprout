//! 闪卡复习页的离屏截图（`kb-app --fake --shots cards <目录>` 里的 study 那一份，ui-redesign.md「闪卡规矩」复习那几行，
//! 对照样张 `?s=cards&v=j&m=study&t=…`）：四种题型（加一张带图的问答）揭开前、揭开后，翻面半路、撕封纸（设置 reveal = tear）前和半路、
//! 拖卡评分、结束页，两种窗口。假队列直接装进复习页（截图没有命令线程），画法走和窗口同一条路（recall_shots 的 Shot）。

use kb_domain::{Id, Instance, Node, Region, Relation, RelationKind, Snapshot, Status};
use kb_theme::Theme;
use kb_ui::Input;

use crate::{
    recall_page::{Ask, Face, Grade, Kind, Reveal, Study, rich},
    recall_shots::Shot,
    shots::{Env, SIZES, Shooter},
};

/// 小窗口（相关一行和小窗在这里最挤）。
const SMALL: (u32, u32, f64) = (800, 560, 1.0);

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let root = crate::shots::demo_root("study");
    let mut s = Shooter::new(&c.snap, c.dir);
    s.images(root);
    let idle = Input::default();
    for size in SIZES.into_iter().chain([SMALL]) {
        let tag = crate::shots::tag(size);
        // 一张卡暂时没有读到：原地重试，不显示完成页，仍可先做别题。
        let mut sh = start(&theme, size, Reveal::Flip, 0);
        study(&mut sh).items[0].face = None;
        sh.shoot(&mut s, &format!("{tag}-study-retry"), None);
        // 每种题型：揭开前、揭开后（选择、填空、作答先替用户作答）。
        for (n, name) in ["qa", "img", "choice", "multi", "cloze", "type"].iter().enumerate() {
            let mut sh = start(&theme, size, Reveal::Flip, n);
            sh.shoot(&mut s, &format!("{tag}-study-{name}"), None);
            answer(&mut sh, n);
            // 判完的卡停一会儿就自己飞走：选择、填空在停住的那段里拍（约 0.6 秒），自评的等动画停下。
            if (2..=4).contains(&n) {
                sh.shoot_after(&mut s, &format!("{tag}-study-{name}-open"), &idle, 36);
            } else {
                sh.shoot(&mut s, &format!("{tag}-study-{name}-open"), None);
            }
        }
        // 同一页的摘录用前后文提示，答案只在揭开后出现。
        let mut sh = start(&theme, size, Reveal::Flip, 0);
        let title = "学习笔记 p.3";
        let body = "> 主动回忆";
        sh.edit_snap(|snap| {
            use kb_domain::excerpt;
            let (note, book) = (id(100), id(801));
            for (id, title, body) in [(note, title, body), (book, "学习笔记", "[学习笔记](../files/book.pdf)")] {
                snap.nodes.insert(id, Node { id, title: title.into(), body: body.into(), aliases: vec![], kind: "note".into(), status: Status::Confirmed });
            }
            let ex = excerpt::Excerpt { page: Some(3), cfi: None, turn: None, rects: vec![], quote: "合上书，用自己的话复述，是一种主动回忆。".into(), at: String::new(), color: None };
            snap.props.insert(note, vec![(excerpt::KEY.into(), ex.raw())]);
            snap.relations.push(Relation::new(note, book, RelationKind::Semantic(excerpt::RELATION.into())));
        });
        let st = study(&mut sh);
        st.path = vec!["闪卡".into(), "读书".into()];
        st.items[0].ask.question = title.into();
        let face = st.items[0].face.as_mut().unwrap();
        face.question = rich(title);
        face.answer = rich(body);
        sh.shoot(&mut s, &format!("{tag}-study-excerpt"), None);
        let now = sh.now();
        study(&mut sh).reveal_now(now);
        sh.shoot(&mut s, &format!("{tag}-study-excerpt-open"), None);

        // 长题面和长答案各自滚动，不占用对方或评分区。
        let mut sh = start(&theme, size, Reveal::Flip, 0);
        let face = study(&mut sh).items[0].face.as_mut().unwrap();
        face.question = rich(&"读完第三章，想一想税收、就业和土地价格之间有哪些联系。\n".repeat(7));
        face.answer = rich(&format!("{}最后要看回收周期。", "企业落地能带动就业，周边的配套也会影响地价。\n".repeat(14)));
        let now = sh.now();
        study(&mut sh).reveal_now(now);
        sh.shoot(&mut s, &format!("{tag}-study-long"), None);
        let win = sh.win();
        sh.frame(&Input { wheel: 4000.0, pointer: Some([win[0] / 2.0, win[1] * 0.60]), ..Input::default() });
        sh.shoot(&mut s, &format!("{tag}-study-long-end"), None);

        // 翻面半路（一整圈 460ms，走 13 帧约到侧面之后）。
        let mut sh = start(&theme, size, Reveal::Flip, 0);
        sh.shoot(&mut s, &format!("{tag}-study-flip-0"), None);
        let now = sh.now();
        study(&mut sh).reveal_now(now);
        sh.shoot_after(&mut s, &format!("{tag}-study-flip-mid"), &idle, 10);
        // 撕封纸那种：封着、撕到一半。
        let mut sh = start(&theme, size, Reveal::Tear, 0);
        sh.shoot(&mut s, &format!("{tag}-study-tear"), None);
        let now = sh.now();
        study(&mut sh).reveal_now(now);
        sh.shoot_after(&mut s, &format!("{tag}-study-tear-mid"), &idle, 14);
        // 拖卡评分：揭开后按住卡往右拖（快过"记得"的门槛）。
        let mut sh = start(&theme, size, Reveal::Flip, 0);
        let now = sh.now();
        study(&mut sh).reveal_now(now);
        sh.settle(None);
        let win = sh.win();
        let (cx, cy) = (win[0] / 2.0, win[1] / 2.0);
        let d = size.2 as f32;
        sh.frame(&Input { pointer: Some([cx, cy]), pressed: true, down: true, ..Input::default() });
        let held = Input { pointer: Some([cx + 100.0 * d, cy + 6.0 * d]), down: true, ..Input::default() };
        sh.shoot_after(&mut s, &format!("{tag}-study-drag"), &held, 2);
        related(&theme, size, &mut s);
        // 结束页：全评完。
        let mut sh = start(&theme, size, Reveal::Flip, 0);
        let st = study(&mut sh);
        for (i, it) in st.items.iter_mut().enumerate() {
            it.shown = true;
            it.grade = Some([Grade::Again, Grade::Hard, Grade::Good, Grade::Good, Grade::Good, Grade::Hard][i]);
        }
        sh.shoot(&mut s, &format!("{tag}-study-done"), None);
    }
}

/// 揭开后的「相关」一行：三枚；多到一行放不下收成"+N"、点开展开第二行；点「在白板上看」和一枚小片各开一扇小窗，复习页还在底下。
/// 另在 800×560 的小窗口里拍一遍（行放不下、小窗压在卡上的情形）。
fn related(theme: &Theme, size: (u32, u32, f64), s: &mut Shooter) {
    let tag = crate::shots::tag(size);
    // 揭开后的「相关」一行：三枚；多到一行放不下收成"+N"、点开展开第二行；点「在白板上看」和一枚小片各开一扇小窗，复习页还在底下。
    let mut sh = start(theme, size, Reveal::Flip, 0);
    link(&mut sh, 3);
    sh.edit_snap(|snap| {
        use kb_domain::excerpt;
        let mut book = snap.nodes[&id(300)].clone();
        book.id = id(801);
        book.body = "[置身事内](../files/book.pdf)".into();
        snap.nodes.insert(book.id, book);
        let ex = excerpt::Excerpt { page: Some(3), cfi: None, turn: None, rects: vec![], quote: "招商引资".into(), at: "2026-12-15".into(), color: None };
        snap.props.insert(id(100), vec![(excerpt::KEY.into(), ex.raw())]);
        snap.relations.push(Relation::new(id(100), id(801), RelationKind::Semantic(excerpt::RELATION.into())));
    });
    let now = sh.now();
    study(&mut sh).reveal_now(now);
    sh.shoot(s, &format!("{tag}-study-source"), None);
    let mut sh = start(theme, size, Reveal::Flip, 0);
    link(&mut sh, 3);
    let now = sh.now();
    study(&mut sh).reveal_now(now);
    sh.shoot(s, &format!("{tag}-study-related"), None);
    let w = sh.win();
    let (locate, chips) = study(&mut sh).tool_rects(theme, w, size.2 as f32);
    click(&mut sh, centre(locate));
    sh.shoot(s, &format!("{tag}-study-board"), None);
    let mut sh = start(theme, size, Reveal::Flip, 0);
    link(&mut sh, 3);
    let now = sh.now();
    study(&mut sh).reveal_now(now);
    sh.settle(None);
    click(&mut sh, centre(chips[0]));
    sh.shoot(s, &format!("{tag}-study-peek"), None);
    let mut sh = start(theme, size, Reveal::Flip, 0);
    link(&mut sh, 9);
    let now = sh.now();
    study(&mut sh).reveal_now(now);
    sh.shoot(s, &format!("{tag}-study-related-more"), None);
    let w = sh.win();
    let (_, chips) = study(&mut sh).tool_rects(theme, w, size.2 as f32);
    click(&mut sh, centre(*chips.last().expect("有 +N")));
    sh.shoot(s, &format!("{tag}-study-related-open"), None);
}

/// 一张新的复习页，队列从第 first 张开始（第 first 张就是要拍的题型）。
fn start(theme: &Theme, size: (u32, u32, f64), reveal: Reveal, first: usize) -> Shot<'_> {
    let mut sh = Shot::new(theme, size);
    let mut st = Study::new(Some(Some(id(1))), None, vec!["闪卡".into(), "读书".into(), "置身事内".into()], Some("violet".into()), reveal);
    let mut cards = fake();
    cards.rotate_left(first);
    st.fill(cards);
    sh.recall.session = Some(st);
    sh
}

fn centre(r: [f32; 4]) -> [f32; 2] {
    [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
}

/// 在指针处点一下，画到小窗出来。
fn click(sh: &mut Shot, at: [f32; 2]) {
    sh.frame(&Input { pointer: Some(at), pressed: true, down: true, ..Input::default() });
    sh.frame(&Input { pointer: Some(at), released: true, ..Input::default() });
    sh.settle(None);
}

/// 给第一张卡接上 n 张相关的卡（一张它指向、一张指向它、其余有关系线），并把它们摆上一块白板，小窗才有东西看。
fn link(sh: &mut Shot, n: u64) {
    const TITLES: [&str; 9] = ["置身事内", "土地财政", "税收与就业", "招商引资的案例", "地价", "考核机制", "官员晋升锦标赛", "基建与债务", "城投平台"];
    sh.edit_snap(|snap| {
        let node = |k: u64, title: &str| Node { id: id(k), kind: "note".into(), status: Status::Confirmed, title: title.into(), body: format!("{title}的一段说明。"), aliases: vec![] };
        let (region, here) = (id(30), id(100));
        snap.nodes.insert(here, node(100, "地方为什么爱招商引资？"));
        snap.regions.insert(region, Region { id: region, name: "读书".into(), bounds: [0.0, 0.0, 4000.0, 3000.0], style: Some("tint = \"violet\"".into()), page: None });
        let place = |snap: &mut Snapshot, k: u64, pos: [f64; 2]| snap.instances.push(Instance { id: id(400 + k), node: id(k), region, parent: None, pos, size: None, style: None, pad: None, z: None });
        place(snap, 100, [0.0, 0.0]);
        for k in 0..n {
            let t = id(300 + k);
            snap.nodes.insert(t, node(300 + k, TITLES[k as usize]));
            let rel = match k {
                0 => Relation::new(here, t, RelationKind::Reference),
                1 => Relation::new(t, here, RelationKind::Reference),
                _ => Relation::new(here, t, RelationKind::Semantic("supports".into())),
            };
            snap.relations.push(rel);
            place(snap, 300 + k, [(k % 3) as f64 * 340.0 - 340.0, 260.0 + (k / 3) as f64 * 220.0]);
        }
    });
}

fn study<'a>(sh: &'a mut Shot) -> &'a mut Study {
    sh.recall.session.as_mut().expect("复习页开着")
}

/// 替用户作答并揭开：选择题点对一个、多选勾两个（一对一错）、填空一对一错、作答写一句；问答直接揭开。
fn answer(sh: &mut Shot, n: usize) {
    let now = sh.now();
    let st = study(sh);
    match n {
        2 => {
            let right = st.current().and_then(|it| it.face.as_ref()).and_then(|f| f.options.iter().position(|o| o.1)).unwrap_or(0);
            st.pick(right, now);
        }
        3 => {
            let opts = st.current().and_then(|it| it.face.as_ref()).map(|f| f.options.clone()).unwrap_or_default();
            let right = opts.iter().position(|o| o.1).unwrap_or(0);
            let wrong = opts.iter().position(|o| !o.1).unwrap_or(1);
            st.pick(right, now);
            st.pick(wrong, now);
            st.reveal_now(now);
        }
        4 => {
            if let Some(it) = st.items.get_mut(st.at) {
                it.blanks = vec!["稳定度".into(), "难易".into()];
            }
            st.reveal_now(now);
        }
        5 => {
            if let Some(it) = st.items.get_mut(st.at) {
                it.typed = "接住企业落地带来的税收和就业".into();
            }
            st.reveal_now(now);
        }
        _ => st.reveal_now(now),
    }
}

fn id(n: u64) -> Id {
    Id(0x5eed_0000 + n as u128)
}

/// 六张假卡，顺序同 run 里的题型名。
fn fake() -> Vec<(Ask, Face)> {
    let card = |n: u64, kind: Kind, q: &str, a: &str, options: &[(&str, bool)], blanks: &[&str]| {
        let face = Face { kind, question: rich(q), answer: rich(a), options: options.iter().map(|(t, r)| (t.to_string(), *r)).collect(), blanks: blanks.iter().map(|b| b.to_string()).collect() };
        (Ask { node: id(100 + n), card: format!("c{n}"), kind, question: q.into() }, face)
    };
    vec![
        card(0, Kind::Qa, "地方为什么爱招商引资？", "税收、就业和考核都靠它；地价也跟着企业落地往上走。", &[], &[]),
        card(1, Kind::Qa, "这只杯子的把手设计在提示什么动作？\n![[cup.png]]", "示能：把手的形状告诉你\"从这里握住\"，不用说明书。", &[], &[]),
        card(2, Kind::Choice, "下面哪一项是\"反馈\"？", "", &[("按下按钮后灯亮起", true), ("门把手做成竖条", false), ("开关排成和灯一样的位置", false), ("说明书第一页的图", false)], &[]),
        card(3, Kind::Choice, "下面哪些是意符？", "意符是有意放上去、告诉人怎么用的记号。", &[("门上贴的\"推\"字", true), ("地上画的排队线", true), ("门的重量", false), ("把手的材质", false)], &[]),
        card(4, Kind::Cloze, "FSRS 用 ____ 和 ____ 描述一张卡的记忆", "FSRS 用 稳定度 和 难度 描述一张卡的记忆", &[], &["稳定度", "难度"]),
        card(5, Kind::Write, "土地财政为什么能撑起地方的基础设施？", "卖地收入先垫付基建，基建抬高周边地价，再卖地回收。", &[], &[]),
    ]
}
