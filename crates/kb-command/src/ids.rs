//! 新对象的 id：ULID，按时间有序。

use kb_domain::Id;

pub fn new_id() -> Id {
    Id(ulid::Ulid::generate().0)
}

pub fn new_op_id() -> String {
    ulid::Ulid::generate().to_string()
}

/// 调用方指定的新对象 id（导入保留源文件的 ULID、按文件时间生成的 ULID）：要是合法 ULID、库里还没有；不写就新生成。
pub fn new_or_given(snap: &kb_domain::Snapshot, given: Option<&str>) -> Result<Id, String> {
    let Some(s) = given else { return Ok(new_id()) };
    let id: Id = s.parse().map_err(|_| format!("id 不是 ULID：{s}"))?;
    if snap.nodes.contains_key(&id) {
        return Err(format!("id 已经有了：{s}"));
    }
    Ok(id)
}
