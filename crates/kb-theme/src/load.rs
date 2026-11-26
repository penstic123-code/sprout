//! 加载：内置默认主题在最下面，用户文件一层层盖上去，合并成一棵 TOML 树后再换 token、转类型。
//! 任何一步出错就返回错误，调用方继续用旧主题（plan.md 5.5）。

use std::path::Path;

use toml::{Table, Value};

use crate::{Frame, NodePatch, Theme};

/// 编进程序的默认主题，用户文件都是盖在它上面的覆盖。
pub const EMBEDDED: &str = include_str!("../../../assets/theme/default.toml");

/// 画笔、色板的名单在命令层默认设置的 `[draw]`（功能名单，AI 命令和工具条共用的唯一来源）。
const DRAW: &str = include_str!("../../../assets/commands/defaults.toml");

/// 内置主题 + 按顺序盖上的文件（不存在的跳过）：磁盘上的 default.toml、用户 theme.toml。
/// 退役的风格在 assets/theme/retired/styles/，不加载。
pub fn load(files: &[&Path]) -> Result<Theme, String> {
    load_with(files, "", &[])
}

/// 同上，但在 before 和 after 两批文件之间插一层 TOML 文本（由设置生成的覆盖，kb-app themes.rs），用户文件放 after 仍能盖过它。
pub fn load_with(before: &[&Path], overlay: &str, after: &[&Path]) -> Result<Theme, String> {
    let mut texts = vec![EMBEDDED.to_string()];
    let read = |files: &[&Path], texts: &mut Vec<String>| -> Result<(), String> {
        for f in files.iter().filter(|f| f.exists()) {
            texts.push(std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?);
        }
        Ok(())
    };
    read(before, &mut texts)?;
    texts.push(overlay.to_string());
    read(after, &mut texts)?;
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
    // 框的皮肤 [frame.look.<名>] 只写和 [frame] 不同的字段：拿出来，各自盖在一份 [frame] 上再转类型（同一个深合并）。
    let looks = value.get_mut("frame").and_then(Value::as_table_mut).and_then(|f| f.remove("look"));
    let base = value.get("frame").and_then(Value::as_table).cloned().unwrap_or_default();
    let mut theme: Theme = value.try_into().map_err(|e: toml::de::Error| e.to_string())?;
    theme.tokens = tokens;
    for (name, look) in looks.and_then(|l| l.try_into::<Table>().ok()).unwrap_or_default() {
        let mut t = base.clone();
        kb_settings::merge(&mut t, look.try_into().map_err(|e: toml::de::Error| format!("[frame.look.{name}]: {e}"))?);
        let f: Frame = Value::Table(t).try_into().map_err(|e: toml::de::Error| format!("[frame.look.{name}]: {e}"))?;
        theme.frame_looks.insert(name, f);
    }
    if let Some(f) = theme.paint.frames.iter().find(|f| !theme.frame_looks.contains_key(*f)) {
        return Err(format!("调色盘的框皮肤 {f} 不存在"));
    }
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
