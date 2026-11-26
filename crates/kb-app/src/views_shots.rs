//! 视图组件的离屏截图（`kb-app --fake --shots board <目录>` 的 views 场景，design/views.md）：一块平铺的假白板，
//! 上方放两个视图——今天的待办（列表）、工作（表格，列 due / est / done）；行由 views.rs 同一个出数函数当场算好。
//! 再往上一排是 VW4 的三种画法：看板（按 stage 分列）、画廊、四象限；四象限和看板的行挂上假的目标（色签），
//! 另有一张四象限点亮了一个目标（`plan-lit`）。四象限、看板的卡不是真目标的子卡，色签直接写进 feed。
//! 最上面一排是 VW6 的目标树（`tree`）：真的目标卡和包含关系，所属目标、颜色、进度都由出数算；另一张点亮了第一个长期目标（`tree-lit`）。
//! 卡片级、标签级、远看、更远四档缩放，两种窗口（月历另有翻到下个月的一张 `month-next`）。不碰知识库。

use std::sync::Arc;

use kb_domain::{view::{Feed, Goal}, Id};
use kb_scene::Ui;

use crate::shots::{SIZES, Shooter, plain, Env};

const ZOOMS: [(&str, f64); 4] = [("card", 1.25), ("label", 0.6), ("far", 0.25), ("tiny", 0.1)];

pub fn run(c: &Env) {
    let theme = c.files.load().expect("主题有错");
    let today = chrono::Local::now().date_naive();
    let mut snap = crate::fake::flat(60);
    // 两个视图放在卡的上方：x 取卡的中间，y 在最上面那张卡再往上一截。
    let (lo, hi) = snap.instances.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), i| ([lo[0].min(i.pos[0]), lo[1].min(i.pos[1])], [hi[0].max(i.pos[0]), hi[1].max(i.pos[1])]));
    let at = [(lo[0] + hi[0]) / 2.0, lo[1] - 420.0];
    crate::fake::with_views(&mut snap, at, today);
    let plan_at = [at[0], at[1] - 620.0];
    let [board, _, matrix] = crate::fake::with_plan_views(&mut snap, plan_at);
    let tree_at = [plan_at[0], plan_at[1] - 560.0];
    let tree = crate::fake::with_goal_tree(&mut snap, tree_at);
    // 最上面再一排是 VW5 的月历、日历、时间线（并排，每个宽 1400）。
    let time_at = [tree_at[0], tree_at[1] - 760.0];
    let time = crate::fake::with_time_views(&mut snap, time_at, today);
    snap.rev = 1;
    let snap = Arc::new(snap);
    let (today_s, settings) = (today.format("%Y-%m-%d").to_string(), crate::vault::default_settings());
    let mut feeds = crate::views::run(&snap, &settings, &today_s, &[], &Default::default());
    // 翻到下一页的月历（`Views::step` 做的事：窗口换了就重出数）。
    let mut next = crate::views::run(&snap, &settings, &today_s, &[], &[(time[0], 1)].into());
    for id in [board, matrix] {
        if let Some(f) = feeds.get_mut(&id) {
            with_goals(Arc::make_mut(f));
        }
    }
    let mut lit = feeds.clone();
    if let Some(f) = lit.get_mut(&matrix) {
        Arc::make_mut(f).focus = Some(goal_id(1));
    }
    // 点亮第一个长期目标：树里第一行就是它（行先根后子）。
    if let Some(f) = lit.get_mut(&tree) {
        let first = f.rows.first().map(|r| r.id);
        Arc::make_mut(f).focus = first;
    }
    // 现在定在 15:40（views.rs 平时每分钟盖真的），截图才稳定。
    for f in feeds.values_mut().chain(next.values_mut()) {
        if let Some(clock) = Arc::make_mut(f).clock.as_mut() {
            clock.now = format!("{today_s}T15:40");
        }
    }
    let ui = || Ui { views: Some(&feeds), ..plain(None) };
    let mut s = Shooter::new(&snap, c.dir);
    for size in SIZES {
        for (name, zoom) in ZOOMS {
            let mut v = s.view(size, zoom);
            v.center_on([at[0] + 30.0, at[1] + 120.0]);
            s.shoot(&format!("{}x{}-{name}", size.0, size.1), &theme, &[(v, ui(), 0.0)]);
            let mut v = s.view(size, zoom);
            v.center_on(tree_at);
            s.shoot(&format!("{}x{}-tree-{name}", size.0, size.1), &theme, &[(v, ui(), 0.0)]);
            for (tag, dx) in [("month", -1400.0), ("day", 0.0), ("timeline", 1400.0)] {
                let mut v = s.view(size, zoom);
                v.center_on([time_at[0] + dx, time_at[1]]);
                s.shoot(&format!("{}x{}-{tag}-{name}", size.0, size.1), &theme, &[(v, ui(), 0.0)]);
            }
            for (tag, dx) in [("board", -820.0), ("gallery", 0.0), ("matrix", 760.0)] {
                let mut v = s.view(size, zoom);
                v.center_on([plan_at[0] + dx, plan_at[1]]);
                s.shoot(&format!("{}x{}-{tag}-{name}", size.0, size.1), &theme, &[(v, ui(), 0.0)]);
            }
        }
        let mut v = s.view(size, ZOOMS[0].1);
        v.center_on([time_at[0] - 1400.0, time_at[1]]);
        s.shoot(&format!("{}x{}-month-next", size.0, size.1), &theme, &[(v, Ui { views: Some(&next), ..plain(None) }, 0.0)]);
        let mut v = s.view(size, ZOOMS[0].1);
        v.center_on([plan_at[0] + 760.0, plan_at[1]]);
        s.shoot(&format!("{}x{}-plan-lit", size.0, size.1), &theme, &[(v, Ui { views: Some(&lit), ..plain(None) }, 0.0)]);
        let mut v = s.view(size, ZOOMS[0].1);
        v.center_on(tree_at);
        s.shoot(&format!("{}x{}-tree-lit", size.0, size.1), &theme, &[(v, Ui { views: Some(&lit), ..plain(None) }, 0.0)]);
    }
}

/// 假目标：四个中期目标轮着挂，色板同区域色。
const GOALS: [(&str, &str); 4] = [("读完 24 本书", "violet"), ("年终长文 6,000 字", "lime"), ("每周跑 3 次", "green"), ("N3 模拟题 2 套", "sky")];

fn goal_id(i: usize) -> Id {
    Id(0xA0A1_0000 + i as u128)
}

/// 每四张卡里三张挂目标、一张不挂（没归属的卡只有标题）。
fn with_goals(f: &mut Feed) {
    for (i, row) in f.rows.iter_mut().enumerate() {
        row.goal = (i % 4 != 3).then(|| {
            let g = i % GOALS.len();
            Goal { id: goal_id(g), title: GOALS[g].0.into(), tint: Some(GOALS[g].1.into()) }
        });
    }
}
