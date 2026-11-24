//! 不写命令时的帮助：从各命令自己声明的 JSON Schema 生成，每个命令一行用途，每个参数一行"名（类型，必填）说明"。
//! schema 是唯一的参数说明（kb-command），这里只是换一种给人看的排法。

use serde_json::Value;

pub fn text(commands: &[(&str, Value)]) -> String {
    let mut out = String::from("用法：kb <知识库文件夹> <命令> [名=值 ...]\n");
    for (name, schema) in commands {
        out += &format!("\n{name}  {}\n", schema["description"].as_str().unwrap_or(""));
        let required: Vec<&str> = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        for (arg, s) in schema["properties"].as_object().into_iter().flatten() {
            let need = if required.contains(&arg.as_str()) { "，必填" } else { "" };
            out += &format!("  {arg}（{}{need}）{}\n", kind(s), s["description"].as_str().unwrap_or(""));
        }
    }
    out
}

/// 参数类型的简写：枚举列出可选值，数组带上元素类型。
fn kind(s: &Value) -> String {
    if let Some(options) = s["enum"].as_array() {
        return options.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" | ");
    }
    match s["type"].as_str() {
        Some("array") => format!("{} 的数组", kind(&s["items"])),
        Some(t) => t.to_string(),
        None => "任意".into(),
    }
}
