//! 命令层设置：默认值在 `assets/commands/defaults.toml`，`[import]` 在取文字、导入共用的 `assets/import/defaults.toml`，
//! 知识库文件夹里的 `settings.toml` 逐项覆盖（kb-settings）。

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

/// 两个文件的表不重名，接起来就是一份 TOML。
const DEFAULTS: &str = concat!(include_str!("../../../assets/commands/defaults.toml"), include_str!("../../../assets/import/defaults.toml"));

#[derive(Clone, Debug, Deserialize)]
pub struct Settings {
    pub replay: ReplaySettings,
    pub relations: RelationSettings,
    pub similar: SimilarSettings,
    pub topic: TopicSettings,
    pub keep: KeepSettings,
    pub recall: RecallSettings,
    pub space: SpaceSettings,
    /// 存好的属性查询（design/properties.md），`query { view }` 按名字取；"今天"是其中的 `today`。
    pub views: HashMap<String, kb_domain::prop::Query>,
    pub view: ViewSettings,
    /// 自建页面的格子（design/views.md「排版」）。
    pub page: PageSettings,
    pub output: crate::OutputSettings,
    /// `[import]` 表和取文字（kb-reader）、导入（kb-import）共用，这里只认 read 要的那一项。
    pub import: ImportSettings,
    pub usage: UsageSettings,
    pub stats: StatsSettings,
    pub summary: SummarySettings,
    pub here: HereSettings,
    pub read: ReadSettings,
    pub inbox: InboxSettings,
    pub ai_demo: AiDemoSettings,
}

/// `[here]`：`kb here` 打印多少、等软件多久。
#[derive(Clone, Debug, Deserialize)]
pub struct HereSettings {
    pub max_chars: usize,
    pub timeout_ms: u64,
}

/// `[read]`：read 一张卡时长列表给几条、没点名的附件带多少字。
#[derive(Clone, Debug, Deserialize)]
pub struct ReadSettings {
    pub max_links: usize,
    pub file_preview_chars: usize,
}

/// `[ai_demo]`：AI 演示板里卡怎么排（design/ai-demo.md「板里怎么排」）。摆放由命令层写进库，读不到主题，所以格子的数在这里；
/// 样子的数（光圈、落下）在主题 `[ai_demo]`。每一步从新的一行起，一行 cols 张，满了往下折；pitch = 相邻两格中心的 [横, 竖] 距离（世界单位）。
#[derive(Clone, Debug, Deserialize)]
pub struct AiDemoSettings {
    pub cols: usize,
    pub pitch: [f64; 2],
}

/// `[inbox]`：收集盒页的命令（inbox、last_organize）。
#[derive(Clone, Debug, Deserialize)]
pub struct InboxSettings {
    /// 每张卡给多少字的正文头。
    pub text_chars: usize,
    /// 整理的两个操作隔得超过这么多秒就算两轮。
    pub run_gap: i64,
}

/// `[summary]`：白板概要列多少张卡。
#[derive(Clone, Debug, Deserialize)]
pub struct SummarySettings {
    pub max_items: usize,
}

/// `[stats]`：note_stats 不写 days 时按天给多少天。
#[derive(Clone, Debug, Deserialize)]
pub struct StatsSettings {
    pub days: u32,
}

/// `[usage]`：模型用量怎么折算（`kb <库> usage` 的等价全价输入、`usage_days` 的花费）。
#[derive(Clone, Debug, Deserialize)]
pub struct UsageSettings {
    pub write_rate: f64,
    pub read_rate: f64,
    /// 读取倍率和默认不同的模型。
    pub read_rates: HashMap<String, f64>,
    /// 每百万 token 的美元价 [输入, 输出]；没列的模型不算花费。
    pub prices: HashMap<String, [f64; 2]>,
}

impl UsageSettings {
    pub fn read_rate(&self, model: &str) -> f64 {
        self.read_rates.get(model).copied().unwrap_or(self.read_rate)
    }

    /// 等价全价输入：三项输入按倍率折成全价输入的 token 数。
    pub fn full_input(&self, model: &str, t: &kb_domain::Tokens) -> f64 {
        t.input as f64 + self.write_rate * t.cache_write as f64 + self.read_rate(model) * t.cache_read as f64
    }

    /// 花费（美元）；价目里没有这个模型就是 None（不猜）。
    pub fn cost(&self, model: &str, t: &kb_domain::Tokens) -> Option<f64> {
        let [i, o] = self.prices.get(model)?;
        Some((self.full_input(model, t) * i + t.output as f64 * o) / 1e6)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct ImportSettings {
    /// read 读一个附件，取出的文字最多返回这么多字。
    pub read_chars: usize,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ViewSettings {
    /// 视图用的字段：规范名 → 默认的属性名（design/views.md）。有序，行里的键按这个顺序。
    pub fields: std::collections::BTreeMap<String, String>,
    /// 没写 `color` 的顶层目标按 id 从这里取一个颜色（区域色名，design/views.md「目标层级」）。
    pub goal_colors: Vec<String>,
    /// 一周从周几开始（0 = 周一 … 6 = 周日；周历用）。
    pub week_start: u32,
    /// 视图里新写一项时，查询只要求"有这个属性"（`exists`）的键先写什么（属性名 → 值，`today` = 今天；没列的键不写）。
    #[serde(default)]
    pub fresh: std::collections::BTreeMap<String, String>,
}

impl ViewSettings {
    /// 规范名在卡上叫什么：视图自己的 `fields` 盖在设置 `[view.fields]` 上，都没写就是规范名本身。
    /// 视图出行和换父都问这一处；没有视图（换父）就只看设置。
    pub fn field<'a>(&'a self, view: Option<&'a kb_domain::view::View>, name: &'a str) -> &'a str {
        view.and_then(|v| v.fields.get(name)).or_else(|| self.fields.get(name)).map_or(name, String::as_str)
    }
}

/// 自建页面的格子：页面坐标整宽 `width`，一格 `grid`（页面单位），一块至少 `min` 格。
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct PageSettings {
    pub width: f64,
    pub grid: f64,
    pub min: [f64; 2],
}

#[derive(Clone, Debug, Deserialize)]
pub struct RecallSettings {
    /// FSRS 参数（kb-domain recall.rs）。
    #[serde(flatten)]
    pub fsrs: kb_domain::recall::Params,
    /// review_queue 一次最多给几张到期卡、几张新卡。
    pub queue: usize,
    pub new_per_queue: usize,
    /// 稳定度到这么多天算"记住了"，连着的学习进度推到 verified。
    pub verified_days: f64,
    /// 卡包可选的颜色（区域色名，design/recall.md「卡包」）。
    pub deck_colors: Vec<String>,
    /// 收集盒那一包的颜色，不在可选里。
    pub inbox_color: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SpaceSettings {
    /// 没写白板名时放哪块（place、attach、excerpt、draw 共用）。
    pub default_board: String,
    /// 新建白板的范围 [宽, 高]（世界坐标，从原点起）。
    pub board_size: [f64; 2],
    pub slot: [f64; 2],
    pub scale: f64,
    pub pad: f64,
    /// 留白的另外两档 [紧, 松]：pad 的倍数，实例的 `pad` 列是它的下标（design/canvas-objects.md「框的样式和背景」）。
    pub pads: [f64; 2],
    /// 框顶上的名字版面：高 = 框身短边的这么多倍（kb-layout `Geometry::title_band`）。
    pub title_band: f64,
    /// 名字版面高的上限：一张卡槽高的这么多倍（kb-layout `Geometry::title_max`）。
    pub title_max: f64,
    /// 每个子项默认只画最粗的几条合并线（白板读，design/space.md 规则 4），悬停显示全部。
    pub lines: usize,
    /// 子白板取色的顺序（区域七色名；和主题 `[float_bar] colors` 同一份，kb-app 有测试盯着一致），见 board_tint.rs。
    pub tints: Vec<String>,
}

impl SpaceSettings {
    /// 一块新白板（place 摆到不存在的区域、keep 做成白板共用）。
    pub fn new_board(&self, name: &str) -> kb_domain::Region {
        kb_domain::Region { id: crate::ids::new_id(), name: name.into(), bounds: [0.0, 0.0, self.board_size[0], self.board_size[1]], style: None, page: None }
    }

    pub fn geometry(&self) -> kb_layout::space::Geometry {
        kb_layout::space::Geometry { slot: self.slot, scale: self.scale, pad: self.pad, pads: self.pads, title_band: self.title_band, title_max: self.title_max }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct TopicSettings {
    /// 新主题卡放在成员上方多远（世界坐标）。
    pub gap: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RelationSettings {
    /// 每张卡同时挂着的建议关系上限（design/organize.md 自动连接）。
    pub suggest_cap: usize,
    /// 用户随手连线不指定类型时用的关系类型。
    pub default_type: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReplaySettings {
    pub cache_size: usize,
}

impl Settings {
    /// vault 为 None：只用默认值（测试、没有知识库文件夹的场合）。
    pub fn load(vault: Option<&Path>) -> Result<Settings, String> {
        toml::Value::Table(kb_settings::load(DEFAULTS, vault)?).try_into().map_err(|e| format!("命令层设置不对：{e}"))
    }

    /// 打开知识库用的：设置文件有错就说一声、用默认值，不挡着打开。程序和 kb / kb-mcp 都走这一个，免得一边能开一边拒绝。
    pub fn load_or_default(vault: &Path) -> Settings {
        Settings::load(Some(vault)).unwrap_or_else(|e| {
            eprintln!("命令层设置有错，用默认值：{e}");
            Settings::load(None).expect("默认命令层设置")
        })
    }
}

/// 聊天选中的几轮做成白板（命令 keep）：卡按网格摆，第一张的中心、列数、格距（世界坐标）。
#[derive(Clone, Debug, Deserialize)]
pub struct KeepSettings {
    pub title_chars: usize,
    pub columns: usize,
    pub origin: [f64; 2],
    pub step: [f64; 2],
}

/// `[similar]`：`similar` 命令不写 k 时返回几条。
#[derive(Clone, Debug, Deserialize)]
pub struct SimilarSettings {
    pub k: usize,
}
