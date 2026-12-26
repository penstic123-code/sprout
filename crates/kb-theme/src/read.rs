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
    /// 阅读页：一半时书占窗口宽的 split；纸宽一半 page_w、铺满 fill_w（窗口窄了收）；纸距 page_gap；
    /// 第一页离窗口顶 top；书的左右至少留 side。
    pub split: f32,
    pub page_w: f32,
    pub fill_w: f32,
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
    /// 几句字：顶行名字、封面下的钮、"摘"、顶栏页码（两个 {}：当前页、总页数）。
    pub title: String,
    pub start: String,
    pub take: String,
    /// 选区动作条里 注 钮的悬停名字（和 take 一样只有图标，名字在签上）。
    pub note: String,
    /// 选区动作条里 制卡 钮的悬停名字（和 take / note 一样只有图标，名字在签上）。
    pub card: String,
    pub pages: String,
    /// 顶行加书钮的字；没有书时书架中央那个空书位的宽高（逻辑像素，点它也加书）。
    pub add: String,
    pub slot: [f32; 2],
    /// 一本书最多留几页的文字层（按最近看过的页留，超出的丢最久没看的；翻回去再取）。
    pub text_cap: f32,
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
    /// 阅读页各块的版面数（逻辑像素；顺序写在每行里）。
    /// 分屏右缘热区半宽；书区宽 ≥ 窗口宽的 wide 倍就按铺满排纸；回跳、翻页取"当前页"的参考线在窗口高的 focus 处。
    pub edge_slop: f32,
    pub wide: f32,
    pub focus: f32,
    /// 浮层（选区动作条、样式面板、T 标注框）离书区左右、离顶栏和窗底的最小空隙：[左右, 上下]。T 标注输入框的宽高。
    pub float_gap: [f32; 2],
    pub note_box: [f32; 2],
    /// 搜索条：[宽, 最窄, 高, 离书区左缘]；条里的钮 [边长, 离条右缘, 钮距]；页数格 [宽, 与钮的距离]；输入框 [左内缩, 上下内缩, 最窄]。
    pub search: [f32; 4],
    pub search_btn: [f32; 3],
    pub search_count: [f32; 2],
    pub search_input: [f32; 3],
    /// 目录抽屉：[最宽, 占书区宽的比, 离书区左缘, 离顶栏, 离窗底, 内边距]。
    pub toc: [f32; 6],
    /// 选区动作条：色点 [直径, 点距, 色点与摘/注钮的间隔]；钮 [宽, 高, 钮距, 条内边距]；离选区的空隙、放在选区下方时离窗底的空隙。
    pub bar_dot: [f32; 3],
    pub bar_act: [f32; 4],
    pub bar_off: [f32; 2],
    /// 样式面板：[宽, 高, 离底栏]；色点 [直径, 点距, 离面板顶]；粗细三档 [宽, 高, 离面板底]。
    pub pop: [f32; 3],
    pub pop_dot: [f32; 3],
    pub pop_seg: [f32; 3],
    /// 选中的色点外圈：[离点, 线宽]。
    pub ring: [f32; 2],
    /// 页上文字标注：[页上字号, 最小, 最大, 框宽加, 框最窄, 行高倍, 字左内缩]；底框透明度、描边透明度、描边粗。
    pub ink_text: [f32; 7],
    pub ink_box: [f32; 3],
    /// 搜索命中高亮透明度：[当前这处, 其余]；拖选预览的透明度。
    pub hit_alpha: [f32; 2],
    pub sel_alpha: f32,
    /// 文字摘录的标注：[填充透明度, 底线透明度, 底线粗]。
    pub mark_line: [f32; 3],
    /// 右侧白板切换钮：[最窄宽, 字右边留的倍数（乘 bar_gap）]。
    pub switch: [f32; 2],
    /// 多行书架：首行书底离顶行底部的距离、行距、末行书底到视口底部的留白（逻辑像素）。
    pub row_top: f32,
    pub row_step: f32,
    pub row_bottom: f32,
    /// 平铺封面书架：[封面宽, 封面高, 左侧书脊装订条宽, 横向书距, 悬停上浮高, 书底到书名签间距]（逻辑像素）。
    pub cover_grid: [f32; 6],
    /// EPUB 矢量分页：虚拟页纸尺寸 [宽, 高]（点）、页内边距 [左右, 上下]（点）。
    pub epub_page: [f32; 2],
    pub epub_inset: [f32; 2],
    /// EPUB 字号倍数：[正文相对 page_text.body, 一级标题相对正文, 二级及以上标题相对正文, 代码块相对正文]。
    pub epub_scale: [f32; 4],
    /// EPUB 行高：[正文, 标题, 引文, 代码]。
    pub epub_line: [f32; 4],
    /// EPUB 块间距与缩进（点）：[段后, 标题前, 标题后, 引文左缩进, 代码块内边距]。
    pub epub_step: [f32; 5],
    /// EPUB 引文竖条与代码底：[竖条粗(点), 竖条到字(点), 代码块底透明度]。
    pub epub_bar: [f32; 3],
    /// EPUB 标题防孤行最小剩余高（点）、列表项悬挂缩进（点）、页脚页码 [字号(点), 离页底(点), 透明度]。
    pub epub_min_room: f32,
    pub epub_list_indent: f32,
    pub epub_footer: [f32; 3],
    /// 左右翻页模式：[页上下离顶底栏留白, 翻页钮离页边间距, 书区左右最小留边, 滚轮切页阈值]（逻辑像素）。
    pub paged_margin: [f32; 4],
}
