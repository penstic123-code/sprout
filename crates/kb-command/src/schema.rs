//! 命令参数的 JSON Schema：写法的小助手和执行前的校验。
//! 每个命令在自己的文件里用这些助手声明 schema（唯一的参数说明）；
//! 工具定义、MCP、CLI 帮助都读这一份，校验也按这一份。只覆盖用到的子集：
//! object、string、integer、number、boolean、array、enum、required。

use serde_json::{json, Map, Value};

/// 命令的参数对象：`desc` 是给 AI / 帮助看的一句话用途，`props` 是 (字段名, 字段 schema)，`required` 是必填字段名。
pub fn obj(desc: &str, props: &[(&str, Value)], required: &[&str]) -> Value {
    let props: Map<String, Value> = props.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    json!({ "type": "object", "description": desc, "properties": props, "required": required })
}

fn typed(ty: &str, desc: &str) -> Value {
    json!({ "type": ty, "description": desc })
}

pub fn string(desc: &str) -> Value {
    typed("string", desc)
}

/// 装 id 的参数（卡片 / 实例 / 区域 / 消息…的 id，也可能是标题）：带 `ID_MARK`，模型写的 `#n` 由 `model_text::decode` 按这个标记换回长 id。
/// 文字参数（title、body、note…）不带，写 "#1" 就是 "#1"。
pub fn id(desc: &str) -> Value {
    json!({ "type": "string", "description": desc, ID_MARK: true })
}

/// id 的数组。
pub fn ids(desc: &str) -> Value {
    array(desc, id(desc))
}

pub const ID_MARK: &str = "x-id";
/// 标在 batch 步骤的 `args` 上：它按同一步 `name` 命令的 schema 解码。
pub const ARGS_MARK: &str = "x-command-args";

pub fn integer(desc: &str) -> Value {
    typed("integer", desc)
}

pub fn number(desc: &str) -> Value {
    typed("number", desc)
}

pub fn boolean(desc: &str) -> Value {
    typed("boolean", desc)
}

pub fn one_of(desc: &str, options: &[&str]) -> Value {
    json!({ "type": "string", "enum": options, "description": desc })
}

/// 数组：`items` 是元素的 schema。
pub fn array(desc: &str, items: Value) -> Value {
    json!({ "type": "array", "items": items, "description": desc })
}

/// 两个数的数组，如坐标、尺寸。
/// 属性查询的一个条件（query 命令和视图的 `query.filter` 共用）。
pub fn cond() -> Value {
    json!({ "type": "object", "required": ["key", "op"], "properties": {
        "key": string("属性名；title、kind、status、created（创建那天）、updated（最后改动的版本号，越大越新，只排序比大小）、boards（所在白板名，列表）、topics（所在主题名，列表）是卡本身的"),
        "op": one_of("比较方式；ne 时缺这个属性也算，has 是列表里有这一项或文字里含这段", kb_domain::prop::OPS),
        "value": string("和 frontmatter 一样的写法，如 2026-11-30、true、3；today 是今天"),
    } })
}

/// 属性查询的一条排序。
pub fn order() -> Value {
    json!({ "type": "object", "required": ["key"], "properties": {
        "key": string("属性名"),
        "desc": { "type": "boolean", "description": "从大到小" },
    } })
}

/// 建组件的命令：自己的参数后面接上共用的"放哪"三个（只在新建时用，更新不换地方）。
pub fn obj_placed(desc: &str, props: &[(&str, Value)], required: &[&str]) -> Value {
    let place = [
        ("region", id("新建时：白板（区域 id 或名字）")),
        ("pos", pair("新建时：中心 [x, y]，可省略")),
        ("parent", id("新建时：放进哪个框（框实例 id；要给 pos，pos 是框内坐标）；不写在根空间")),
    ];
    obj(desc, &[props, &place].concat(), required)
}

pub fn pair(desc: &str) -> Value {
    array(desc, json!({ "type": "number" }))
}

fn type_ok(ty: &str, v: &Value) -> bool {
    match ty {
        "string" => v.is_string(),
        "integer" => v.is_i64() || v.is_u64(),
        "number" => v.is_number(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        _ => true,
    }
}

fn check(schema: &Value, v: &Value, at: &str) -> Result<(), String> {
    if let Some(ty) = schema["type"].as_str() {
        if !type_ok(ty, v) {
            return Err(format!("参数 {at} 应是 {ty}，收到：{v}"));
        }
    }
    if let Some(options) = schema["enum"].as_array() {
        if !options.contains(v) {
            let list: Vec<String> = options.iter().map(|o| o.to_string()).collect();
            return Err(format!("参数 {at} 只能是 {}，收到：{v}", list.join(" / ")));
        }
    }
    match v {
        Value::Object(m) => {
            for name in schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                if m.get(name).is_none_or(Value::is_null) {
                    return Err(format!("缺少必填参数：{}", join(at, name)));
                }
            }
            // null = 没填，和 serde 的 Option 一样；必填的上面已经查过。
            for (k, x) in m.iter().filter(|(_, x)| !x.is_null()) {
                if let Some(p) = schema["properties"].get(k) {
                    check(p, x, &join(at, k))?;
                }
            }
        }
        Value::Array(a) if schema.get("items").is_some() => {
            for (i, x) in a.iter().enumerate() {
                check(&schema["items"], x, &format!("{at}[{i}]"))?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn join(at: &str, k: &str) -> String {
    if at.is_empty() { k.to_string() } else { format!("{at}.{k}") }
}

/// 按命令的 schema 检查参数：必填、类型、枚举。`null` 当作空对象。
pub fn validate(schema: &Value, args: &Value) -> Result<(), String> {
    let empty = json!({});
    check(schema, if args.is_null() { &empty } else { args }, "")
}
