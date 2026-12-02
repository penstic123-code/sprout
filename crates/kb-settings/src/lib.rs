//! 分层设置：编进程序的默认值在最下面，知识库文件夹里的 `settings.toml` 逐项盖上去。
//! 主题的分层合并也用同一个 `merge`，所以"后者盖前者、表递归合并"全程序只有一条规则。
//! 只管 TOML 树，不认识具体字段：各 crate 自己把合并好的树转成自己的类型。

use std::{fs, io, path::Path};

use toml::{Table, Value};

/// 知识库设置文件名。
const FILE: &str = "settings.toml";

/// 把 `over` 逐项并进 `base`：表递归合并，其余整项替换。
pub fn merge(base: &mut Table, over: Table) {
    for (k, v) in over {
        match (base.get_mut(&k), v) {
            (Some(Value::Table(b)), Value::Table(o)) => merge(b, o),
            (_, v) => {
                base.insert(k, v);
            }
        }
    }
}

/// 在一段覆盖文本（TOML）上只改一个顶层键，别的键原样留下；`value` 为 None = 清掉这个键。一个键都不剩返回 None（没有覆盖）。
/// 原文本解析不了就不改（Err）：那是用户手写的，不能被一次点击冲掉。浮条（kb-theme `PatchEdit`）和命令层（`set_cover`）改覆盖都走这一处。
/// 键按字母排、注释不保留（工作区没有 toml_edit，为这点不加依赖）。
pub fn set_key(text: Option<&str>, key: &str, value: Option<&str>) -> Result<Option<String>, String> {
    let mut t: Table = text.map_or(Ok(Table::new()), str::parse).map_err(|e| e.to_string())?;
    match value {
        Some(v) => t.insert(key.to_string(), Value::String(v.to_string())),
        None => t.remove(key),
    };
    Ok((!t.is_empty()).then(|| t.to_string()))
}

/// 读知识库的 `settings.toml`：只有"文件不存在"才算没有；读不了（权限、被占用）是错，不能悄悄当成全默认再被下一次 `set` 覆盖掉。
fn read(vault: &Path) -> Result<Option<Table>, String> {
    match fs::read_to_string(vault.join(FILE)) {
        Ok(text) => text.parse().map(Some).map_err(|e| format!("{FILE} 读不懂：{e}")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{FILE} 读不了：{e}")),
    }
}

/// 默认值 + 知识库的 `settings.toml`（没有这个文件就全用默认；vault 为 None 也是）。
pub fn load(defaults: &str, vault: Option<&Path>) -> Result<Table, String> {
    let mut all: Table = defaults.parse().map_err(|e| format!("默认设置坏了：{e}"))?;
    if let Some(file) = vault.map(read).transpose()?.flatten() {
        merge(&mut all, file);
    }
    Ok(all)
}

/// 只改知识库 `settings.toml` 里的一项（path 是表名一路下去，最后一个是键），其余原样保留；注释会丢。
/// 先写临时文件再改名：中途崩溃留下的是旧文件或新文件，不会是写了一半的。
pub fn set(vault: &Path, path: &[&str], value: Value) -> Result<(), String> {
    let mut all = read(vault)?.unwrap_or_default();
    let over = path.iter().rev().fold(value, |inner, key| Value::Table(Table::from_iter([(key.to_string(), inner)])));
    if let Value::Table(t) = over {
        merge(&mut all, t);
    }
    let tmp = vault.join(format!("{FILE}.tmp"));
    fs::write(&tmp, toml::to_string(&all).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    fs::rename(&tmp, vault.join(FILE)).map_err(|e| e.to_string())
}
