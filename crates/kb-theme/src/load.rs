//! 加载：内置默认主题在最下面，用户文件一层层盖上去，合并成一棵 TOML 树后再换 token、转类型。
//! 任何一步出错就返回错误，调用方继续用旧主题（plan.md 5.5）。

use std::path::Path;

use toml::{Table, Value};

use crate::{Decor, Frame, NodePatch, Recipe, Rgba, Theme, region};

/// 编进程序的默认主题，用户文件都是盖在它上面的覆盖。
pub const EMBEDDED: &str = include_str!("../../../assets/theme/default.toml");

/// 画笔、色板的名单（功能名单，AI 命令和工具条共用的唯一来源，kb-command 读的也是这一份）。
const DRAW: &str = include_str!("../../../assets/draw.toml");

/// 四张桌面（设置 `[look] style`）：每份只写和 default.toml 不同的部分，整套换桌面、面、墨、影色（night 夜读连纸面一起沉入护眼暖炭暗纸）。
/// 暖白就是 default.toml 本身，它那份是空的。退役的旧风格在 assets/theme/retired/styles/，不加载。
pub const STYLES: [(&str, &str); 4] = [
    ("warm", include_str!("../../../assets/theme/styles/warm.toml")),
    ("cool", include_str!("../../../assets/theme/styles/cool.toml")),
    ("dark", include_str!("../../../assets/theme/styles/dark.toml")),
    ("night", include_str!("../../../assets/theme/styles/night.toml")),
];

/// 风格名 → 那份覆盖的 TOML 文本。不认识的名字当暖白（不加层），只在日志里说一声：设置写错不该让程序起不来。
pub fn style_layer(name: &str) -> &'static str {
    STYLES.iter().find(|(n, _)| *n == name).map(|(_, t)| *t).unwrap_or_else(|| {
        eprintln!("没有这个风格 {name}，用暖白");
        ""
    })
}

/// 内置主题 + 按顺序盖上的文件（不存在的跳过）：磁盘上的 default.toml、用户 theme.toml。
pub fn load(files: &[&Path]) -> Result<Theme, String> {
    load_with(files, &[], &[])
}

/// 同上，但在 before 和 after 两批文件之间按顺序插几层 TOML 文本（风格，kb-app themes.rs），
/// 用户文件放 after 仍能盖过它们。
pub fn load_with(before: &[&Path], overlays: &[&str], after: &[&Path]) -> Result<Theme, String> {
    load_tweaked(before, overlays, &|_| Ok(Table::new()), after)
}

/// 再多一层：由前面合好的 `[tokens]`（还没换 `$`）算出一层覆盖盖上去，用户文件（after）仍在它之上。
/// 字体设置那层要读原来的字体、字号 token（kb-app themes.rs）；在这里算，整套 TOML 只解析一遍。
pub fn load_tweaked(before: &[&Path], overlays: &[&str], tweak: &dyn Fn(&Table) -> Result<Table, String>, after: &[&Path]) -> Result<Theme, String> {
    let mut tree = merge_layers(&[EMBEDDED])?;
    let files = |files: &[&Path], tree: &mut Table| -> Result<(), String> {
        for f in files.iter().filter(|f| f.exists()) {
            kb_settings::merge(tree, parse(&std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?)?);
        }
        Ok(())
    };
    files(before, &mut tree)?;
    for o in overlays {
        kb_settings::merge(&mut tree, parse(o)?);
    }
    let layer = tweak(tree.get("tokens").and_then(Value::as_table).unwrap_or(&Table::new()))?;
    kb_settings::merge(&mut tree, Table::from_iter([("tokens".to_string(), Value::Table(layer))]));
    files(after, &mut tree)?;
    build(tree)
}

fn parse(text: &str) -> Result<Table, String> {
    text.parse::<Table>().map_err(|e| e.to_string())
}

fn merge_layers(layers: &[&str]) -> Result<Table, String> {
    let mut tree = Table::new();
    for text in layers {
        kb_settings::merge(&mut tree, parse(text)?);
    }
    Ok(tree)
}

/// 合并几段 TOML 文本，后者盖前者。
pub fn from_layers(layers: &[&str]) -> Result<Theme, String> {
    build(merge_layers(layers)?)
}

/// 合好的一棵 TOML 树 → 主题：换 token、转类型、核对名字。
fn build(mut tree: Table) -> Result<Theme, String> {
    let mut take = |k: &str| match tree.remove(k) {
        Some(Value::Table(t)) => t,
        _ => Table::new(),
    };
    let (mut tokens, palette, region, alias, ease) = (take("tokens"), take("palette"), take("region"), take("palette_alias"), take("ease"));
    // 源色也能当 token 引："$palette.sun"（便签色等，restyle-v3.md 1.6），全应用仍只有这一处写区域色。
    for (name, p) in &palette {
        let src = p.get("src").cloned().ok_or(format!("[palette.{name}] 没写 src"))?;
        tokens.insert(format!("palette.{name}"), src);
    }
    let mut value = Value::Table(tree);
    named_eases(&mut value, &ease);
    resolve(&mut value, &tokens)?;
    let mut region = Value::Table(region);
    resolve(&mut region, &tokens)?;
    let recipes: Vec<(String, Recipe)> = region
        .try_into::<Table>()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(k, v)| v.try_into().map(|r| (k.clone(), r)).map_err(|e: toml::de::Error| format!("[region] {k}: {e}")))
        .collect::<Result<_, _>>()?;
    // [heading.<名>] decor：色带、大标题这类标题装饰要皮肤装饰来画，不是样式字段。拿出来，加载完合进每套皮肤（Theme::dressed）。
    let heading_decor: Vec<(String, Value)> = value
        .get_mut("heading")
        .and_then(Value::as_table_mut)
        .map(|t| t.iter_mut().filter_map(|(n, h)| Some((n.clone(), h.as_table_mut()?.remove("decor")?))).collect())
        .unwrap_or_default();
    check_names(&value, &recipes, &elev_names(&value))?;
    // 框的皮肤 [frame.look.<名>] 只写和 [frame] 不同的字段：拿出来，各自盖在一份 [frame] 上再转类型（同一个深合并）。
    let looks = value.get_mut("frame").and_then(Value::as_table_mut).and_then(|f| f.remove("look"));
    let base = value.get("frame").and_then(Value::as_table).cloned().unwrap_or_default();
    let mut theme: Theme = value.try_into().map_err(|e: toml::de::Error| e.to_string())?;
    theme.recipes.clone_from(&recipes);
    for name in palette.keys() {
        let mut src = tokens[&format!("palette.{name}")].clone();
        resolve(&mut src, &tokens)?;
        let src = src.as_str().and_then(Rgba::parse).ok_or(format!("[palette.{name}] src 不是颜色"))?;
        theme.palette.insert(name.clone(), region::derive(src, &recipes));
    }
    // 旧色板名（白板数据里存着的）指回七色之一：加载时复制一份，读的人不用认别名。
    for (old, new) in &alias {
        if palette.contains_key(old) {
            return Err(format!("[palette_alias] {old} 和色板同名，会盖掉它"));
        }
        let family = new.as_str().and_then(|n| theme.palette.get(n)).cloned().ok_or(format!("[palette_alias] {old} 指向的色板不存在"))?;
        theme.palette.insert(old.clone(), family);
    }
    theme.tokens = tokens;
    for (name, look) in looks.and_then(|l| l.try_into::<Table>().ok()).unwrap_or_default() {
        let mut t = base.clone();
        kb_settings::merge(&mut t, look.try_into().map_err(|e: toml::de::Error| format!("[frame.look.{name}]: {e}"))?);
        let f: Frame = Value::Table(t).try_into().map_err(|e: toml::de::Error| format!("[frame.look.{name}]: {e}"))?;
        theme.frame_looks.insert(name, f);
    }
    for (name, decor) in heading_decor {
        let decor: Vec<Decor> = decor.try_into().map_err(|e: toml::de::Error| format!("[heading.{name}] decor: {e}"))?;
        for (skin_name, skin) in &theme.skin {
            let mut dressed = skin.clone();
            dressed.decor.extend(decor.iter().filter(|d| !skin.decor.contains(d)));
            theme.dressed.entry(skin_name.clone()).or_default().insert(name.clone(), dressed);
        }
    }
    let bar = &theme.float_bar;
    let lists: [(&str, &[String], &dyn Fn(&str) -> bool); 8] = [
        ("colors", &bar.colors, &|n| theme.palette.contains_key(n)),
        ("faces", &bar.faces, &|n| theme.face.contains_key(n)),
        ("headings", &bar.headings, &|n| theme.heading.contains_key(n)),
        ("types", &bar.types, &|n| theme.skin.contains_key(n)),
        ("sizes", &bar.sizes, &|n| theme.text.contains_key(n)),
        ("region_styles", &bar.region_styles, &|n| theme.frame_looks.contains_key(n)),
        ("sticky", std::slice::from_ref(&theme.global.sticky), &|n| theme.palette.contains_key(n)),
        ("tint", std::slice::from_ref(&bar.tint), &|n| theme.palette.contains_key(n)),
    ];
    if let Some((list, n)) = lists.iter().find_map(|(list, names, ok)| names.iter().find(|n| !ok(n.as_str())).map(|n| (list, n))) {
        return Err(format!("[float_bar] {list} 里的 {n} 不存在"));
    }
    if let Some(n) = bar.map_backdrops.iter().find(|n| !bar.region_styles.contains(n)) {
        return Err(format!("[float_bar] map_backdrops 里的 {n} 不在 region_styles 里"));
    }
    if let Some(n) = bar.faces.iter().find(|n| !theme.toolbar.faces.contains_key(*n)) {
        return Err(format!("[toolbar] faces 里没有卡面 {n} 的名字"));
    }
    let named = [("heading", &bar.headings), ("type", &bar.types), ("size", &bar.sizes), ("style", &bar.region_styles)];
    for (group, list) in named {
        // 区域样式在最前多一格"托盘"（不写）。
        let want = list.len() + usize::from(group == "style");
        if bar.names.get(group).map(Vec::len) != Some(want) {
            return Err(format!("[float_bar] names.{group} 要 {want} 个名字，和名单一一对应"));
        }
    }
    let cover = &theme.frame.cover;
    if let Some(g) = cover.glyphs.iter().find(|g| !theme.doodle.contains_key(*g)) {
        return Err(format!("[frame.cover] glyphs 里的线图 {g} 不在 [doodle] 里"));
    }
    let draw = parse(DRAW).expect("draw.toml");
    let names = |k: &str| -> Vec<String> { draw[k].as_array().expect("draw.toml 名单").iter().map(|n| n.as_str().expect("名字").to_string()).collect() };
    theme.stroke.brushes = names("brushes");
    theme.stroke.decos = names("decos");
    theme.stroke.colors = ["ink".to_string()].into_iter().chain(names("colors")).collect();
    // 皮肤名写错就退回 card，所以 card 必须在；功能的默认皮肤也必须存在。
    for (name, kind) in theme.kind.iter().map(|(n, k)| (n.as_str(), k.skin.as_str())).chain([("card", "card")]) {
        if !theme.skin.contains_key(kind) {
            return Err(format!("{name} 用的皮肤 {kind} 不存在"));
        }
    }
    // 画笔名写错（旧笔迹、贴纸、工具条）就退回 pen，所以 pen 必须在；列出来的画笔、贴纸都要存在。
    let missing = theme.stroke.brushes.iter().map(String::as_str).chain(theme.deco.values().map(|d| d.brush.as_str())).chain(["pen"]).find(|b| !theme.brush.contains_key(*b)).map(str::to_string);
    if let Some(b) = missing {
        return Err(format!("画笔 {b} 不存在"));
    }
    if let Some(c) = theme.stroke.colors.iter().find(|c| *c != "ink" && !theme.palette.contains_key(*c)) {
        return Err(format!("色板 {c} 不存在"));
    }
    // 皮肤的功能记号也是贴纸：写错的名字加载就报，不静默不画。
    if let Some(d) = theme.stroke.decos.iter().chain(theme.skin.values().filter_map(|s| s.mark.as_ref().map(|m| &m.deco))).find(|d| !theme.deco.contains_key(d.as_str())) {
        return Err(format!("贴纸 {d} 不存在"));
    }
    if let Some(c) = theme.recall.deck_colors.iter().find(|c| !theme.palette.contains_key(&c.id)) {
        return Err(format!("[recall] deck_colors 里的色板 {} 不存在", c.id));
    }
    Ok(theme)
}

/// [elev.*] 的名单。
fn elev_names(tree: &Value) -> Vec<String> {
    tree.get("elev").and_then(Value::as_table).map(|t| t.keys().cloned().collect()).unwrap_or_default()
}

/// 走一遍样式树：写了 "@名字" 而 [region] 没有这份配方、或 `elev = "名"` 不在 [elev] 里，都是写错，加载就报，不再静默不生效。
fn check_names(v: &Value, recipes: &[(String, Recipe)], elevs: &[String]) -> Result<(), String> {
    match v {
        Value::String(s) => match s.strip_prefix('@') {
            // solid 是源色本身（region.rs `derive` 一家的第一员），不是配方。
            Some(n) if n != "solid" && !recipes.iter().any(|(k, _)| k == n) => Err(format!("\"{s}\" 在 [region] 里没有这份配方")),
            _ => Ok(()),
        },
        Value::Array(a) => a.iter().try_for_each(|x| check_names(x, recipes, elevs)),
        Value::Table(t) => t.iter().try_for_each(|(k, x)| match x.as_str() {
            Some(n) if k == "elev" && !elevs.iter().any(|e| e == n) => Err(format!("elev = \"{n}\" 不在 [elev] 里")),
            _ => check_names(x, recipes, elevs),
        }),
        _ => Ok(()),
    }
}

/// 把 "$名字" 换成 [tokens] 里的值；整数一律转成小数（样式字段都是小数）。
fn resolve(v: &mut Value, tokens: &Table) -> Result<(), String> {
    expand(v, tokens, &mut Vec::new())
}

/// stack 是正在展开的 token 名；再碰到栈里的名字就是成环（含数组、表里引用的情况），报整条链。
fn expand(v: &mut Value, tokens: &Table, stack: &mut Vec<String>) -> Result<(), String> {
    match v {
        // mix(a, b, t) 里的 "$名字" 换成那个 token 的文字，再由 Rgba::parse 一次算完。
        Value::String(s) if s.starts_with("mix(") && s.contains('$') => {
            let mut out = String::new();
            let mut rest = s.as_str();
            while let Some(i) = rest.find('$') {
                out.push_str(&rest[..i]);
                let name_len = rest[i + 1..].find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).unwrap_or(rest.len() - i - 1);
                let mut t = Value::String(rest[i..i + 1 + name_len].to_string());
                expand(&mut t, tokens, stack)?;
                out.push_str(t.as_str().ok_or_else(|| format!("{} 里的 token 不是颜色", s))?);
                rest = &rest[i + 1 + name_len..];
            }
            out.push_str(rest);
            *s = out;
        }
        Value::String(s) if s.starts_with('$') => {
            let name = &s[1..];
            if stack.iter().any(|n| n == name) {
                stack.push(name.to_string());
                return Err(format!("token 成环：{}", stack.join(" → ")));
            }
            let found = tokens.get(name).cloned().ok_or_else(|| format!("没有这个 token: {s}"))?;
            stack.push(name.to_string());
            *v = found;
            expand(v, tokens, stack)?;
            stack.pop();
        }
        Value::Integer(i) => *v = Value::Float(*i as f64),
        Value::Array(a) => a.iter_mut().try_for_each(|x| expand(x, tokens, stack))?,
        Value::Table(t) => t.iter_mut().try_for_each(|(_, x)| expand(x, tokens, stack))?,
        _ => {}
    }
    Ok(())
}

/// 写的是 [ease] 里的名字（ease = "std"）就换成那条曲线的控制点，Ease 反序列化时读成 Bezier。
fn named_eases(v: &mut Value, ease: &Table) {
    match v {
        Value::Table(t) => {
            for (k, x) in t.iter_mut() {
                match x.as_str().and_then(|n| ease.get(n)) {
                    Some(points) if k == "ease" => *x = points.clone(),
                    _ => named_eases(x, ease),
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|x| named_eases(x, ease)),
        _ => {}
    }
}

impl Theme {
    /// 区域、实例的样式覆盖（domain 里存的 TOML 文本），可以用本主题的 token。
    pub fn parse_patch(&self, text: &str) -> Result<NodePatch, String> {
        let mut table = text.parse::<Table>().map_err(|e| e.to_string())?;
        crate::patch_text::upgrade(&mut table);
        let mut value = Value::Table(table);
        resolve(&mut value, &self.tokens)?;
        value.try_into().map_err(|e: toml::de::Error| e.to_string())
    }

    /// 区域样式里写的色板名；没写是 None。
    pub fn region_tint(&self, style: Option<&str>) -> Option<String> {
        self.parse_patch(style?).ok()?.tint
    }

    /// 区域色（全应用唯一一条规则，restyle-v3.md 1.6）：区域样式里的色板（含自选的 "#rrggbb"，走 `family`），取它那一家的 solid；没写色板是 None。
    /// 页、搜索、聊天、视图色签都调它。
    pub fn region_solid(&self, style: Option<&str>) -> Option<crate::Rgba> {
        self.family(&self.region_tint(style)?)?.get("solid")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(extra: &str) -> String {
        from_layers(&[EMBEDDED, extra]).err().expect("应该报错")
    }

    #[test]
    fn 写错的名字加载就报错() {
        assert!(from_layers(&[EMBEDDED]).is_ok());
        assert!(err("[frame]\nfill = \"@nope\"").contains("@nope"));
        assert!(err("[frame]\nelev = \"nope\"").contains("nope"));
        assert!(err("[palette_alias]\ncoral = \"sun\"").contains("同名"));
    }
}
