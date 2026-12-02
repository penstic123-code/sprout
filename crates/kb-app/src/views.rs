//! 视图出数（design/views.md「性能」）：视图组件的查询在后台线程上跑（background.rs `Keyed`），界面每帧只取一张算好的表。
//! key = （快照版本、今天、待确认提议和面板原料的代号、日历 / 时间线翻到的页）：快照换了、过了零点、提议多了少了、翻了页才重算；算好前照旧画上一份（第一次只有纸和标题）。
//! 一万张卡时一条查询是一遍线性扫描（kb_command::view_feed），不落在界面线程上。
//! "今天"在这里读本机钟（命令层之外唯一的一处，design/views.md「时点」），隔一会儿才读一次，不每帧读。

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use kb_domain::{
    view::{self, Feeds, Given, Nav, Pending, View},
    Snapshot,
};

use crate::{background::Keyed, panel_rows::Material};

/// 多久看一次日期：只为了过零点换 key，晚一分钟换上不碍事。
const CLOCK: Duration = Duration::from_secs(60);

/// 还没点的提议的一份只读拷贝：回复到达时建一次（chat/mod.rs），换了就换代号；每帧只比代号，不复制标签。
#[derive(Default)]
pub struct Waiting {
    serial: u64,
    list: Arc<[Pending]>,
}

impl Waiting {
    pub fn set(&mut self, proposals: &[kb_scene::ui::Proposed]) {
        self.serial += 1;
        self.list = proposals.iter().map(|p| Pending { message: p.key.0, index: p.key.1, label: p.label.clone(), tool: p.tool.clone() }).collect();
    }
}

/// 快照号、今天、待确认提议和面板原料各自的代号、日期窗口翻页（按组件 id 排好，好比较）。
type Key = (u64, String, [u64; 2], std::collections::BTreeMap<kb_domain::Id, i32>);

#[derive(Default)]
pub struct Views {
    work: Keyed<Key, Arc<Feeds>>,
    feeds: Arc<Feeds>,
    /// 已落地的 `feeds` 对应的快照版本号（供日程等页面按版本精确判断拖卡归位）。
    built_rev: u64,
    /// 此刻的 key：只在快照、日期、提议、翻页变了才重建（静止的一帧只比较，不分配）。
    key: Key,
    asked: Option<Key>,
    /// 上次读到的现在（YYYY-MM-DDTHH:MM）和读的时刻。
    day: Option<(String, Instant)>,
    /// 点亮筛选（规划页点了一个目标，design/views.md「目标层级」）：视图组件 id → 点亮的目标。界面状态，不存库；
    /// 每份新算好的行和每次改点亮都把它盖进 `Feed::focus`，画法只认 feed。
    focus: std::collections::HashMap<kb_domain::Id, kb_domain::Id>,
    /// 日期窗口：视图组件 id → 翻了几页（没翻 = 不在表里）。界面状态，不存库；换了要重出数（窗口决定查哪些卡）。
    pages: std::collections::BTreeMap<kb_domain::Id, i32>,
}

impl Views {
    /// 每帧调：快照或日期换了就交一份活，算好了就换上；wake 在算好后叫界面重画。
    /// `waiting`、`material`：不在快照里的原料（库在命令线程那边，由调用方递来）。
    pub fn tick(&mut self, snap: &Arc<Snapshot>, settings: &Arc<kb_command::Settings>, theme: &kb_theme::Theme, waiting: &Waiting, material: &Material, wake: impl FnOnce() + Send + 'static) {
        self.clock();
        let serials = [waiting.serial, material.serial];
        if self.key.0 != snap.rev || self.key.1 != self.today() || self.key.2 != serials || self.key.3 != self.pages {
            self.key = (snap.rev, self.today().to_string(), serials, self.pages.clone());
        }
        if let Some(mut done) = self.work.take(&self.key) {
            tint_chips(Arc::make_mut(&mut done), snap, theme);
            self.feeds = done;
            self.built_rev = self.key.0;
        }
        self.lit();
        if self.asked.as_ref() == Some(&self.key) {
            return;
        }
        let key = self.key.clone();
        self.asked = Some(key.clone());
        let (snap, settings, today, waiting, material, pages) = (snap.clone(), settings.clone(), key.1.clone(), waiting.list.clone(), material.clone(), self.pages.clone());
        self.work.submit_waking(key, move || Arc::new(run(&snap, &settings, &today, &material.given(&snap, waiting), &pages)), wake);
    }

    pub fn feeds(&self) -> &Feeds {
        &self.feeds
    }

    pub fn rev(&self) -> u64 {
        self.built_rev
    }

    /// 给视图 `view` 点亮一个目标（None = 全亮）：长期→中期那栏、中期→四象限都调它（S10a 规划页）。
    pub fn set_focus(&mut self, view: kb_domain::Id, goal: Option<kb_domain::Id>) {
        let was = match goal {
            Some(g) => self.focus.insert(view, g),
            None => self.focus.remove(&view),
        };
        if was != goal {
            self.lit();
        }
    }

    /// 给视图 `view` 翻一页（上一页、下一页、回到今天）：下一帧 `tick` 看 key 变了就按新窗口重出。
    pub fn step(&mut self, view: kb_domain::Id, nav: Nav) {
        let page = self.pages.get(&view).copied().unwrap_or(0);
        match nav {
            Nav::Prev => self.pages.insert(view, page - 1),
            Nav::Next => self.pages.insert(view, page + 1),
            Nav::Today => self.pages.remove(&view),
        };
    }

    /// 把界面状态盖进当前这份行：点亮筛选、日历的现在（每分钟换一次）。只动变了的视图（别的视图那份 Arc 不复制）。
    fn lit(&mut self) {
        let now = self.day.as_ref().map_or("", |(d, _)| d.as_str());
        let stale = |id: &kb_domain::Id, f: &view::Feed| f.focus != self.focus.get(id).copied() || f.clock.as_ref().is_some_and(|c| c.now != now);
        let ids: Vec<kb_domain::Id> = self.feeds.iter().filter(|(id, f)| stale(id, f)).map(|(id, _)| *id).collect();
        if ids.is_empty() {
            return;
        }
        let feeds = Arc::make_mut(&mut self.feeds);
        for id in ids {
            if let Some(f) = feeds.get_mut(&id) {
                let f = Arc::make_mut(f);
                f.focus = self.focus.get(&id).copied();
                if let Some(c) = f.clock.as_mut() {
                    c.now = now.to_string();
                }
            }
        }
    }

    /// 今天（YYYY-MM-DD）：出数的 key 用它，主页顶行的日期也读这一份（不另读本机钟）。`tick` 读过钟之后才有。
    pub fn today(&self) -> &str {
        self.day.as_ref().map_or("", |(d, _)| &d[..10])
    }

    /// 隔一分钟才读一次本机钟，其余帧不分配。
    fn clock(&mut self) {
        if !matches!(&self.day, Some((_, at)) if at.elapsed() < CLOCK) {
            self.day = Some((chrono::Local::now().format("%Y-%m-%dT%H:%M").to_string(), Instant::now()));
        }
    }
}

/// 单独一块视图的行（选面板弹窗的预览；后台线程上跑）。和整页出数同一个函数 `view_feed`。
pub fn one(snap: &Snapshot, view: &View, settings: &kb_command::Settings, today: &str, given: &Given) -> Option<view::Feed> {
    kb_command::view_feed(snap, view, settings, today, given, 0).ok()
}

/// feed 落地时给区域色签填色板名（唯一一条区域色规则 `Theme::region_tint`）：一份 feed 只解析一次样式，画的时候不再碰 TOML。
fn tint_chips(feeds: &mut Feeds, snap: &Snapshot, theme: &kb_theme::Theme) {
    for feed in feeds.values_mut() {
        tint(Arc::make_mut(feed), snap, theme);
    }
}

pub fn tint(feed: &mut view::Feed, snap: &Snapshot, theme: &kb_theme::Theme) {
    for chip in feed.rows.iter_mut().filter_map(|r| r.chip.as_mut()) {
        if let Some(region) = chip.region.and_then(|id| snap.regions.get(&id)) {
            chip.tint = theme.region_tint(region.style.as_deref());
        }
    }
}

/// 后台：快照里每个视图组件出一份。查询有错（存好的名字没了）的视图不出，只画纸和标题。
pub fn run(snap: &Snapshot, settings: &kb_command::Settings, today: &str, given: &Given, pages: &std::collections::BTreeMap<kb_domain::Id, i32>) -> Feeds {
    snap.components
        .values()
        .filter(|c| c.kind == view::KIND)
        .filter_map(|c| {
            let v: View = serde_json::from_str(&c.data).ok()?;
            let feed = kb_command::view_feed(snap, &v, settings, today, given, pages.get(&c.id).copied().unwrap_or(0)).inspect_err(|e| eprintln!("视图「{}」出不了数：{e}", v.title)).ok()?;
            Some((c.id, Arc::new(feed)))
        })
        .collect()
}
