//! [ui.page]、[ui.page_text]、[ui.page_print]、[ui.page_edit]：编辑页的版面、字、照片、编辑（design/editor.md「编辑页」「主题段」）；
//! [ui.focus]、[ui.focus_text]：聚焦看（白板上卡放大到中间，同一份页面排版，ui-redesign.md「白板编辑规矩」聚焦看）。
//! 纸是 [ui.page_paper]（一个 kb-ui 部件的样子：面色、圆角、高度）；纸上的墨线、代码块的桌面色、红、细线、划线仍取这张卡的卡片级样式（kb-scene page/doc.rs）。
//! 尺寸全是逻辑像素（乘系统缩放成屏幕像素），编辑页不随白板缩放。

use std::collections::HashMap;

use serde::Deserialize;

use crate::{Rgba, ShadowStyle, TextStyle};

/// [ui.page]：纸放在哪、版心多宽、块和块之间留多少。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageRule {
    /// 沉浸（restyle-v3.md S1）：纸宽 paper_w（一行约 34 字，不随窗口变宽），窗口窄时两边至少留 side；纸顶离窗口顶 paper_top，
    /// 纸底出画面 past（长纸往下翻）。纸本身是 [ui.page_paper]（面色、圆角 l、e2）。
    pub paper_w: f32,
    pub side: f32,
    pub paper_top: f32,
    pub past: f32,
    /// 版心在纸里的 [左右, 上] 留白：版心宽 = 纸宽 − 2 × pad[0]。
    pub pad: [f32; 2],
    /// 正文在纸底淡出：离纸底 fade[0] 开始淡、fade[1] 淡没（状态行坐在这条带里）。
    pub fade: [f32; 2],
    /// 打开时纸从下面 rise 浮上来、桌面淡入；关上反过来（[motion.page]）。
    pub rise: f32,
    /// 深色卡面（字比底亮）上，代码块、表头这些"比纸深一点"的底从纸色往墨色推多少（0–1）。
    pub dark_shade: f32,
    /// 深色卡面上选区底从纸色往墨色推多少（0–1，浅色选区底配浅字看不清）。
    pub dark_select: f32,
    /// 纸外的钮：返回、"⋯" 离窗口 [左右, 上]；返回和路径之间 bar_gap。状态行底离窗口底 foot，记录钮之间 foot_gap。
    pub bar: [f32; 2],
    pub bar_gap: f32,
    pub foot: f32,
    pub foot_gap: f32,
    /// 状态行的两句：写回了；字数（{} 换成数字）。
    pub saved: String,
    pub count: String,
    /// 一半（只留给阅读页，S7）：纸浮在右半边，左边离中线 half_gap，上、右离边 half_edge；影子换成更深的 half_shadow。
    pub half_gap: f32,
    pub half_edge: f32,
    #[serde(deserialize_with = "crate::style::shadow_style")]
    pub half_shadow: ShadowStyle,
    /// 一半时版心左边距收到 half_left，右边至少留 margin_note + note_gap（页边批注要有地方写）。
    pub half_left: f32,
    pub margin_note: f32,
    pub note_gap: f32,
    /// 一半时版心上边留白；内容底下多留 bottom（翻到底时最后一块离开淡出带）。
    pub half_top: f32,
    pub bottom: f32,
    /// 一半时大标题的字号（铺满时是 [ui.page_text] title 的字号）。
    pub title_half: f32,
    /// 大标题 → 元信息的空；元信息几项之间的空；页头到正文的空。
    pub meta_gap: f32,
    pub meta_space: f32,
    /// 元信息行末的区域色签：色块 [宽, 高]、圆角，色块到区域名的空。
    pub chip: [f32; 2],
    pub chip_radius: f32,
    pub chip_gap: f32,
    pub body_gap: f32,
    /// 块之间的空；小节标题、引文、照片、三个墨点、关系前面换成各自更大的空。相邻的列表项之间不留。
    pub block_gap: f32,
    pub heading_gap: f32,
    /// 各级标题（H1–H6）相对 `[ui.page_text] heading` 字号的倍数。
    pub heading_scale: [f32; 6],
    pub quote_gap: f32,
    pub photo_gap: f32,
    pub dots_gap: f32,
    pub rel_gap: f32,
    /// 关系那道细线到第一行字的空。
    pub rel_pad: f32,
    /// 列表项开头的圆点 [宽, 高]，离版心左边 bullet_x；每层缩进 indent（字从一个 indent 起）。
    pub bullet: [f32; 2],
    pub bullet_x: f32,
    pub indent: f32,
    /// 可折叠列表项左侧的折角：[边长, 线宽, 离左边的空]；展开时用 fold_dim 淡化；折叠时圆点外圈一层柔晕 [直径, 透明度]。
    pub fold: [f32; 3],
    pub fold_dim: f32,
    pub fold_halo: [f32; 2],
    /// 待办：方框边长、框线宽、框和字的空、一行的行高（字号的倍数）。勾的线宽取 check_width。
    pub check_box: f32,
    pub box_width: f32,
    pub check_width: f32,
    pub todo_gap: f32,
    pub todo_line: f32,
    /// 引文：左边一条区域色竖条（宽 quote_bar，没有区域色就是墨），字从 quote_indent 起，出处离引文 by_gap。
    pub quote_indent: f32,
    pub quote_bar: f32,
    pub by_gap: f32,
    /// 代码块的内边距 [左右, 上下]。
    pub code_pad: [f32; 2],
    /// Markdown 表格单元格的内边距 [左右, 上下]。
    pub table_pad: [f32; 2],
    /// 分隔（`Rule`）：居中三个小墨点的直径和间距。
    pub dot: f32,
    pub dot_gap: f32,
    /// 关系名字之间写的分隔；关系那一行的类别词和名字之间的空。
    pub rel_sep: String,
    pub rel_key_gap: f32,
    /// 关系的类别词：contains = 被谁包含，reference = 被谁的正文提到，semantic = 没单独写词的语义关系；语义关系的类型名（supports……）写了就用它自己的词。
    pub relation: HashMap<String, String>,
    /// 建议关系（AI 提议、没确认）的字色再乘这个透明度。
    pub suggested: f32,
}

/// [ui.page_text]：编辑页的字（比白板卡片大，单独一组）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageText {
    /// 手写大标题（一半时字号换成 [ui.page] title_half）。
    #[serde(deserialize_with = "crate::style::text_style")]
    pub title: TextStyle,
    #[serde(deserialize_with = "crate::style::text_style")]
    pub heading: TextStyle,
    #[serde(deserialize_with = "crate::style::text_style")]
    pub body: TextStyle,
    #[serde(deserialize_with = "crate::style::text_style")]
    pub quote: TextStyle,
    /// 小字：路径、元信息、引文出处、照片说明、关系的类别词。
    #[serde(deserialize_with = "crate::style::text_style")]
    pub small: TextStyle,
    /// 关系里的名字（可点）。
    #[serde(deserialize_with = "crate::style::text_style")]
    pub rel: TextStyle,
    #[serde(deserialize_with = "crate::style::text_style")]
    pub code: TextStyle,
    /// 做完的待办：字淡下去（再压一道 strike 划线）。
    #[serde(deserialize_with = "crate::style::text_style")]
    pub done: TextStyle,
}

/// [ui.page_print]：满版照片（restyle-v3.md 2.4）。宽度是逻辑像素。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PagePrint {
    /// 图比版心左右各宽出 bleed，裁成 radius 的圆角；竖图按高不超过窗口高 × max_h 收（收窄后居中）。
    pub bleed: f32,
    pub radius: f32,
    pub max_h: f32,
    /// 不在知识库里的图（网址）、读不出尺寸的文件：空图位按这个宽高比。
    pub blank: f32,
    /// 说明文字离照片下沿、离左边。
    pub caption_gap: f32,
    pub caption_x: f32,
}

/// [ui.page_edit]：在页上打字（design/editor.md「所见即所得的编辑」）。宽度是逻辑像素。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageEdit {
    /// 光标的宽、颜色；选区的底色；输入法组字下划线的粗。
    pub caret: f32,
    pub ink: Rgba,
    pub selection: Rgba,
    /// 光标所在那块露出来的 Markdown 符号（`**`、`#`、`[[ ]]`……）的颜色：看得见、能删，又比字淡。
    pub marker: Rgba,
    pub compose: f32,
    /// 停手多久（毫秒）把改过的块写回文件。
    pub save_idle: f32,
    /// `[[` 补全一次列几张卡。
    pub complete_rows: f32,
    /// 光标一闪：亮多久、灭多久（毫秒）；打字、挪光标时先常亮，停手后从亮开始闪。egui 的输入框也取这一份（kb-app egui_layer.rs）。
    pub blink: [f32; 2],
    /// 停手多久（毫秒）后光标不再闪、常亮：静止的窗口不再每秒醒两次。窗口没焦点时同样常亮。
    pub blink_idle: f32,
    /// 打字时光标离纸的上沿、淡出带至少留多远（逻辑像素）：靠近了页就滑过去（[motion] page_scroll）。
    pub follow: f32,
}

/// [ui.focus]：聚焦看的卡放在露出来的白板中间（kb-app focus_view.rs）。宽度是逻辑像素。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FocusRule {
    /// 卡宽 card_w（窗口窄时两边至少留 side）；高随内容，最高占白板高的 max_h，再多在卡里滚。
    pub card_w: f32,
    pub side: f32,
    pub max_h: f32,
    /// 卡里字离纸边：[左右, 上下]。
    pub pad: [f32; 2],
    /// 后面白板压的墨色罩（不模糊）。
    pub veil: Rgba,
}

/// [ui.play]：播放一块白板 / 一个框里的卡（kb-app play_view.rs）：当前那张大大地放在中间（宽高同 [ui.focus]），
/// 前后两张缩小、变淡，悬在左右只露一部分。长度是逻辑像素。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayRule {
    /// 卡至少多高（宽的几倍）：一句话的卡也是一张卡的样子，不扁成一条。
    pub min_h: f32,
    /// 两边那张缩到几倍、压多深的墨（纸不透明，像退到暗处）；离中间那张的空隙（中间卡边到旁边卡边）。
    pub side_scale: f32,
    pub side_shade: f32,
    pub side_gap: f32,
    /// 里面还放着东西的卡（子框）后面叠两张纸，每张错开多远。
    pub stack: f32,
    /// 后面白板压的罩（和别的弹层同一份 $veil）；shade 是两边那张压的墨。
    pub veil: Rgba,
    pub shade: Rgba,
    /// 下面那条（‹ 3 / 12 ›）离白板底边多远。
    pub bar_gap: f32,
    /// 滚轮攒够这么多（逻辑像素）换一张；拖动松手时按速度往前多看这么多秒（甩一下就换）。
    pub wheel: f32,
    pub fling: f32,
    /// 拖过头时的阻力（拖 1 像素走几像素）。
    pub rubber: f32,
    /// 读的顺序：中心的上下差在这么多（世界逻辑像素）以内算同一行。
    pub row: f32,
}
