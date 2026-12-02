//! kb-app 里各页量字用的就是 kb-text 的 `Measurer`（量的和画的是同一套排版、同一批字体；用户字体由 kb_text::fonts::install
//! 开窗前装好，所以聊天栏、面包屑、提案条、导航栏各持有一个也都拿得到）。接口是 `kb_text::Measure`（kb_ui 也导出它）。
pub type Measure = kb_text::Measurer;
