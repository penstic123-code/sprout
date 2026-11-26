//! 收起的框三档的离屏截图（`kb-app --fake --shots space <目录>` 里的 peek，design/space.md 规则 7）：
//! 假库里找一个最浅的"叶子框"（里面只有卡），把它的头几张卡换成照片（演示图 cup.png），
//! 对着它从远到近扫一遍缩放：框的短边从目录卡（小于 [frame] peek）经过真微缩到摊开（[frame] open 以上），
//! 另各拍一张两档之间正在交叉淡入淡出的。两种窗口。不碰知识库：图放进一个临时"知识库"的 files/。

use std::sync::Arc;

use kb_domain::{Id, Snapshot, media::{self, FILES_DIR}};
use kb_scene::{Viewport, cull::Job};
use kb_theme::Theme;

use crate::shots::{SIZES, Shooter, plain, Env};

/// 框的短边在屏幕上多少逻辑像素：两张目录卡、两张微缩、两张摊开（[frame] peek = 80、open = 160 两边各取）。
/// 再大外面的框就盖满视口、舞台自己进框换了坐标系，这里按根空间取景就对不上了，所以停在 240。
const SIDES: [f64; 6] = [40.0, 64.0, 96.0, 140.0, 200.0, 240.0];
/// 换成照片的卡数。
const PHOTOS: usize = 3;

pub fn run(c: &Env) {
    let (files, dir) = (c.files, c.dir);
    let theme: Theme = files.load().expect("主题有错");
    let root = std::env::temp_dir().join("kb-peek-shots");
    crate::demo::images(&root);
    std::fs::create_dir_all(root.join(FILES_DIR)).expect("建 files 文件夹");
    std::fs::copy(root.join(kb_domain::note::NOTES_DIR).join("cup.png"), root.join(FILES_DIR).join("cup.png")).expect("复制演示图片");

    let (snap, frame) = with_photos(&c.snap);
    let space = crate::vault::default_space();
    let cull = Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: space }.run();
    let sp = &cull.spaces;
    let k = sp.at[&frame];
    let at = sp.pos_in(&snap, k, 0);
    // 框在根空间里的短边：自己的尺寸 × 所在那一层相对根的比例。
    let short = sp.items[k].size[0].min(sp.items[k].size[1]) * sp.scale_of(sp.items[k].space) / sp.scale_of(0);

    let mut s = Shooter::new(&snap, dir);
    s.images(root);
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        let (w, h, dpr) = size;
        let view = |side: f64| {
            let mut v = Viewport { pan: [0.0, 0.0], zoom: side / short, dpr, size: [w as f64, h as f64] };
            v.center_on(at);
            v
        };
        for side in SIDES {
            let v = view(side);
            s.shoot_with(&format!("{tag}-s{side}"), &snap, &theme, &[(v, plain(None), 0.0), (v, plain(None), 1.0), (v, plain(None), 2.0)]);
        }
        // 两档之间：先停在小的一档，换到大的一档后 [motion] unfold 走到一小半时拍。
        for (name, a, b) in [("fade-card-peek", SIDES[1], SIDES[3]), ("fade-peek-open", SIDES[3], SIDES[4])] {
            let (va, vb) = (view(a), view(b));
            s.shoot_with(&format!("{tag}-{name}"), &snap, &theme, &[(va, plain(None), 0.0), (va, plain(None), 1.0), (vb, plain(None), 2.0), (vb, plain(None), 2.12)]);
        }
    }
}

/// 假库里最浅的叶子框（有子项、子项都没有子项），头几张卡换成照片；返回新快照和这个框。
fn with_photos(snap: &Arc<Snapshot>) -> (Arc<Snapshot>, Id) {
    let kids = |id: Id| snap.instances.iter().filter(move |i| i.parent == Some(id));
    let depth = |mut id: Id| {
        let mut d = 0;
        while let Some(p) = snap.instance(id).and_then(|i| i.parent) {
            (id, d) = (p, d + 1);
        }
        d
    };
    let frame = snap
        .instances
        .iter()
        .filter(|i| kids(i.id).next().is_some() && kids(i.id).all(|k| kids(k.id).next().is_none()))
        .min_by_key(|i| depth(i.id))
        .expect("假库里有叶子框")
        .id;
    let mut with = (**snap).clone();
    with.rev += 1;
    for id in kids(frame).take(PHOTOS).map(|i| i.node).collect::<Vec<_>>() {
        let n = with.nodes.get_mut(&id).expect("实例的节点在");
        n.kind = "photo".into();
        n.body = media::line("cup.png", "");
    }
    (Arc::new(with), frame)
}
