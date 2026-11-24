//! 历史回放：按（区域，版本）算出那块白板当时的样子，结果放在内存 LRU 里。
//! 同一个（区域，版本）的内容永远不变，所以缓存不需要失效，只需要限大小。

use std::sync::{Arc, Mutex};

use kb_domain::{region_view, rewind, Id, OpStatus, Store};
use serde_json::Value;

/// 每个 Engine 一份（缓存属于那个知识库，不是全进程共享）；大小来自设置 `[replay] cache_size`。
pub struct Replay {
    capacity: usize,
    /// 最近用过的在最后。条目很少（几十个），线性查找比引一个 LRU 依赖划算。
    cache: Mutex<Vec<((Id, u64), Arc<Value>)>>,
}

impl Replay {
    pub fn new(capacity: usize) -> Replay {
        Replay { capacity, cache: Mutex::new(Vec::new()) }
    }

    /// 区域 `region` 在版本 `rev` 时的内容（区域、实例、节点标题和正文、关系）。
    pub fn canvas_at(&self, store: &dyn Store, region: Id, rev: u64) -> Result<Arc<Value>, String> {
        let key = (region, rev);
        {
            let mut c = self.cache.lock().expect("缓存锁");
            if let Some(at) = c.iter().position(|(k, _)| *k == key) {
                let hit = c.remove(at);
                let v = hit.1.clone();
                c.push(hit);
                return Ok(v);
            }
        }
        let snap = store.snapshot();
        if rev > snap.rev {
            return Err(format!("版本 {rev} 还没有出现，当前版本 {}", snap.rev));
        }
        let ops: Vec<_> = store.ops_after(rev).map_err(|e| e.to_string())?.into_iter().filter(|o| o.rev <= snap.rev && o.status != OpStatus::Pending).collect();
        let old = rewind(&snap, &ops, rev);
        let view = region_view(&old, region).ok_or_else(|| format!("版本 {rev} 时没有这块白板：{region}"))?;
        let mut out = serde_json::to_value(&view).map_err(|e| e.to_string())?;
        out["canvas_id"] = region.to_string().into();
        out["rev"] = rev.into();
        let out = Arc::new(out);
        let mut c = self.cache.lock().expect("缓存锁");
        c.retain(|(k, _)| *k != key);
        c.push((key, out.clone()));
        if c.len() > self.capacity {
            c.remove(0);
        }
        Ok(out)
    }
}
