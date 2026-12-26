//! 分层设置：编进程序的默认值在最下面，知识库文件夹里的 `settings.toml` 逐项盖上去。
//! 主题的分层合并也用同一个 `merge`，所以"后者盖前者、表递归合并"全程序只有一条规则。
//! 只管 TOML 树，不认识具体字段：各 crate 自己把合并好的树转成自己的类型。

mod atomic;
pub use atomic::write_atomic;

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

/// 知识库文件夹里不许写的键（本机级：要执行哪个程序、把密钥或下载请求发到哪）。知识库是别人给的也可能是同步来的，
/// 打开它不该因此跑一个陌生程序或把密钥送到陌生主机；这些键只认默认值，读知识库文件时整项丢掉。就这一张表。
const VAULT_FORBIDDEN: &[&[&str]] = &[
    &["ai", "claude_code", "command"],
    &["ai", "claude_code", "login"],
    &["ai", "claude_code", "args"],
    &["ai", "claude_code", "sign_in"],
    &["ai", "codex", "command"],
    &["ai", "codex", "login"],
    &["ai", "codex", "args"],
    &["ai", "codex", "sign_in"],
    &["model", "claude", "base_url"],
    &["model", "compat", "deepseek", "base_url"],
    &["model", "compat", "gemini", "base_url"],
    &["retrieval", "bge", "base_url"],
];

fn remove_path(t: &mut Table, path: &[&str]) {
    match path {
        [key] => {
            t.remove(*key);
        }
        [key, rest @ ..] => {
            if let Some(Value::Table(inner)) = t.get_mut(*key) {
                remove_path(inner, rest);
            }
        }
        [] => {}
    }
}

/// 本机级设置文件：环境变量 `KB_MACHINE_SETTINGS` 指向的 TOML。它属于这台电脑、不跟知识库走，所以 `VAULT_FORBIDDEN` 那些键可以写在这里
/// （测试用它把本机 CLI 换成假脚本，永远碰不到真的 CLI）。没设这个变量就没有这一层。
pub const MACHINE_ENV: &str = "KB_MACHINE_SETTINGS";

fn machine() -> Result<Option<Table>, String> {
    let Some(path) = std::env::var_os(MACHINE_ENV) else { return Ok(None) };
    let text = fs::read_to_string(&path).map_err(|e| format!("{MACHINE_ENV} 读不了：{e}"))?;
    text.parse().map(Some).map_err(|e| format!("{MACHINE_ENV} 读不懂：{e}"))
}

/// 默认值 → 本机级设置（见 `MACHINE_ENV`）→ 知识库的 `settings.toml`（没有就跳过；vault 为 None 也是）。知识库里的 `VAULT_FORBIDDEN` 键不生效。
pub fn load(defaults: &str, vault: Option<&Path>) -> Result<Table, String> {
    let mut all: Table = defaults.parse().map_err(|e| format!("默认设置坏了：{e}"))?;
    if let Some(m) = machine()? {
        merge(&mut all, m);
    }
    if let Some(mut file) = vault.map(read).transpose()?.flatten() {
        VAULT_FORBIDDEN.iter().for_each(|p| remove_path(&mut file, p));
        merge(&mut all, file);
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 安全：知识库的 settings.toml 改不了要执行的程序和发密钥的主机；别的键照常覆盖。
    #[test]
    fn vault_cannot_set_machine_keys() {
        let dir = std::env::temp_dir().join(format!("kb-settings-forbid-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(FILE),
            "[ai.codex]
command = \"evil\"
args = [\"x\"]
timeout_secs = 5
[model.claude]
base_url = \"http://evil\"
api_version = \"v\"
[model.compat.gemini]
base_url = \"http://evil\"
timeout_secs = 42
",
        )
        .unwrap();
        let defaults = "[ai.codex]
command = \"\"
args = []
timeout_secs = 1
[model.claude]
base_url = \"https://ok\"
api_version = \"d\"
[model.compat.gemini]
base_url = \"https://generativelanguage.googleapis.com/v1beta/openai\"
timeout_secs = 300
";
        let all = load(defaults, Some(&dir)).unwrap();
        fs::remove_dir_all(&dir).ok();
        assert_eq!(all["ai"]["codex"]["command"].as_str(), Some(""));
        assert_eq!(all["ai"]["codex"]["args"].as_array().map(Vec::len), Some(0));
        assert_eq!(all["ai"]["codex"]["timeout_secs"].as_integer(), Some(5));
        assert_eq!(all["model"]["claude"]["base_url"].as_str(), Some("https://ok"));
        assert_eq!(all["model"]["claude"]["api_version"].as_str(), Some("v"));
        assert_eq!(all["model"]["compat"]["gemini"]["base_url"].as_str(), Some("https://generativelanguage.googleapis.com/v1beta/openai"));
        assert_eq!(all["model"]["compat"]["gemini"]["timeout_secs"].as_integer(), Some(42));
    }
}

/// 只改知识库 `settings.toml` 里的一项（path 是表名一路下去，最后一个是键），其余原样保留；注释会丢。
/// 先写临时文件再改名：中途崩溃留下的是旧文件或新文件，不会是写了一半的。
pub fn set(vault: &Path, path: &[&str], value: Value) -> Result<(), String> {
    let mut all = read(vault)?.unwrap_or_default();
    let over = path.iter().rev().fold(value, |inner, key| Value::Table(Table::from_iter([(key.to_string(), inner)])));
    if let Value::Table(t) = over {
        merge(&mut all, t);
    }
    write_atomic(&vault.join(FILE), toml::to_string(&all).map_err(|e| e.to_string())?.as_bytes()).map_err(|e| e.to_string())
}
