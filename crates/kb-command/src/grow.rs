//! 跟内容的卡往右、往下长，左边和顶边不动（design/canvas-objects.md「卡多高」「卡多宽」）。实例的 pos 存的是中心，所以一次写入让哪张卡量出来的大小变了
//! （改字、改宽、换样式、插图……谁改的都一样），同一批里把它的中心挪半个差：一次撤销，用户、AI、别的入口都只走这一处（Engine::plan）。
//! 命令已经指定新位置、手动尺寸或父级时保留它给的中心（包括 Alt 拖角时不动的中心）；新建、删掉的也不碰。

use std::collections::HashMap;

use kb_domain::{Change, Id, Instance, Snapshot};

use crate::measure::Sizes;

pub fn follow(snap: &Snapshot, changes: &mut Vec<Change>, sizes: &Sizes) {
    let at: HashMap<Id, usize> = changes
        .iter()
        .enumerate()
        .filter_map(|(k, c)| match c {
            Change::Instance { after: Some(a), .. } => Some((a.id, k)),
            _ => None,
        })
        .collect();
    let mut grown: Vec<(Id, [f64; 2])> = sizes.after.iter().filter_map(|(id, a)| { let b = sizes.before.get(id)?; Some((*id, [0, 1].map(|k| (a[k] - b[k]) / 2.0))) }).filter(|(_, d)| *d != [0.0, 0.0]).collect();
    // 表是 HashMap，按 id 排一下：同样的写入出同样顺序的改动。
    grown.sort_by_key(|(id, _)| *id);
    for (id, [dx, dy]) in grown {
        match at.get(&id) {
            Some(&k) => {
                if let Change::Instance { before: Some(b), after: Some(a) } = &mut changes[k]
                    && b.pos == a.pos
                    && b.parent == a.parent
                    && (a.size == b.size || a.manual_h().is_none())
                {
                    (a.pos[0], a.pos[1]) = (a.pos[0] + dx, a.pos[1] + dy);
                }
            }
            None => {
                if let Some(i) = snap.instance(id) {
                    changes.push(Change::Instance { before: Some(i.clone()), after: Some(Instance { pos: [i.pos[0] + dx, i.pos[1] + dy], ..i.clone() }) });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inst(id: u128, pos: [f64; 2]) -> Instance {
        Instance { id: Id(id), node: Id(id + 100), region: Id(9), parent: None, pos, size: None, style: None, pad: None, z: None }
    }

    #[test]
    fn explicit_centered_resize_keeps_center() {
        let before = inst(1, [100.0, 200.0]);
        let after = Instance { size: Some([200.0, 120.0]), ..before.clone() };
        let mut changes = vec![Change::Instance { before: Some(before), after: Some(after.clone()) }];
        let sizes = Sizes {
            before: [(after.id, [540.0, 400.0])].into(),
            after: [(after.id, after.size.unwrap())].into(),
        };
        follow(&Snapshot::default(), &mut changes, &sizes);
        assert!(matches!(&changes[0], Change::Instance { after: Some(a), .. } if a.pos == after.pos));
    }

    /// 改了字长高 40：中心往下 20，顶边（中心 - 高/2）不动；同一次自己挪了位置的卡不再加。
    #[test]
    fn top_stays_fixed_after_content_change() {
        let mut snap = Snapshot::default();
        snap.instances = vec![inst(1, [0.0, 100.0]), inst(2, [500.0, 0.0])];
        let moved = Instance { pos: [600.0, 50.0], ..inst(2, [500.0, 0.0]) };
        let mut changes = vec![Change::Instance { before: Some(inst(2, [500.0, 0.0])), after: Some(moved.clone()) }];
        let sizes = Sizes {
            before: [(Id(1), [240.0, 100.0]), (Id(2), [240.0, 100.0])].into(),
            after: [(Id(1), [240.0, 140.0]), (Id(2), [240.0, 300.0])].into(),
        };
        follow(&snap, &mut changes, &sizes);
        let after = |id: u128| changes.iter().find_map(|c| match c {
            Change::Instance { after: Some(a), .. } if a.id == Id(id) => Some(a.pos),
            _ => None,
        });
        let p = after(1).expect("长高的卡跟着挪");
        assert_eq!(p[1] - 140.0 / 2.0, 100.0 - 100.0 / 2.0, "顶边不动");
        assert_eq!(after(2), Some(moved.pos), "命令自己定了位置的不再挪");
    }
}
