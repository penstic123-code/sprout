//! 录音的波形和时长（design/canvas-objects.md「性能」）：后台线程探测（background.rs `Latest`），界面每帧只查表。
//! 快照换了才交一份活：在后台扫一遍录音笔记（kind audio，正文第一行图片指向的文件），没探过的先找缓存
//! `.kb/cache/media/<路径哈希>.wave`，没有再用 rodio 的解码器（symphonia）解一遍，整段压成 [wave] points 个峰值，写回缓存。
//! files/ 里的文件只增不改（同名不同内容会另起名字，kb-store files.rs），所以按路径缓存就够，不用读整份内容算哈希。
//! 和数量成正比的扫描在后台；界面线程上只有一次 ArcSwap 取。

use std::{
    fs::{self, File},
    path::Path,
    sync::Arc,
};

use kb_domain::{Snapshot, fnv64, media::{self, Media}};
use kb_scene::skins::{Shape, Shapes};
use rodio::Source;

use crate::background::Latest;

/// 缓存放在知识库的 .kb/cache/media/ 下（派生数据，删了会重建）。
const CACHE: &str = ".kb/cache/media";
/// 解码时先按这么多分之一秒取一个峰值，最后再压成 points 个（不必先知道整段多长）。
const BLOCKS_PER_SEC: usize = 50;

#[derive(Default)]
pub struct Probe {
    work: Latest<Shapes>,
    shapes: Arc<Shapes>,
    /// 最近交过活的快照版本。
    rev: Option<u64>,
    busy: bool,
}

impl Probe {
    /// 每帧调：快照换了就交一份活，算好了就换上。root：知识库根目录。
    pub fn tick(&mut self, snap: &Arc<Snapshot>, root: &Path, points: usize) {
        if let Some(done) = self.work.take() {
            self.shapes = done;
            self.busy = false;
        }
        if self.rev == Some(snap.rev) {
            return;
        }
        self.rev = Some(snap.rev);
        self.busy = true;
        let (snap, root, known) = (snap.clone(), root.to_path_buf(), self.shapes.clone());
        self.work.submit(move || probe_all(&snap, &root, &known, points));
    }

    pub fn shapes(&self) -> &Shapes {
        &self.shapes
    }

    /// 交了活还没取回：界面继续请求重画，结果到了那帧换上。
    pub fn busy(&self) -> bool {
        self.busy
    }
}

/// 后台：已知的表 + 快照里新出现的录音。
fn probe_all(snap: &Snapshot, root: &Path, known: &Shapes, points: usize) -> Shapes {
    let mut out = known.clone();
    for node in snap.nodes.values().filter(|n| n.kind == Media::Audio.kind()) {
        let Some((src, Media::Audio)) = media::first(&node.body) else { continue };
        if out.contains_key(src.as_str()) {
            continue;
        }
        let cache = root.join(CACHE).join(format!("{:016x}.wave", fnv64(&src)));
        let shape = read(&cache).or_else(|| {
            let s = decode(&root.join(&src), points).inspect_err(|e| eprintln!("探测不了 {src}：{e}")).ok()?;
            write(&cache, &s);
            Some(s)
        });
        if let Some(s) = shape {
            out.insert(src.into(), s);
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
