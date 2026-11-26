//! 闪卡复习页的离屏截图（`kb-app --fake --shots cards <目录>` 里的 study 那一份，ui-redesign.md「闪卡规矩」复习那几行，
//! 对照样张 `?s=cards&v=j&m=study&t=…`）：四种题型（加一张带图的问答）揭开前、揭开后，翻面半路、撕封纸（设置 reveal = tear）前和半路、
//! 拖卡评分、结束页，两种窗口。假队列直接装进复习页（截图没有命令线程），画法走和窗口同一条路（recall_shots 的 Shot）。

use kb_domain::Id;
use kb_theme::Theme;
use kb_ui::Input;

use crate::{
    recall_page::{Ask, Face, Grade, Kind, Reveal, Study, rich},
    recall_shots::Shot,
    shots::{Env, SIZES, Shooter},
};

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let root = std::env::temp_dir().join("kb-study-shots");
    crate::demo::images(&root);
    let mut s = Shooter::new(&c.snap, c.dir);
    s.images(root);
    let idle = Input::default();
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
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
