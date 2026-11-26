//! 区域：全局空间里的一块，一块白板就是一个区域（design/data.md）。
//! 自建页面（design/views.md「页面是不进地图的区域」）也是区域，多一个 `page` 标记：不画进白板、整理和白板概要都跳过它。

use serde::{Deserialize, Serialize};

use crate::Id;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Region {
    pub id: Id,
    pub name: String,
    /// 边界 [x0, y0, x1, y1]，世界坐标。页面不用它（页面坐标自成一套，见 views.md「排版」）。
    pub bounds: [f64; 4],
    /// 样式覆盖：同 Instance::style。
    pub style: Option<String>,
    /// 自建页面：Some(照哪个模板建的，`assets/pages/<名>.toml`；空串 = 空白页)；None = 白板。
    /// 存模板名而不是一个是非：第一次点"主页"时要认出"库里还没有照 home 建的页面"（views.md「默认页是数据」）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}
