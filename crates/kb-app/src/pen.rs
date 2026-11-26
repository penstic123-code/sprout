//! 画笔小纸里用户调过的东西（设置 `[pen]`，design/editor.md「画笔种类和颜色」）：每种画笔的粗细、透明度，橡皮擦大小，
//! 收藏的笔，最近用过的颜色。只管读、取值和要写回的那一项；主题只给默认数和范围（[stroke] size_range 等），
//! 没存过的就用默认（粗细、透明度 1，橡皮擦 [stroke.eraser] width）。`[pen] default_brush / default_color` 归设置页（S5），不在这里。
//! 读在命令线程（settings.rs 随 Settings 一起读），写走 ops.rs 的 `Request::Pen`（只改 settings.toml 里那一项）。

use std::collections::HashMap;

use kb_theme::Theme;
use toml::{Table, Value};

/// 一支收藏的笔：画笔、颜色（色板名 / "#rrggbb"，None = 画笔自己的颜色）、粗细倍数、透明度倍数。
#[derive(Clone, Debug, PartialEq)]
pub struct Favorite {
    pub brush: String,
    pub color: Option<String>,
    pub size: f32,
    pub alpha: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pen {
    size: HashMap<String, f32>,
    opacity: HashMap<String, f32>,
    eraser: Option<f32>,
    pub favorites: Vec<Favorite>,
    pub recent: Vec<String>,
}

/// 要写回 settings.toml 的一项：`[pen]` 下的路径和值。
pub type Save = (Vec<String>, Value);

fn num(v: &Value) -> Option<f32> {
    v.as_float().or(v.as_integer().map(|i| i as f64)).map(|f| f as f32)
}

fn nums(t: Option<&Value>) -> HashMap<String, f32> {
    t.and_then(Value::as_table).into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), num(v)?))).collect()
}

impl Pen {
    /// 从合好的设置树里取 `[pen]`。写坏的项跳过（用户手改的文件不该让画笔用不了）。
    pub fn read(all: &Table) -> Pen {
        let Some(p) = all.get("pen").and_then(Value::as_table) else { return Pen::default() };
        let favorite = |v: &Value| {
            let t = v.as_table()?;
            let f = |k: &str| t.get(k).and_then(num).unwrap_or(1.0);
            Some(Favorite { brush: t.get("brush")?.as_str()?.into(), color: t.get("color").and_then(Value::as_str).map(String::from), size: f("size"), alpha: f("opacity") })
        };
        Pen {
            size: nums(p.get("size")),
            opacity: nums(p.get("opacity")),
            eraser: p.get("eraser").and_then(num),
            favorites: p.get("favorites").and_then(Value::as_array).into_iter().flatten().filter_map(favorite).collect(),
            recent: p.get("recent").and_then(Value::as_array).into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect(),
        }
    }

    /// 这种画笔的粗细倍数（夹在主题范围里）。
    pub fn size(&self, brush: &str, theme: &Theme) -> f32 {
        let [lo, hi] = theme.stroke.size_range;
        self.size.get(brush).copied().unwrap_or(1.0).clamp(lo, hi)
    }

    pub fn alpha(&self, brush: &str, theme: &Theme) -> f32 {
        let [lo, hi] = theme.stroke.alpha_range;
        self.opacity.get(brush).copied().unwrap_or(1.0).clamp(lo, hi)
    }

    /// 橡皮擦半径（屏幕逻辑像素）。
    pub fn eraser(&self, theme: &Theme) -> f32 {
        let [lo, hi] = theme.stroke.eraser_range;
        self.eraser.unwrap_or(theme.stroke.eraser.width).clamp(lo, hi)
    }

    pub fn set_size(&mut self, brush: &str, v: f32) -> Save {
        self.size.insert(brush.into(), v);
        (vec!["size".into(), brush.into()], Value::Float(v as f64))
    }

    pub fn set_alpha(&mut self, brush: &str, v: f32) -> Save {
        self.opacity.insert(brush.into(), v);
        (vec!["opacity".into(), brush.into()], Value::Float(v as f64))
    }

    pub fn set_eraser(&mut self, v: f32) -> Save {
        self.eraser = Some(v);
        (vec!["eraser".into()], Value::Float(v as f64))
    }

    /// 收藏整张写回（数组整项替换，删一个、加一个都是写这一项）。
    pub fn save_favorites(&self) -> Save {
        let one = |f: &Favorite| {
            let mut t = Table::new();
            t.insert("brush".into(), Value::String(f.brush.clone()));
            if let Some(c) = &f.color {
                t.insert("color".into(), Value::String(c.clone()));
            }
            t.insert("size".into(), Value::Float(f.size as f64));
            t.insert("opacity".into(), Value::Float(f.alpha as f64));
            Value::Table(t)
        };
        (vec!["favorites".into()], Value::Array(self.favorites.iter().map(one).collect()))
    }

    /// 用了一个自选色 / 明度档的颜色：挪到最近用色的最前面，最多 max 个。色板名和画笔自己的颜色网格里本来就有，不记。
    pub fn used(&mut self, color: &str, max: usize) -> Option<Save> {
        if !color.starts_with('#') || self.recent.first().is_some_and(|c| c == color) {
            return None;
        }
        self.recent.retain(|c| c != color);
        self.recent.insert(0, color.into());
        self.recent.truncate(max);
        Some((vec!["recent".into()], Value::Array(self.recent.iter().cloned().map(Value::String).collect())))
    }
}
