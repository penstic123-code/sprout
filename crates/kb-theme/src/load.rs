//! 加载：内置默认主题在最下面，用户文件一层层盖上去，合并成一棵 TOML 树后再换 token、转类型。
//! 任何一步出错就返回错误，调用方继续用旧主题（plan.md 5.5）。

use std::path::Path;

use toml::{Table, Value};

use crate::{NodePatch, Theme};

/// 编进程序的默认主题，用户文件都是盖在它上面的覆盖。
pub const EMBEDDED: &str = include_str!("../../../assets/theme/default.toml");

/// 内置主题 + 按顺序盖上的文件（不存在的跳过）。
pub fn load(files: &[&Path]) -> Result<Theme, String> {
    let mut texts = vec![EMBEDDED.to_string()];
    for f in files.iter().filter(|f| f.exists()) {
        texts.push(std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?);
    }
    from_layers(&texts.iter().map(String::as_str).collect::<Vec<_>>())
}

/// 合并几段 TOML 文本，后者盖前者。
pub fn from_layers(layers: &[&str]) -> Result<Theme, String> {
    let mut tree = Table::new();
    for text in layers {
        merge(&mut tree, text.parse::<Table>().map_err(|e| e.to_string())?);
    }
    let tokens = match tree.remove("tokens") {
        Some(Value::Table(t)) => t,
        _ => Table::new(),
    };
    let mut value = Value::Table(tree);
    resolve(&mut value, &tokens)?;
    let mut theme: Theme = value.try_into().map_err(|e: toml::de::Error| e.to_string())?;
    theme.tokens = tokens;
    // 皮肤名写错就退回 card，所以 card 必须在；功能的默认皮肤也必须存在。
    for (name, kind) in theme.kind.iter().map(|(n, k)| (n.as_str(), k.skin.as_str())).chain([("card", "card")]) {
        if !theme.skin.contains_key(kind) {
            return Err(format!("{name} 用的皮肤 {kind} 不存在"));
        }
    }
    Ok(theme)
}

/// 表逐层深合并；其余值整个替换。
fn merge(base: &mut Table, top: Table) {
    for (k, v) in top {
        match (base.get_mut(&k), v) {
            (Some(Value::Table(b)), Value::Table(t)) => merge(b, t),
            (_, v) => {
                base.insert(k, v);
            }
        }
    }
}

/// 把 "$名字" 换成 [tokens] 里的值；整数一律转成小数（样式字段都是小数）。
fn resolve(v: &mut Value, tokens: &Table) -> Result<(), String> {
    match v {
        Value::String(s) if s.starts_with('$') => {
            *v = tokens.get(&s[1..]).cloned().ok_or_else(|| format!("没有这个 token: {s}"))?;
            resolve(v, tokens)?;
        }
        Value::Integer(i) => *v = Value::Float(*i as f64),
        Value::Array(a) => a.iter_mut().try_for_each(|x| resolve(x, tokens))?,
        Value::Table(t) => t.iter_mut().try_for_each(|(_, x)| resolve(x, tokens))?,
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
