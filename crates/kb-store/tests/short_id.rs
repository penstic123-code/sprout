//! 短编号：同一个 id 永远同一个号；重开库号码不变；号码不复用；换算来回一致（design/tokens.md 第 4 节）。

mod common;

use common::*;
use kb_domain::{Id, Store};
use kb_store::Vault;

#[test]
fn numbers_are_stable_across_reopen_and_never_reused() {
    let dir = temp("short_id");
    let (a, b, c) = (Id(10), Id(20), Id(30));
    let first = {
        let v = Vault::open(&dir).unwrap();
        let n = v.short_ids(&[b, a]).unwrap();
        // 同一批里重复、再次询问：号不变；新 id 接着往后排。
        assert_eq!(v.short_ids(&[a, b, a]).unwrap(), [n[1], n[0], n[1]]);
        assert_ne!(n[0], n[1]);
        assert_eq!(v.long_id(n[0]).unwrap(), Some(b));
        assert_eq!(v.long_id(n[1]).unwrap(), Some(a));
        assert_eq!(v.long_id(9999).unwrap(), None);
        n
    };
    let v = Vault::open(&dir).unwrap();
    assert_eq!(v.short_ids(&[b, a]).unwrap(), first, "重开库号码不变");
    let n = v.short_ids(&[c]).unwrap()[0];
    assert!(n > first[0].max(first[1]), "新号只增不复用");
    drop(v);
}
