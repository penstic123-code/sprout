//! [ui.page]、[ui.page_text]、[ui.page_print]、[ui.page_edit]：编辑页的版面、字、照片、编辑（design/editor.md「编辑页」「主题段」）。
//! 纸本身就是卡片那份纸（[node.card] 一路合出来的样式：纸色、纸纹、厚度、影子；代码块和空图位的桌面色 fill2、红 accent、细线 sep、划线 strike、纸外缘 edge），这里不另写。
//! 尺寸全是逻辑像素（乘系统缩放成屏幕像素），编辑页不随白板缩放。

use std::collections::HashMap;

use serde::Deserialize;

use crate::{Rgba, ShadowStyle, TextStyle};

/// [ui.page]：纸放在哪、版心多宽、块和块之间留多少。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageRule {
    /// 铺满时纸离白板侧四边多远；窗口宽到 wide（逻辑像素）起换成 gutter_wide。纸的下边出画面（多出一个 gutter），像长纸往下翻。
    pub gutter: f32,
    pub gutter_wide: f32,
    pub wide: f32,
    /// 一半时纸浮在白板侧右半边：左边离中线 half_gap，上、右离边 half_edge；影子换成更深的 half_shadow（盖在卡片纸的环境影上）。
    pub half_gap: f32,
    pub half_edge: f32,
    #[serde(deserialize_with = "crate::style::shadow_style")]
    pub half_shadow: ShadowStyle,
    /// 版心宽 = min(col, 纸宽 × col_share)；左边距 = max(col_left, 纸宽 × col_left_share)。
    pub col: f32,
    pub col_share: f32,
    pub col_left: f32,
    pub col_left_share: f32,
    /// 一半时版心左边距收到 half_left，右边至少留 margin_note + note_gap（页边批注要有地方写）。
    pub half_left: f32,
    pub margin_note: f32,
    pub note_gap: f32,
    /// 版心上下留白（一半时上边是 half_top）。
    pub top: f32,
    pub half_top: f32,
    pub bottom: f32,
    /// 一半时大标题的字号（铺满时是 [ui.page_text] title 的字号）。
    pub title_half: f32,
    /// 路径小字 → 大标题、大标题 → 元信息的空；元信息几项之间的空。
    pub crumb_gap: f32,
    pub meta_gap: f32,
    pub meta_space: f32,
    /// 标题和正文分界的短粗墨线：[宽, 高]，上下各留 rule_before / rule_after。
    pub rule: [f32; 2],
    pub rule_before: f32,
    pub rule_after: f32,
    /// 块之间的空；小节标题、引文、照片、三个墨点、关系前面换成各自更大的空。相邻的列表项之间不留。
    pub block_gap: f32,
    pub heading_gap: f32,
    pub quote_gap: f32,
    pub photo_gap: f32,
    pub dots_gap: f32,
    pub rel_gap: f32,
    /// 关系那道细线到第一行字的空。
    pub rel_pad: f32,
    /// 列表项开头的短墨线 [长, 粗]，离版心左边 bullet_x；每层缩进 indent（字从一个 indent 起）。
    pub bullet: [f32; 2],
    pub bullet_x: f32,
    pub indent: f32,
    /// 待办：方框边长、框线宽、框和字的空、一行的行高（字号的倍数）。勾的线宽取 check_width。
    pub check_box: f32,
    pub box_width: f32,
    pub check_width: f32,
    pub todo_gap: f32,
    pub todo_line: f32,
    /// 引文：字从 quote_indent 起，大引号往上提 quote_lift，出处离引文 by_gap。
    pub quote_indent: f32,
    pub quote_lift: f32,
    pub by_gap: f32,
    /// 代码块的内边距 [左右, 上下]。
    pub code_pad: [f32; 2],
    /// 分隔（`Rule`）：居中三个小墨点的直径和间距。
    pub dot: f32,
    pub dot_gap: f32,
    /// 路径小字层级之间、关系名字之间写的分隔；关系那一行的类别词和名字之间的空。
    pub crumb_sep: String,
    pub rel_sep: String,
    pub rel_key_gap: f32,
    /// 关系的类别词：contains = 被谁包含，reference = 被谁的正文提到，semantic = 没单独写词的语义关系；语义关系的类型名（supports……）写了就用它自己的词。
    pub relation: HashMap<String, String>,
    /// 建议关系（AI 提议、没确认）的字色再乘这个透明度。
    pub suggested: f32,
    /// 右上角工具条：最右一个按钮离纸右上角 [右, 上]，按钮之间 tool_gap（按钮本身是 [ui.icon_button]）。
    pub tools: [f32; 2],
    pub tool_gap: f32,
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
    /// 大引号（颜色不用：第一个引文的是红 accent，其余是墨 rule 色）。
    #[serde(deserialize_with = "crate::style::text_style")]
    pub mark: TextStyle,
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

/// [ui.page_print]：贴在纸上的冲印照片（design/editor.md「插入图片」怎么画）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PagePrint {
    /// 相纸色和一圈白边宽。
    pub paper: Rgba,
    pub border: f32,
    /// 按笔记和块序号歪在 ±tilt 度之间。
    pub tilt: f32,
    /// 宽 = 版心 × share；竖图按高不超过窗口高 × max_h 收。
    pub share: f32,
    pub max_h: f32,
    /// 不在知识库里的图（网址）、读不出尺寸的文件：空图位按这个宽高比。
    pub blank: f32,
    /// 贴着的两层影：接触影、环境影。
    #[serde(deserialize_with = "crate::style::shadow_style")]
    pub shadow: ShadowStyle,
    #[serde(deserialize_with = "crate::style::shadow_style")]
    pub shadow2: ShadowStyle,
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
    pub compose: f32,
    /// 停手多久（毫秒）把改过的块写回文件。
    pub save_idle: f32,
    /// `[[` 补全一次列几张卡。
    pub complete_rows: usize,
}
