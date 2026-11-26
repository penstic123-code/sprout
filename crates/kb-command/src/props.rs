//! 卡片属性的读出（design/properties.md）：值的认法在 kb-domain prop.rs；这里只把一张卡的属性认好类型给命令的输出。

/// 一张卡的全部属性，按文件里的先后，值已认好类型（read、query 的输出）。
pub fn of(snap: &kb_domain::Snapshot, id: kb_domain::Id) -> serde_json::Map<String, serde_json::Value> {
    snap.props.get(&id).into_iter().flatten().map(|(k, raw)| (k.clone(), kb_domain::prop::value(raw).json())).collect()
}
