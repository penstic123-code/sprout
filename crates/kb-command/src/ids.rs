//! 新对象的 id：ULID，按时间有序。

use std::sync::{OnceLock, atomic::{AtomicU64, Ordering}};

use kb_domain::Id;

/// 截图模式的计数器：设了以后 id 不再读时钟和随机数，按计数出。
static SHOTS: OnceLock<AtomicU64> = OnceLock::new();

/// 离屏截图开头调一次：同一份假数据每次跑出同样的 id（卡的歪斜、皮肤按 id 哈希，随机 id 会让每次的图都不同）。
pub fn fix_for_shots() {
    SHOTS.get_or_init(|| AtomicU64::new(0));
}

fn mint() -> ulid::Ulid {
    match SHOTS.get() {
        Some(n) => ulid::Ulid::from_parts(1_795_000_000_000, n.fetch_add(1, Ordering::Relaxed) as u128 + 1),
        None => ulid::Ulid::generate(),
    }
}

pub fn new_id() -> Id {
    Id(mint().0)
}

pub fn new_op_id() -> String {
    mint().to_string()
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
