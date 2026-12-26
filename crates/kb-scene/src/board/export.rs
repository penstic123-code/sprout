//! 选中区域 / 卡片的高清导出（白板右键 / 浮条「存为图片」）：按选中目标包围盒算视口（缩放不少于 1.0，乘 `[stroke] export_scale`，长边不超 `[stroke] export_max`），
//! 在临时 `Board` 上复用当前缓存静止渲染两帧，避免改动实时命中表或动画状态。

use std::{collections::HashSet, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_theme::Theme;

use super::Board;
use crate::{draw::DrawList, ui::Ui, viewport::Viewport};

impl Board {
    /// 将当前空间内选中的实例（卡片、子白板、组件）渲染为独立的高清绘制清单和像素尺寸。
    pub fn export_selection(&mut self, snap: &Arc<Snapshot>, view: &Viewport, here: Option<Id>, theme: &Theme, targets: &HashSet<Id>, now: f64) -> Option<(DrawList, [u32; 2])> {
        if targets.is_empty() {
            return None;
        }
        let cull = match &self.cull {
            Some(c) if c.key == (theme.version, snap.rev) && c.link == self.link => c.clone(),
            _ => {
                let mut init = Board::new(self.config).with_sizer(self.sizer.clone());
                if let Some(l) = self.link {
                    init.set_link(l);
                }
                init.ask(snap, theme);
                init.cull.clone()?
            }
        };
        let sp = &cull.spaces;
        let cur = here.and_then(|id| sp.at.get(&id)).and_then(|&k| sp.items[k].frame).unwrap_or(0);
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        let mut take = |r: [f64; 4]| {
            b = [b[0].min(r[0]), b[1].min(r[1]), b[2].max(r[2]), b[3].max(r[3])];
        };
        for &id in targets {
            if let Some(&k) = sp.at.get(&id) {
                let pos = sp.pos_in(&cull.snap, k, cur);
                let z = sp.scale_of(sp.items[k].space) / sp.scale_of(cur);
                let s = sp.items[k].size;
                take([pos[0] - s[0] * z * 0.5, pos[1] - s[1] * z * 0.5, pos[0] + s[0] * z * 0.5, pos[1] + s[1] * z * 0.5]);
            } else if let Some(r) = self.hits.index.bounds(&HashSet::from([id])) {
                let (p0, p1) = (view.to_world([f64::from(r[0]), f64::from(r[1])]), view.to_world([f64::from(r[2]), f64::from(r[3])]));
                take([p0[0], p0[1], p1[0], p1[1]]);
            }
        }
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        if b[0] > b[2] || w <= 0.0 || h <= 0.0 {
            return None;
        }
        let st = &theme.stroke;
        let base_zoom = view.zoom.max(1.0);
        let extent = |scale: f64| {
            let dpr = view.dpr * scale;
            let pad = f64::from(st.export_pad) * dpr;
            let px = base_zoom * dpr;
            (w * px + 2.0 * pad, h * px + 2.0 * pad, pad, dpr)
        };
        let mut scale = f64::from(st.export_scale);
        let (ew, eh, _, _) = extent(scale);
        let over = ew.max(eh) / f64::from(st.export_max);
        if over > 1.0 {
            scale /= over;
        }
        let (ew, eh, pad, dpr) = extent(scale);
        let size = [ew.floor().max(1.0) as u32, eh.floor().max(1.0) as u32];
        let export_view = Viewport {
            pan: [pad - b[0] * base_zoom * dpr, pad - b[1] * base_zoom * dpr],
            zoom: base_zoom,
            dpr,
            size: [f64::from(size[0]), f64::from(size[1])],
        };
        let mut temp = Board::new(self.config).with_sizer(self.sizer.clone());
        if let Some(l) = self.link {
            temp.set_link(l);
        }
        let render_snap = cull.snap.clone();
        temp.install(cull);
        temp.set_missing(self.missing.clone());
        temp.set_reduced_motion(true);
        let ui = Ui::default();
        let _ = temp.frame(&render_snap, &export_view, here, theme, &ui, now);
        let frame = temp.frame(&render_snap, &export_view, here, theme, &ui, now);
        Some((frame.list, size))
    }
}

#[cfg(test)]
mod tests {
    use kb_domain::{Instance, Node, Region, Relation, RelationKind, Status};

    use super::*;
    use crate::space::Config;

    #[test]
    fn export_selection_renders_hd_drawlist_without_mutating_board() {
        let theme = kb_theme::load(&[]).unwrap();
        let region = Id(1);
        let snap = Arc::new(Snapshot {
            regions: [(region, Region { id: region, name: "main".into(), bounds: [0.0; 4], style: None, page: None })].into(),
            nodes: [
                (Id(10), Node { id: Id(10), kind: "group".into(), status: Status::Confirmed, title: "导图区".into(), body: String::new(), aliases: Vec::new() }),
                (Id(11), Node { id: Id(11), kind: "note".into(), status: Status::Confirmed, title: "节点甲".into(), body: "正文甲".into(), aliases: Vec::new() }),
                (Id(12), Node { id: Id(12), kind: "note".into(), status: Status::Confirmed, title: "节点乙".into(), body: "正文乙".into(), aliases: Vec::new() }),
            ]
            .into(),
            instances: vec![
                Instance { id: Id(100), node: Id(10), region, parent: None, pos: [0.0, 0.0], size: Some([700.0, 420.0]), style: None, pad: None, z: None },
                Instance { id: Id(101), node: Id(11), region, parent: Some(Id(100)), pos: [-160.0, 0.0], size: None, style: None, pad: None, z: None },
                Instance { id: Id(102), node: Id(12), region, parent: Some(Id(100)), pos: [160.0, 0.0], size: None, style: None, pad: None, z: None },
            ],
            relations: vec![Relation::new(Id(11), Id(12), RelationKind::Semantic("supports".into()))],
            ..Snapshot::default()
        });
        let cfg = Config { geometry: kb_layout::space::Geometry { slot: [260.0, 240.0], pad: 40.0, scale: 1.0, pads: [24.0, 64.0], title_band: 0.1, title_max: 0.25 }, lines: 3 };
        let mut board = Board::new(cfg);
        let view = Viewport { pan: [500.0, 400.0], zoom: 0.25, dpr: 1.0, size: [1000.0, 800.0] };
        // 先跑一次真实帧记下命中表，验证 export_selection 不改原白板状态。
        let _ = board.frame(&snap, &view, None, &theme, &Ui::default(), 1.0);
        let before_lod = board.lod();
        assert!(board.export_selection(&snap, &view, None, &theme, &HashSet::new(), 1.0).is_none());
        let (list, size) = board.export_selection(&snap, &view, None, &theme, &HashSet::from([Id(100)]), 2.0).expect("导出选中框应成功");
        assert!(!list.items.is_empty());
        assert!(size[0] >= 700 && size[1] >= 420, "zoom<1 时导出仍应以 >=1.0 × export_scale 出图：{size:?}");
        assert!(size[0].max(size[1]) <= theme.stroke.export_max as u32);
        assert_eq!(board.lod(), before_lod);

        // 也测试选中两张子卡（子空间坐标转当前空间）以及超大范围按 export_max 限幅。
        let (cards_list, cards_size) = board.export_selection(&snap, &view, None, &theme, &HashSet::from([Id(101), Id(102)]), 2.0).expect("导出多张卡应成功");
        assert!(!cards_list.items.is_empty());
        assert!(cards_size[0] > cards_size[1]);
        assert!(cards_size[0].max(cards_size[1]) <= theme.stroke.export_max as u32);
    }
}
