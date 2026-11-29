//! 录音的波形和时长（design/canvas-objects.md「性能」）：后台线程探测（background.rs `Keyed`，按快照版本和点数），界面每帧只查表，探完叫窗口重画一帧。
//! 快照换了才交一份活：在后台扫一遍录音笔记（kind audio，正文第一行图片指向的文件），没探过的先找缓存
//! `.kb/cache/media/<路径哈希>-<points>.wave`，没有再用 rodio 的解码器（symphonia）解一遍，整段压成 [wave] points 个峰值，写回缓存。
//! files/ 里的文件只增不改（同名不同内容会另起名字，kb-store files.rs），所以按路径加点数缓存就够，不用读整份内容算哈希；点数改了（[wave] points）就是另一份缓存、表也重探。
//! 和数量成正比的扫描在后台；界面线程上只有一次 ArcSwap 取。

use std::{
    fs::{self, File},
    path::Path,
    sync::Arc,
};
use winit::window::Window;

use kb_domain::{Snapshot, fnv64, media::{self, Media}};
use kb_scene::skins::{Shape, Shapes};
use rodio::Source;

use crate::background::Keyed;

/// 缓存放在知识库的 .kb/cache/media/ 下（派生数据，删了会重建）。
const CACHE: &str = ".kb/cache/media";
/// 解码时先按这么多分之一秒取一个峰值，最后再压成 points 个（不必先知道整段多长）。
const BLOCKS_PER_SEC: usize = 50;

/// 探测是给哪一版快照、哪个点数算的。
type Key = (u64, usize);

#[derive(Default)]
pub struct Probe {
    work: Keyed<Key, Arc<Shapes>>,
    shapes: Arc<Shapes>,
    /// 最近交过活的 key。
    asked: Option<Key>,
}

impl Probe {
    /// 每帧调：快照或点数换了就交一份活，算好了就换上，并叫窗口重画。root：知识库根目录。
    pub fn tick(&mut self, snap: &Arc<Snapshot>, root: &Path, points: usize, window: &Arc<Window>) {
        let key = (snap.rev, points);
        if let Some(done) = self.work.take(&key) {
            self.shapes = done;
        }
        if self.asked == Some(key) {
            return;
        }
        // 点数变了：旧表按旧点数算的，全部重探。
        if self.asked.is_some_and(|(_, p)| p != points) {
            self.shapes = Arc::default();
        }
        self.asked = Some(key);
        let (snap, root, known, window) = (snap.clone(), root.to_path_buf(), self.shapes.clone(), window.clone());
        self.work.submit_waking(key, move || Arc::new(probe_all(&snap, &root, &known, points)), move || window.request_redraw());
    }

    pub fn shapes(&self) -> &Shapes {
        &self.shapes
    }
}

/// 后台：已知的表 + 快照里所有节点引用的音频文件（含独立录音卡与普通卡片内嵌音频）。
fn probe_all(snap: &Snapshot, root: &Path, known: &Shapes, points: usize) -> Shapes {
    let mut out = known.clone();
    for node in snap.nodes.values() {
        if node.kind != Media::Audio.kind() && !node.body.contains(media::FILES_DIR) {
            continue;
        }
        for b in kb_domain::markdown::parse(&node.body) {
            let kb_domain::markdown::Kind::Image { dest } = b.kind else { continue };
            let Some(src) = media::path(&dest).filter(|p| Media::of(p) == Some(Media::Audio)) else { continue };
            if out.contains_key(src.as_str()) {
                continue;
            }
            let cache = root.join(CACHE).join(format!("{:016x}-{points}.wave", fnv64(&src)));
            let shape = read(&cache).or_else(|| {
                let s = decode(&root.join(&src), points).inspect_err(|e| eprintln!("探测不了 {src}：{e}")).ok()?;
                write(&cache, &s);
                Some(s)
            });
            if let Some(s) = shape {
                out.insert(src.into(), s);
            }
        }
    }
    out
}

/// 解一遍：每 1/BLOCKS_PER_SEC 秒取绝对值最大的样本，整段压成 points 个（每个取它那一段里的最大），再按全段最大归一。
fn decode(file: &Path, points: usize) -> Result<Shape, String> {
    let dec = rodio::Decoder::try_from(File::open(file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let per_sec = dec.sample_rate().get() as usize * dec.channels().get() as usize;
    let block = (per_sec / BLOCKS_PER_SEC).max(1);
    let (mut blocks, mut cur, mut n, mut total) = (Vec::new(), 0f32, 0usize, 0usize);
    for v in dec {
        cur = cur.max(v.abs());
        n += 1;
        total += 1;
        if n == block {
            blocks.push(cur);
            (cur, n) = (0.0, 0);
        }
    }
    if n > 0 {
        blocks.push(cur);
    }
    if total == 0 {
        return Err("没有采样".into());
    }
    let len = blocks.len();
    let mut peaks: Vec<f32> = if len == 0 {
        Vec::new()
    } else {
        (0..points).map(|i| {
            let a = i * len / points;
            blocks[a..((i + 1) * len / points).max(a + 1)].iter().copied().fold(0.0, f32::max)
        }).collect()
    };
    let top = peaks.iter().copied().fold(0.0, f32::max);
    if top > 0.0 {
        peaks.iter_mut().for_each(|p| *p /= top);
    }
    Ok(Shape { peaks, secs: total as f32 / per_sec as f32 })
}

/// 缓存文件：第一行时长（秒），第二行空格分开的峰值。读不出来（没有、坏了）就是 None，重新探测。
fn read(path: &Path) -> Option<Shape> {
    let text = fs::read_to_string(path).ok()?;
    let (secs, peaks) = text.split_once('\n')?;
    Some(Shape { secs: secs.trim().parse().ok()?, peaks: peaks.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()? })
}

fn write(path: &Path, s: &Shape) {
    let peaks: Vec<String> = s.peaks.iter().map(|p| format!("{p:.3}")).collect();
    let res = path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| fs::write(path, format!("{}\n{}", s.secs, peaks.join(" "))));
    if let Err(e) = res {
        eprintln!("写不了波形缓存 {}：{e}", path.display());
    }
}
