//! 圈中的笔迹存为 PNG（design/ink.md「存为图片」）：系统存文件框和画图都在一条后台线程上（`image_pick::Pick`，选框一直等用户，画图要起设备），
//! 界面线程每帧 `take` 收结果、不等它，所以出帧不卡。画法在 kb-scene `ink/export.rs`，离屏渲染和读回在 kb-render `capture.rs`（发布版也能用）。
//! 点的那一刻就把绘制清单定死：框开着时用户再动笔迹、挪白板，存出来的仍是点钮时那一眼。

use std::path::PathBuf;

use kb_render::capture;
use kb_scene::DrawList;

use crate::image_pick::Pick;

/// 线程的结果：None = 用户关了存文件框；Some(Err) = 画或写失败的原因。
type Saved = Option<Result<(), String>>;

#[derive(Default)]
pub struct StrokeSave(Pick<Saved>);

impl StrokeSave {
    /// 开存文件框（默认名带日期时间；Windows 文件名里不能有冒号，时间用点），选完在同一条线程上画并写盘。已经开着一个就不再开。
    pub fn start(&mut self, list: DrawList, size: [u32; 2]) {
        let name = chrono::Local::now().format(&format!("{} 涂鸦 %Y-%m-%d %H.%M.%S.png", crate::brand::NAME)).to_string();
        self.start_in(list, size, None, name);
    }

    /// 导出白板选中区域 / 卡片：传入知识库根目录以解码内嵌图片。
    pub fn start_board(&mut self, list: DrawList, size: [u32; 2], root: Option<PathBuf>) {
        let name = chrono::Local::now().format(&format!("{} 白板 %Y-%m-%d %H.%M.%S.png", crate::brand::NAME)).to_string();
        self.start_in(list, size, root, name);
    }

    fn start_in(&mut self, list: DrawList, size: [u32; 2], root: Option<PathBuf>, name: String) {
        self.0.start(move |dialog| {
            let path = dialog.add_filter("PNG 图片", &["png"]).set_file_name(&name).save_file()?;
            Some(capture::png_in(&list, size, root, &path))
        });
    }

    /// 做完了给状态条的话：已存为图片 / 失败的原因；框被关掉没有话。
    pub fn take(&mut self) -> Option<String> {
        match self.0.take()? {
            None => None,
            Some(Ok(())) => Some("已存为图片".into()),
            Some(Err(why)) => Some(format!("存为图片失败：{why}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use kb_domain::{Id, Stroke};
    use kb_scene::{Viewport, ink::export};

    use super::*;

    /// 一笔斜线画成真 PNG 的像素：大小对、四角透明、线上不透明；走的是发布版同一条 `capture` 路径（要显卡，同 kb-render 的离屏测试）。
    #[test]
    fn selected_stroke_renders_with_transparent_background() {
        let theme = kb_theme::load(&[]).unwrap();
        let s = Stroke::new(Id(1), Id(1), "pen", vec![[10.0, 10.0, 1.0], [110.0, 60.0, 1.0]]);
        let placed = [export::Placed { stroke: &s, pts: s.points.clone(), k: 1.0 }];
        let view = Viewport { pan: [0.0; 2], zoom: 1.0, dpr: 1.0, size: [800.0, 600.0] };
        let (list, size) = export::list(&placed, &theme, &view).unwrap();
        let px = capture::rgba(&list, size).unwrap();
        assert_eq!(px.len(), (size[0] * size[1] * 4) as usize);
        let alpha = |x: u32, y: u32| px[((y * size[0] + x) * 4 + 3) as usize];
        assert_eq!(alpha(0, 0), 0, "角上是透明的");
        assert_eq!(alpha(size[0] - 1, size[1] - 1), 0);
        assert!(px.chunks_exact(4).any(|p| p[3] > 200), "线上有不透明的像素");
    }

    #[test]
    fn board_selection_renders_opaque_hd_png_pixels() {
        use std::{collections::HashSet, sync::Arc};
        use kb_domain::{Instance, Node, Region, Snapshot, Status};
        use kb_scene::Board;

        let theme = kb_theme::load(&[]).unwrap();
        let region = Id(1);
        let snap = Arc::new(Snapshot {
            regions: [(region, Region { id: region, name: "main".into(), bounds: [0.0; 4], style: None, page: None })].into(),
            nodes: [(Id(10), Node { id: Id(10), kind: "note".into(), status: Status::Confirmed, title: "导出卡".into(), body: "正文内容".into(), aliases: Vec::new() })].into(),
            instances: vec![Instance { id: Id(100), node: Id(10), region, parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None }],
            ..Snapshot::default()
        });
        let cfg = kb_scene::space::Config { geometry: kb_layout::space::Geometry { slot: [260.0, 240.0], pad: 40.0, scale: 1.0, pads: [24.0, 64.0], title_band: 0.1, title_max: 0.25 }, lines: 3 };
        let mut board = Board::new(cfg);
        let view = Viewport { pan: [400.0, 300.0], zoom: 1.0, dpr: 1.0, size: [800.0, 600.0] };
        let (list, size) = board.export_selection(&snap, &view, None, &theme, &HashSet::from([Id(100)]), 1.0).unwrap();
        let px = capture::rgba_in(&list, size, None).unwrap();
        assert_eq!(px.len(), (size[0] * size[1] * 4) as usize);
        assert!(px.chunks_exact(4).all(|p| p[3] > 0), "白板导出自带纸面底色，不应透空");
    }
}
