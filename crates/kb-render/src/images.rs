//! 位图（`Prim::Image`）：后台线程解码、按显示尺寸缩小、有上限的缓存。
//! 界面线程每帧只查表：解好的图换成 ImageBrush 存着，同一个 Blob 一直用下去——vello 的图集按 Blob 的 id 认，
//! 所以一张图只上传一次（tiles.rs 的纸纹也靠这一点）。要的尺寸还没解好时，先画手上最接近的一张；一张都没有就不画，
//! 底下是场景自己铺的占位。尺寸按 2 的幂分档：缩放时只有跨档才再解一次，不是每帧。

use std::{
    collections::HashMap,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use image::{DynamicImage, ImageDecoder, ImageReader};
use vello::{
    Scene,
    kurbo::{Affine, Rect},
    peniko::{Blob, Color, Fill, Gradient, ImageAlphaType, ImageBrush, ImageData, ImageFormat},
};

/// 缓存的上限（解好的 RGBA 字节），超了就丢最久没画过的；丢掉的再出现时后台重新解，界面不等。
/// 这是我们自己拿着的那份。vello 另有两处：驻留表（按 Blob 共用同一份像素，不另拷，但被我们丢掉的图要等 vello
/// 自己因图集放不下而清理时才真正释放）和 GPU 上的图集纹理（按需翻倍，最大 8192²，约 256 MB 显存）。
const BUDGET: usize = 256 << 20;
/// 尺寸分档的两头（像素）：再小看不出差别；再大屏幕上用不着、白占显存。MAX_SIDE 同时卡长边，
/// 所以任何一张图都远小于 vello 图集的上限 8192，超宽图也放得进。
const MIN_SIDE: u32 = 64;
const MAX_SIDE: u32 = 2048;

pub struct Images {
    root: PathBuf,
    jobs: Sender<Job>,
    done: Receiver<Done>,
    /// 每个 src 已有的各档。
    sets: HashMap<Arc<str>, Vec<Version>>,
    frame: u64,
    bytes: usize,
}

struct Version {
    side: u32,
    state: State,
    /// 最后一次画它的帧。
    used: u64,
}

enum State {
    Loading,
    Ready(ImageBrush),
    /// 文件不在或解不开：画占位，换快照时（`retry`）再试。
    Missing,
}

struct Job {
    src: Arc<str>,
    side: u32,
    path: PathBuf,
}

struct Done {
    src: Arc<str>,
    side: u32,
    image: Option<ImageData>,
}

impl Images {
    /// root：src 相对的知识库文件夹。wake：后台解好一张时调用（在后台线程上），让窗口重画一帧把它换上。
    pub fn new(root: PathBuf, wake: impl Fn() + Send + 'static) -> Self {
        let (jobs, rx) = mpsc::channel::<Job>();
        let (tx, done) = mpsc::channel();
        // 一条线程按先后解：图不多，解码本身才是大头，多线程只会抢 CPU。渲染器丢掉时 jobs 跟着断，线程自己退出。
        // 解码器碰上坏文件可能 panic：接住当成解不开，线程照常活着。
        thread::Builder::new()
            .name("kb-images".into())
            .spawn(move || {
                for j in rx {
                    let image = catch_unwind(AssertUnwindSafe(|| decode(&j.path, j.side))).ok().flatten();
                    if tx.send(Done { src: j.src, side: j.side, image }).is_err() {
                        break;
                    }
                    wake();
                }
            })
            .expect("起解码线程");
        Self { root, jobs, done, sets: HashMap::new(), frame: 0, bytes: 0 }
    }

    /// 每帧开头：收下后台解好的图，给场景垫上保住图集的那一笔（keep_atlas）。
    pub fn begin(&mut self, scene: &mut Scene) {
        self.frame += 1;
        while let Ok(d) = self.done.try_recv() {
            self.put(d);
        }
        keep_atlas(scene);
    }

    /// 每帧画完：超了上限就丢最久没画的；这一帧画过的都留着（所以要在画完之后做）。
    pub fn end(&mut self) {
        while self.bytes > BUDGET {
            let oldest = self
                .sets
                .iter()
                .flat_map(|(k, s)| s.iter().enumerate().map(move |(i, v)| (k, i, v)))
                .filter(|(_, _, v)| matches!(v.state, State::Ready(_)) && v.used < self.frame)
                .min_by_key(|(_, _, v)| v.used)
                .map(|(k, i, _)| (k.clone(), i));
            let Some((k, i)) = oldest else { return };
            let set = self.sets.get_mut(&k).expect("刚找到的");
            if let State::Ready(b) = set.remove(i).state {
                self.bytes -= b.image.data.len();
            }
            if set.is_empty() {
                self.sets.remove(&k);
            }
        }
    }

    /// 这一帧要在 px（屏幕像素宽高）里画 src：返回手上最合适的一张；该有的那档没有就交给后台。
    pub fn get(&mut self, src: &Arc<str>, px: [f32; 2]) -> Option<ImageBrush> {
        let want = (px[0].max(px[1]).ceil() as u32).next_power_of_two().clamp(MIN_SIDE, MAX_SIDE);
        let set = self.sets.entry(src.clone()).or_default();
        if set.iter().any(|v| matches!(v.state, State::Missing)) {
            return None;
        }
        if !set.iter().any(|v| v.side == want) {
            let path = self.root.join(&**src);
            // 发不出去 = 解码线程没了：这张就当解不开，不拖垮界面。
            let state = match self.jobs.send(Job { src: src.clone(), side: want, path }) {
                Ok(()) => State::Loading,
                Err(_) => State::Missing,
            };
            set.push(Version { side: want, state, used: self.frame });
        }
        // 先要不比要的小的里最接近的，再退而求其次。
        let best = set.iter_mut().filter(|v| matches!(v.state, State::Ready(_))).min_by_key(|v| (v.side < want, v.side.abs_diff(want)))?;
        best.used = self.frame;
        match &best.state {
            State::Ready(b) => Some(b.clone()),
            _ => None,
        }
    }

    /// 换了快照（笔记可能刚放进图）：解不开的那些忘掉，下次画到时再试。解好的不动，免得每次编辑都重解。
    pub fn retry(&mut self) {
        for set in self.sets.values_mut() {
            set.retain(|v| !matches!(v.state, State::Missing));
        }
        self.sets.retain(|_, s| !s.is_empty());
    }

    /// 离屏截图用：等在解的都解完。有新图到了返回 true（再画一遍才看得到）。
    pub fn wait(&mut self) -> bool {
        let mut got = false;
        while self.sets.values().flatten().any(|v| matches!(v.state, State::Loading)) {
            let Ok(d) = self.done.recv() else {
                // 解码线程没了：还在等的都当解不开。
                self.sets.values_mut().flatten().filter(|v| matches!(v.state, State::Loading)).for_each(|v| v.state = State::Missing);
                break;
            };
            self.put(d);
            got = true;
        }
        got
    }

    fn put(&mut self, d: Done) {
        let Some(v) = self.sets.get_mut(&d.src).and_then(|s| s.iter_mut().find(|v| v.side == d.side)) else { return };
        v.state = match d.image {
            Some(img) => {
                self.bytes += img.data.len();
                State::Ready(ImageBrush::new(img))
            }
            None => State::Missing,
        };
    }
}

/// vello 0.12 的坑：一帧里没有任何"后绑定资源"（图、渐变、字形）时，resolve 直接回空的 Images（vello_encoding
/// resolve.rs：patches 为空就 `Images::default()`），图集被换成 1×1，可驻留表还记着图已经传上去了，
/// 之后同一个 Blob 再画就是空的。每帧在画面外填一个 1 像素的两色透明渐变：两个色标就会记一个 Ramp patch
/// （encoding.rs add_ramp），resolve 每帧都走完整的路，图集一直在。
fn keep_atlas(scene: &mut Scene) {
    let g = Gradient::new_linear((-2.0, -2.0), (-1.0, -1.0)).with_stops([(0.0, Color::new([0.0, 0.0, 0.0, 0.0])), (1.0, Color::new([1.0, 1.0, 1.0, 0.0]))]);
    scene.fill(Fill::NonZero, Affine::IDENTITY, &g, None, &Rect::new(-2.0, -2.0, -1.0, -1.0));
}

/// 读文件、按 EXIF 摆正（手机照片）、缩到短边不超过 side、长边不超过 MAX_SIDE（原图更小就不放大）。失败就是 None。
fn decode(path: &Path, side: u32) -> Option<ImageData> {
    let mut dec = ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let turn = dec.orientation().ok()?;
    let mut img = DynamicImage::from_decoder(dec).ok()?;
    img.apply_orientation(turn);
    let (w, h) = (img.width() as f64, img.height() as f64);
    let k = (side as f64 / w.min(h)).min(MAX_SIDE as f64 / w.max(h));
    if k < 1.0 {
        img = img.thumbnail(((w * k).ceil() as u32).max(1), ((h * k).ceil() as u32).max(1));
    }
    let rgba = img.into_rgba8();
    let (width, height) = rgba.dimensions();
    Some(ImageData { data: Blob::from(rgba.into_raw()), format: ImageFormat::Rgba8, alpha_type: ImageAlphaType::Alpha, width, height })
}
