//! 画布对象的离屏截图（`kb-app <库> --shots board <目录>` 的 co2 场景，design/canvas-objects.md「三种新对象的样子」）：
//! 根空间里两段自由文字、一宽一窄两张照片，右边一个框里也放一张照片、一段文字；尺寸和界面放进来时同一份算法
//! （宽取皮肤默认、高用 fit.rs 量，照片按画面比例）。下面一排一张录音卡（波形是造的，放到四成，朱红小点在线上）、
//! 一张录音卡（还没探测好，平线）、一张视频卡（空图位）。卡片级、标签级、远看三档缩放，两种窗口。
//! 不碰知识库：快照在内存里造，图放进一个临时"知识库"的 files/。

use std::{collections::HashMap, sync::Arc};

use kb_domain::{Id, Instance, Node, Snapshot, Status, media::{self, FILES_DIR}};
use kb_scene::{Ui, fit, skins::{Shape, Shapes, Sounds}};
use kb_theme::Theme;

use crate::{
    shots::{SIZES, Shooter, plain, Env},
    };

/// 卡片级（字看得清）、标签级、远看。
const ZOOMS: [(&str, f64); 4] = [("card", 1.25), ("label", 0.6), ("far", 0.2), ("tiny", 0.1)];
const TEXTS: [&str; 2] = ["周末去看海\n记得带那本旧书", "光线从窗子斜进来的时候，桌上的杯子影子很长。"];

struct Build {
    snap: Snapshot,
    next: u128,
}

impl Build {
    fn add(&mut self, kind: &str, title: &str, body: &str, parent: Option<Id>, pos: [f64; 2], size: Option<[f64; 2]>) -> Id {
        let id = Id(self.next);
        self.next += 1;
        self.snap.nodes.insert(id, Node { id, kind: kind.to_string(), status: Status::Confirmed, title: title.to_string(), body: body.to_string(), aliases: vec![] });
        self.snap.instances.push(Instance { id, node: id, region: Id(0), parent, pos, size, style: None, pad: None });
        id
    }

    /// 一段自由文字：宽是皮肤默认（或给的 w），高按文字量。
    fn text(&mut self, theme: &Theme, body: &str, w: Option<f64>, parent: Option<Id>, pos: [f64; 2]) {
        let w = w.unwrap_or_else(|| fit::width(theme, "text"));
        let title = body.lines().next().unwrap_or_default();
        let h = fit::height(theme, "text", title, body, w, None);
        self.add("text", title, body, parent, pos, Some([w, h]));
    }

    /// 一张照片：宽 w（不写取皮肤默认），高按画面比例 aspect 和标题量。
    fn photo(&mut self, theme: &Theme, file: &str, aspect: f64, w: Option<f64>, parent: Option<Id>, pos: [f64; 2]) {
        let w = w.unwrap_or_else(|| fit::width(theme, "photo"));
        let (title, body) = ("cup", media::line(file, ""));
        self.add("photo", title, &body, parent, pos, Some([w, fit::height(theme, "photo", title, &body, w, Some(aspect))]));
    }
}

pub fn run(c: &Env) {
    let (files, dir) = (c.files, c.dir);
    let theme: Theme = files.load().expect("主题有错");
    // 图放进临时知识库的 files/，笔记里写 ../files/cup.png（和 attach 写的一样）。
    let root = std::env::temp_dir().join("kb-co2-shots");
    crate::demo::images(&root);
    std::fs::create_dir_all(root.join(FILES_DIR)).expect("建 files 文件夹");
    let cup = root.join(FILES_DIR).join("cup.png");
    std::fs::copy(root.join(kb_domain::note::NOTES_DIR).join("cup.png"), &cup).expect("复制演示图片");
    let (iw, ih) = image::image_dimensions(&cup).expect("读演示图片的尺寸");
    let aspect = iw as f64 / ih as f64;

    let mut b = Build { snap: Snapshot { rev: 1, nodes: HashMap::new(), ..Snapshot::default() }, next: 400_000 };
    b.text(&theme, TEXTS[0], None, None, [-300.0, -120.0]);
    b.text(&theme, TEXTS[1], Some(200.0), None, [-300.0, 120.0]);
    b.photo(&theme, "cup.png", aspect, None, None, [-60.0, 0.0]);
    b.photo(&theme, "cup.png", aspect, Some(140.0), None, [180.0, 40.0]);
    let frame = b.add("group", "厨房", "", None, [620.0, 0.0], None);
    b.photo(&theme, "cup.png", aspect, None, Some(frame), [0.0, 0.0]);
    b.text(&theme, TEXTS[0], None, Some(frame), [300.0, 0.0]);
    // 录音、视频：皮肤默认大小（drop_in.rs `size` 对音视频也是这样）。
    let deflt = |kind: &str| theme.look(kb_theme::Lod::Card, kind, &[], None, None, &[]).style.size.map(f64::from);
    b.add("audio", "早上的鸟叫", &media::line("鸟叫.m4a", "早上的鸟叫"), None, [-180.0, 300.0], Some(deflt("audio")));
    b.add("audio", "会议录音", &media::line("会议.mp3", ""), None, [100.0, 300.0], Some(deflt("audio")));
    b.add("video", "海边", &media::line("海边.mp4", ""), None, [380.0, 300.0], Some(deflt("video")));
    let snap = Arc::new(b.snap);
    let peaks = (0..theme.wave.points as usize).map(|i| ((i as f32 * 0.37).sin() * 0.5 + 0.5) * (0.35 + 0.65 * ((i as f32 * 0.07).sin().abs()))).collect();
    let shapes: Shapes = [(Arc::from("files/鸟叫.m4a"), Shape { peaks, secs: 192.0 })].into();
    let ui = || Ui { sound: Sounds { shapes: Some(&shapes), playing: Some(("files/鸟叫.m4a", 0.4)) }, ..plain(None) };

    let mut s = Shooter::new(&snap, dir);
    s.images(root);
    for size in SIZES {
        for (name, zoom) in ZOOMS {
            let mut v = s.view(size, zoom);
            v.center_on([200.0, 130.0]);
            s.shoot_with(&format!("{}x{}-{name}", size.0, size.1), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0), (v, ui(), 2.0)]);
        }
    }
}
