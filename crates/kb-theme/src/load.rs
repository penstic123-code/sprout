//! 加载：内置默认主题在最下面，用户文件一层层盖上去，合并成一棵 TOML 树后再换 token、转类型。
//! 任何一步出错就返回错误，调用方继续用旧主题（plan.md 5.5）。

use std::path::Path;

use toml::{Table, Value};

use crate::{NodePatch, Theme};

/// 编进程序的默认主题，用户文件都是盖在它上面的覆盖。
pub const EMBEDDED: &str = include_str!("../../../assets/theme/default.toml");

/// 画笔、色板的名单在命令层默认设置的 `[draw]`（功能名单，AI 命令和工具条共用的唯一来源）。
const DRAW: &str = include_str!("../../../assets/commands/defaults.toml");

/// 内置风格（assets/theme/styles/）：每份只写和 default 不同的部分。实验室的风格清单在 lab/styles.js，两边同一组文件。
pub const STYLES: [(&str, &str); 3] = [
    ("blueprint", include_str!("../../../assets/theme/styles/blueprint.toml")),
    ("ink", include_str!("../../../assets/theme/styles/ink.toml")),
    ("bauhaus", include_str!("../../../assets/theme/styles/bauhaus.toml")),
];

/// 内置主题 + 按顺序盖上的文件（不存在的跳过）。
pub fn load(files: &[&Path]) -> Result<Theme, String> {
    load_styled(files, None, &[])
}

/// 层的顺序：内置默认 → below（磁盘上的 default.toml）→ 风格 → above（用户 theme.toml）。
/// "default" 等于不加风格；风格名不认识（含已退役的 chalk、kraft、riso，退役文件在 assets/theme/retired/）也当作不加，只在日志里说一声。
pub fn load_styled(below: &[&Path], style: Option<&str>, above: &[&Path]) -> Result<Theme, String> {
    let read = |f: &&Path| std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()));
    let mut texts = vec![EMBEDDED.to_string()];
    for f in below.iter().filter(|f| f.exists()) {
        texts.push(read(f)?);
    }
    if let Some(name) = style.filter(|s| *s != "default") {
        match STYLES.iter().find(|(n, _)| *n == name) {
            Some((_, text)) => texts.push(text.to_string()),
            None => eprintln!("没有这个风格 {name}，用默认"),
        }
    }
    for f in above.iter().filter(|f| f.exists()) {
        texts.push(read(f)?);
    }
    from_layers(&texts.iter().map(String::as_str).collect::<Vec<_>>())
}

/// 合并几段 TOML 文本，后者盖前者。
pub fn from_layers(layers: &[&str]) -> Result<Theme, String> {
    let mut tree = Table::new();
    for text in layers {
        kb_settings::merge(&mut tree, text.parse::<Table>().map_err(|e| e.to_string())?);
    }
    let tokens = match tree.remove("tokens") {
        Some(Value::Table(t)) => t,
        _ => Table::new(),
    };
    let mut value = Value::Table(tree);
    resolve(&mut value, &tokens)?;
    let mut theme: Theme = value.try_into().map_err(|e: toml::de::Error| e.to_string())?;
    theme.tokens = tokens;
    let names = |k: &str| -> Vec<String> { DRAW.parse::<Table>().expect("命令默认设置")["draw"][k].as_array().expect("[draw] 名单").iter().map(|n| n.as_str().expect("名字").to_string()).collect() };
    theme.stroke.brushes = names("brushes");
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
    if let Some(d) = theme.stroke.decos.iter().find(|d| !theme.deco.contains_key(d.as_str())) {
        return Err(format!("贴纸 {d} 不存在"));
    }
    if let Some(c) = theme.paint.papers.iter().find(|c| !theme.palette.contains_key(*c)) {
        return Err(format!("调色盘的色板 {c} 不存在"));
    }
    if let Some(k) = theme.paint.skins.iter().find(|k| !theme.skin.contains_key(*k)) {
        return Err(format!("调色盘的皮肤 {k} 不存在"));
    }
    Ok(theme)
}

/// 把 "$名字" 换成 [tokens] 里的值；整数一律转成小数（样式字段都是小数）。
fn resolve(v: &mut Value, tokens: &Table) -> Result<(), String> {
    expand(v, tokens, &mut Vec::new())
}

/// stack 是正在展开的 token 名；再碰到栈里的名字就是成环（含数组、表里引用的情况），报整条链。
fn expand(v: &mut Value, tokens: &Table, stack: &mut Vec<String>) -> Result<(), String> {
    match v {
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

impl Theme {
    /// 区域、实例的样式覆盖（domain 里存的 TOML 文本），可以用本主题的 token。
    pub fn parse_patch(&self, text: &str) -> Result<NodePatch, String> {
        let mut value = Value::Table(text.parse::<Table>().map_err(|e| e.to_string())?);
        resolve(&mut value, &self.tokens)?;
        value.try_into().map_err(|e: toml::de::Error| e.to_string())
    }
}
