//! 手绘笔迹（design/ink.md，design/data.md `stroke` 表）。点已经在 kb-scene 采样、平滑过，这里只存结果。
//! 画笔、贴纸的样子全在主题（[brush.<名>]、[deco.<名>]），这里只记名字，所以加一种画笔不动存储。
//! 跟着卡走有两种：手画的圈按成员中心映射（fit = false），框、下划线、箭头、角上的贴纸按成员卡片矩形九宫格映射（fit = true）。
//! 画在编辑页上的笔迹带 `page` 挂点（page_anchor.rs）：points 是相对挂点的页面单位，不在任何白板上（region 是 Id(0)），parent / members 不填。

use serde::{Deserialize, Serialize};

use crate::{page_anchor::PageAnchor, Id};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Stroke {
    pub id: Id,
    pub region: Id,
    /// 画在哪个空间（框的实例 id）；空 = 根空间，旧数据没有这个字段也读成根空间。points 和 anchor 是那个空间的局部坐标。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Id>,
    /// 画笔名（主题 [brush.<名>]）。旧库里的 "pen"、"highlighter" 正好是两种画笔的名字。
    pub tool: String,
    /// [x, y, 压力 0–1]，所在空间的局部坐标。贴纸只有两点：贴纸横轴的起点和终点。
    pub points: Vec<[f64; 3]>,
    /// 色板名（取它的线色，换调色板时跟着变）或 "#rrggbb"（调色板的明度档、自选色，原样画）；不写用画笔自己的颜色。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// 粗细：画笔配方 width 的倍数；不写 = 1。画下时定死，之后改画笔小纸的滑杆不影响已有的笔迹。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
    /// 透明度：乘画笔配方的 alpha；不写 = 1。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<f32>,
    /// 末端画箭头。
    #[serde(default, skip_serializing_if = "is_false")]
    pub arrow: bool,
    /// 手写字，写在末端旁边。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// 贴纸名（主题 [deco.<名>]）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deco: Option<String>,
    /// 跟着的实例 id。空 = 空间笔迹。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<Id>,
    /// 画下时的参照框 [x0, y0, x1, y1]：fit = false 是成员中心的外接框，fit = true 是成员卡片矩形的并。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub fit: bool,
    /// 画在编辑页上：挂在哪篇笔记的哪儿。None = 白板上的笔迹。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<PageAnchor>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Stroke {
    /// 只有必填项的空间笔迹；其余字段按需改。
    pub fn new(id: Id, region: Id, tool: &str, points: Vec<[f64; 3]>) -> Stroke {
        Stroke { id, region, parent: None, tool: tool.into(), points, color: None, size: None, alpha: None, arrow: false, label: None, deco: None, members: Vec::new(), anchor: None, fit: false, page: None }
    }

    /// 点和参照框一起换坐标（换空间：换算是平移加缩放，九宫格映射照样成立）。
    pub fn remap(&mut self, f: impl Fn([f64; 2]) -> [f64; 2]) {
        for p in &mut self.points {
            let q = f([p[0], p[1]]);
            (p[0], p[1]) = (q[0], q[1]);
        }
        if let Some(a) = &mut self.anchor {
            let (lo, hi) = (f([a[0], a[1]]), f([a[2], a[3]]));
            *a = [lo[0], lo[1], hi[0], hi[1]];
        }
    }
}
