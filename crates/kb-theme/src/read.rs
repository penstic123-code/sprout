//! [ui.read]：书架和阅读页的版面数、书上标记（design/ui-redesign.md「阅读规矩」，样张 v3-read.js 的 SH / RD）。
//! 按钮、路径、纸面、字是普通部件（round_button、square_button、page_paper、read_*）；这里只放摆放、书脊、标记用的数和几句字。
//! 尺寸是逻辑像素（乘系统缩放成屏幕像素）。

use serde::Deserialize;

use crate::Rgba;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadRule {
    /// 书架顶行（"阅读 n 本"）离白板露出来那块的 [左, 上]；书架底（书站的那条线）在那块高度的 floor 处。
    pub head: [f32; 2],
    pub floor: f32,
    /// 书脊宽：每 100 页 per100，夹在 spine[0]..spine[1]；书高在 tall[0]..tall[1] 里按书定；封面宽 = 书高 × cover；书距 gap。
    pub per100: f32,
    pub spine: [f32; 2],
    pub tall: [f32; 2],
    pub cover: f32,
    pub gap: f32,
    /// 悬停往上抽出多少；转身时最多错切多少（横向缩放 + 错切近似透视，vello 是二维的）。
    pub lift: f32,
    pub skew: f32,
    /// 书脊左亮右暗（圆脊）：左边叠白的透明度、右边叠黑的透明度。
    pub round: [f32; 2],
    /// 书脊颜色，按书轮流取；字的深浅按底色亮度挑 read_spine_light / read_spine_dark。
    pub spines: Vec<Rgba>,
    /// 封面下那一行（页数 + 钮）离封面多远。
    pub bar_gap: f32,
    /// 阅读页：一半时书占窗口宽的 split；纸宽一半 page_w、铺满 fill_w（窗口窄了收）；缩放钮轮流切 zoom；纸距 page_gap；
    /// 第一页离窗口顶 top；书的左右至少留 side。
    pub split: f32,
    pub page_w: f32,
    pub fill_w: f32,
    pub zoom: Vec<f32>,
    pub page_gap: f32,
    pub top: f32,
    pub side: f32,
    /// 顶栏三枚圆钮之间、离路径多远。
    pub tool_gap: f32,
    /// 拖过 drag 才算选字；按下点离字 slop 以内算点在字上。
    pub drag: f32,
    pub slop: f32,
    /// 选区底色。
    pub select: Rgba,
    /// 书上标记（朱红，几何线，不走画笔）：颜色；下划线 [最粗处, 离字]；框过的四角 [角长, 粗]。
    pub mark: Rgba,
    pub line: [f32; 2],
    pub crop: [f32; 2],
    /// 框选摘录的框（淡填充加柔影，不描边）：[静止填充透明度, 回跳时填充透明度, 柔影模糊（逻辑像素）, 柔影透明度]。
    pub mark_box: [f32; 4],
    /// 几句字：顶行名字和本数（{} 换数字）、封面下的钮和页数、"摘"、顶栏页码（两个 {}：当前页、总页数）。
    pub title: String,
    pub count: String,
    pub start: String,
    pub total: String,
    pub take: String,
    /// 选区动作条里 注 钮的悬停名字（和 take 一样只有图标，名字在签上）。
    pub note: String,
    pub pages: String,
    /// 顶行加书钮的字；没有书时书架中央那个空书位的宽高（逻辑像素，点它也加书）。
    pub add: String,
    pub slot: [f32; 2],
    /// 一本书最多留几页的文字层（按最近看过的页留，超出的丢最久没看的；翻回去再取）。
    pub text_cap: usize,
    /// 阅读页顶栏热区高占 top 的比例；手绘采样最小步长（PDF 点）；框选最小宽高（PDF 点）；橡皮擦命中半径（PDF 点）。
    pub top_bar_ratio: f32,
    pub ink_step: f32,
    pub crop_min: f32,
    pub eraser_pt: f32,
    /// 荧光笔 / 画笔线宽：[PDF 点宽, 最小逻辑像素宽]；荧光笔透明度：[书页笔迹, 工具栏图标]。
    pub hl_width: [f32; 2],
    pub pen_width: [f32; 2],
    pub hl_alpha: [f32; 2],
    /// 工具栏图标几何（逻辑像素）：荧光笔 [dx, dy, 线宽]、画笔 [外dx, 内dx, dy, 线宽]。
    pub hl_icon: [f32; 3],
    pub pen_icon: [f32; 4],
}
