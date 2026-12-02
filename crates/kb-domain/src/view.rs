//! 视图组件的数据和纯规则（design/views.md）：一条查询 × 一种画法。存在 Component::data 里（kind = "view"）。
//! 视图只存"查什么、怎么画"，不存卡的数据；出行在 kb-command view_rows.rs，画法在 kb-scene，命令在 kb-command update_view.rs。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{prop::{Query, Value}, Id};

pub const KIND: &str = "view";

/// 画法：切换画法只改这一个字段。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Show {
    List,
    Table,
    Board,
    Gallery,
    Matrix,
    Timeline,
    Calendar,
    Tree,
    /// 圈着做的待办（时间、区域色签）：主页的"今天"。
    Todo,
    /// 待确认的提议，右边两颗圆钮：主页的"待确认"（配 `waiting` 来源）。
    Proposals,
    /// 名字 + 数 + 一根细条：主页的"学习进度"（配 `progress` 来源）。
    Bars,
    /// 近一年每天新建几张的格子（同个人页记录卡）：页面的“热力图”。不出行，出 `Feed::heat`。
    Heatmap,
}

pub const SHOWS: [Show; 12] = [Show::List, Show::Table, Show::Board, Show::Gallery, Show::Matrix, Show::Timeline, Show::Calendar, Show::Tree, Show::Todo, Show::Proposals, Show::Bars, Show::Heatmap];

impl Show {
    /// 序列化名，也是命令参数的取值。
    pub fn key(self) -> &'static str {
        match self {
            Show::List => "list",
            Show::Table => "table",
            Show::Board => "board",
            Show::Gallery => "gallery",
            Show::Matrix => "matrix",
            Show::Timeline => "timeline",
            Show::Calendar => "calendar",
            Show::Tree => "tree",
            Show::Todo => "todo",
            Show::Proposals => "proposals",
            Show::Bars => "bars",
            Show::Heatmap => "heatmap",
        }
    }
}

/// 日历的月 / 周 / 日、时间线的默认跨度。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Span {
    Month,
    Week,
    Day,
}

pub const SPANS: [&str; 3] = ["month", "week", "day"];

/// 行从哪来（design/views.md「另外几种来源」）：卡、进度组件、待确认的整理提议、有到期卡的卡包、最近在读的书。只有卡走查询。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    Cards,
    Progress,
    Waiting,
    /// 今天有到期卡的卡包（页面的“闪卡待复习”）。
    Decks,
    /// 读过的书，最近读的在前（页面的“最近在读”）。
    Reading,
}

pub const SOURCES: [Source; 5] = [Source::Cards, Source::Progress, Source::Waiting, Source::Decks, Source::Reading];

impl Source {
    /// 序列化名，也是命令参数的取值。
    pub fn key(self) -> &'static str {
        match self {
            Source::Cards => "cards",
            Source::Progress => "progress",
            Source::Waiting => "waiting",
            Source::Decks => "decks",
            Source::Reading => "reading",
        }
    }
}

impl Source {
    /// 这种来源的行能用哪些画法画（块的 ⋯ 菜单只列这些）：卡来源不出 bars / proposals 的行，进度只配列表、表格、条，待确认只配列表、提议，卡包和在读只配条（点一行的去处只有条画法认）。
    pub fn fits(self, show: Show) -> bool {
        match self {
            Source::Cards => !matches!(show, Show::Bars | Show::Proposals),
            Source::Progress => matches!(show, Show::List | Show::Table | Show::Bars),
            Source::Waiting => matches!(show, Show::List | Show::Proposals),
            Source::Decks | Source::Reading => show == Show::Bars,
        }
    }
}

/// 热力图要画的数：`days` 从旧到今天每天几张；`weekday` 今天星期几（周一 = 0）；
/// `months` 是落在窗口里的每个 1 号：（往前几天，几月）。日历换算在命令层做（这里不依赖日期库）。
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Heat {
    pub days: Vec<u64>,
    pub weekday: usize,
    pub months: Vec<(usize, u32)>,
}

/// 一条还没点的整理提议（`waiting` 来源的原料）：在哪条消息的第几块、给人看的一句话。库在命令线程那边，快照里没有，由 kb-app 递来。
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Pending {
    pub message: Id,
    pub index: usize,
    pub label: String,
    /// 提议工具名（画图标用）。
    pub tool: String,
}

/// 查什么：存好的名字（`view`，如 today）加上直接写的条件，规则同命令 `query`。
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Selector {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    #[serde(flatten)]
    pub query: Query,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct View {
    pub title: String,
    #[serde(default)]
    pub source: Source,
    #[serde(default)]
    pub query: Selector,
    pub show: Show,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
    /// 这个视图自己的字段名：规范名（due、done……）→ 卡上的属性名。不写的用设置 `[view.fields]`。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, String>,
    /// 表格显示哪些列；不写就是结果里出现的全部。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<String>,
    /// 排好序后只留前几行（主页"最近"）；不写就全留。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
    /// 待办画法不画行首的圈（主页"今天"：卡片不是待办，不该像清单；也就没有点圈写 done）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plain: bool,
}

impl View {
    /// AI 每轮读的一行概要：标题、画法、几张卡。
    pub fn summary(&self, cards: usize) -> String {
        format!("「{}」{} {cards} 张卡", self.title, self.show.key())
    }
}

/// 不在快照里的原料（库在命令线程那边），由 kb-app 递给出数函数：待确认提议、到期卡包的行、在读书的行。
#[derive(Clone, Debug, Default)]
pub struct Given {
    pub waiting: std::sync::Arc<[Pending]>,
    /// `decks` 来源的行：`id` 是卡包（`Id(0)` = 未分类）。
    pub due: std::sync::Arc<[Row]>,
    /// `reading` 来源的行：`id` 是书卡。
    pub reading: std::sync::Arc<[Row]>,
}

/// 视图出的一行：一张卡。`props` 先是规范字段（due、done……，值取自卡上对应名字的属性，缺就不在），再是列。
/// 画法只认规范名，用户把 due 叫成 deadline 也不影响画法。
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Row {
    pub id: Id,
    pub title: String,
    pub props: Vec<(String, Value)>,
    /// 卡正文里第一张库内图片（相对路径）：只给画廊出（别的画法不用，省得每行都解析正文）。
    pub cover: Option<std::sync::Arc<str>>,
    /// 这张卡挂在哪个目标下（规划页：四象限的卡带它所属中期的色签；中期那栏的卡带它的长期）。谁来填见 design/views.md VW6。
    pub goal: Option<Goal>,
    /// 目标树里它挂在哪一行下（只给 `tree` 出；根是 None）。行按先根后子的顺序排。
    pub parent: Option<Id>,
    /// 这张卡本身是目标（有 `horizon`）时：哪一级、自己的颜色、下面做完了几张。
    pub level: Option<Level>,
    /// 区域色签：卡在哪块白板上（待办、最近）；进度行只带颜色。
    pub chip: Option<Chip>,
    /// 待确认提议在消息里是第几块（只给 `waiting` 来源出；`id` 是那条消息）。
    pub index: Option<usize>,
    /// 待确认提议是哪种工具提的（merge / supersede / propose_topic；只给 `waiting` 来源出）。
    pub tool: Option<String>,
}

impl Row {
    /// 按名字取一行的属性值（规范字段或列）。
    pub fn prop(&self, name: &str) -> Option<&Value> {
        self.props.iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }
}

/// 色签：`title` 是白板名（可以空），`tint` 是色板名（"#rrggbb" 也认，同 `Theme::family`）。
/// 区域色签出数时（命令层没有主题）只带 `region`，`tint` 在 feed 落地时由 kb-app `views.rs` 按 `Theme::region_tint` 填一次；
/// 目标色（进度条）出数时就是 `tint`。画的一方只认 `tint`。
#[derive(Clone, PartialEq, Debug)]
pub struct Chip {
    pub title: String,
    pub region: Option<Id>,
    pub tint: Option<String>,
}

/// 目标的远近（属性 `horizon`）：长期收中期，中期收短期和待办。谁收谁只看包含关系，这里只说是哪一级。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Horizon {
    Long,
    Mid,
    Short,
}

impl Horizon {
    pub fn parse(v: &Value) -> Option<Horizon> {
        match v {
            Value::Text(s) => match s.as_str() {
                "long" => Some(Horizon::Long),
                "mid" => Some(Horizon::Mid),
                "short" => Some(Horizon::Short),
                _ => None,
            },
            _ => None,
        }
    }

    /// 长期、中期收得下别的卡（拖卡挂上去、规划页的色签都认它们）；短期只是被挂的一层。
    pub fn owns(self) -> bool {
        self != Horizon::Short
    }
}

/// 目标行自己的那份：`tint` 是它的颜色（自己写了 `color` 就用，否则沿上层找，见 design/views.md），
/// `done` / `total` 是它下面（沿包含关系，所有层）带 `done` 的卡做完了几张、一共几张。
#[derive(Clone, PartialEq, Debug)]
pub struct Level {
    pub horizon: Horizon,
    pub tint: Option<String>,
    pub done: usize,
    pub total: usize,
}

/// 一行所属的目标：点亮筛选比的是 `id`，色签写 `title`、颜色取色板 `tint`（同区域色，"@src" "@soft" 按它取）。
#[derive(Clone, PartialEq, Debug)]
pub struct Goal {
    pub id: Id,
    pub title: String,
    pub tint: Option<String>,
}

/// 后台出好的一份（design/views.md「性能」）：kb-app 在后台线程上跑查询，界面只取、只画看得见的部分。
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Feed {
    pub rows: Vec<Row>,
    /// 热力图的按天数（别的画法是 None）。
    pub heat: Option<Heat>,
    /// 表格的列（属性名，标题不算）：视图写了 `columns` 就是它，否则是行里出现过的全部，按第一次出现的顺序。
    pub columns: Vec<String>,
    /// 表格各列的显示名，标题列在前（表格组件的 `Sheet::feed` 给）；空 = 视图的表格：列头就是属性名，标题列没有列头。
    pub heads: Vec<String>,
    /// 规范名 → 卡上的属性名（视图自己的 `fields` 盖在设置 `[view.fields]` 上）：画法写回时用，例如勾方框写 done。
    pub fields: Vec<(String, String)>,
    /// 拖一张卡进这个视图要写上的属性（属性名，frontmatter 写法的值）：查询里能写回的 `eq` 条件。空 = 这个视图不收卡。
    pub drop: Vec<(String, String)>,
    /// 在这个视图里新写一项时先带上的属性：查询里 `eq` / `has` 的值，再加上"只要求有这个属性"的键按设置 `[view.fresh]` 补的默认
    /// （四象限的 importance、周历的 due = 今天），写出来的卡一定落在这个视图里。
    pub fresh: Vec<(String, String)>,
    /// 看板按哪个属性分列（规范名或卡上的名字，同行里的键）：查询的 `group`。
    pub group: Option<String>,
    /// 点亮筛选（规划页点了一个目标）：只亮这个目标本身和挂在它下面的行，其余变淡。None = 全亮。
    pub focus: Option<Id>,
    /// 日历、时间线要读的钟（只给这两种画法出）：kb-scene 不读本机钟，窗口里的日子由出数时给，现在的时刻由 kb-app 每分钟盖一次。
    pub clock: Option<Clock>,
}

/// 日历 / 时间线的日期窗口（周 7 天按设置 `[view] week_start` 排，日 1 天，月是整周铺满的 5–6 周）和现在。
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Clock {
    pub days: Vec<Day>,
    /// 窗口对着的那一天（`YYYY-MM-DD`）：今天按界面上翻到的页挪过去；月视图靠它认"本月"，标签靠它写。
    pub anchor: String,
    /// 现在，`YYYY-MM-DDTHH:MM`（同 `Value::Date` 带时刻的写法）。
    pub now: String,
}

/// 日期窗口的翻页（日历、时间线标题行右边的三颗钮）：上一页、下一页、回到今天。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nav {
    Prev,
    Next,
    Today,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Day {
    /// `YYYY-MM-DD`。
    pub date: String,
    /// 周几（"周一"）。
    pub name: &'static str,
}

impl Feed {
    /// 规范名在卡上叫什么；没登记的规范名就用它自己。
    pub fn field<'a>(&'a self, name: &'a str) -> &'a str {
        self.fields.iter().find(|(k, _)| k == name).map_or(name, |(_, v)| v)
    }

    /// 这一行亮不亮：没有点亮筛选时都亮；有时只亮那个目标和挂在它下面的。长期→中期、中期→四象限是同一条规则。
    pub fn lit(&self, row: &Row) -> bool {
        self.focus.is_none_or(|f| row.id == f || row.goal.as_ref().is_some_and(|g| g.id == f))
    }
}

/// 一帧里看得见的视图组件各自的那一份：组件 id → 行。kb-app 后台出好整张表，白板按组件 id 取。
pub type Feeds = std::collections::HashMap<Id, std::sync::Arc<Feed>>;
