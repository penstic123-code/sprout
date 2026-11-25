//! 位图（`Prim::Image`）：后台线程解码、按显示尺寸缩小、有上限的缓存。
//! 界面线程每帧只查表：解好的图换成 ImageBrush 存着，同一个 Blob 一直用下去——vello 的图集按 Blob 的 id 认，
//! 所以一张图只上传一次（tiles.rs 的纸纹也靠这一点）。要的尺寸还没解好时，先画手上最接近的一张；一张都没有就不画，
//! 底下是场景自己铺的占位。尺寸按 2 的幂分档：缩放时只有跨档才再解一次，不是每帧。

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use image::{DynamicImage, ImageDecoder, ImageReader};
use vello::peniko::{Blob, ImageAlphaType, ImageBrush, ImageData, ImageFormat};

/// 缓存的上限（解好的 RGBA 字节）。超了就丢最久没画过的；丢掉的再出现时后台重新解，界面不等。
const BUDGET: usize = 256 << 20;
/// 尺寸分档的两头（短边像素）：再小看不出差别，再大屏幕上也用不着，白占显存。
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
    /// 解好的像素（原样留着）和这阵子交给 vello 的画刷（像素同一份，Blob 的 id 可能换过，见 `lost`）。
    Ready(Blob<u8>, ImageBrush),
    /// 文件不在或解不开：不再请求，一直画占位。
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
        thread::Builder::new()
            .name("kb-images".into())
            .spawn(move || {
                for j in rx {
                    let image = decode(&j.path, j.side);
                    if tx.send(Done { src: j.src, side: j.side, image }).is_err() {
                        break;
                    }
                    wake();
                }
            })
            .expect("起解码线程");
        Self { root, jobs, done, sets: HashMap::new(), frame: 0, bytes: 0 }
    }

    /// 每帧开头：收下后台解好的图，超了上限就丢最久没画的。
    pub fn begin(&mut self) {
        self.frame += 1;
        while let Ok(d) = self.done.try_recv() {
            self.put(d);
        }
        self.trim();
    }

    /// 这一帧要在 px（屏幕像素宽高）里画 src：返回手上最合适的一张；该有的那档没有就交给后台。
    pub fn get(&mut self, src: &Arc<str>, px: [f32; 2]) -> Option<ImageBrush> {
        let want = (px[0].max(px[1]).ceil() as u32).next_power_of_two().clamp(MIN_SIDE, MAX_SIDE);
        let set = self.sets.entry(src.clone()).or_default();
        if set.iter().any(|v| matches!(v.state, State::Missing)) {
            return None;
        }
        if !set.iter().any(|v| v.side == want) {
            set.push(Version { side: want, state: State::Loading, used: self.frame });
            let path = self.root.join(&**src);
            self.jobs.send(Job { src: src.clone(), side: want, path }).expect("解码线程活着");
        }
        // 先要不比要的小的里最接近的，再退而求其次。
        let best = set.iter_mut().filter(|v| matches!(v.state, State::Ready(..))).min_by_key(|v| (v.side < want, v.side.abs_diff(want)))?;
        best.used = self.frame;
        match &best.state {
            State::Ready(_, b) => Some(b.clone()),
            _ => None,
        }
    }

    /// 离屏截图用：等在解的都解完。有新图到了返回 true（再画一遍才看得到）。
    pub fn wait(&mut self) -> bool {
        let mut got = false;
        while self.sets.values().flatten().any(|v| matches!(v.state, State::Loading)) {
            let d = self.done.recv().expect("解码线程活着");
            self.put(d);
            got = true;
        }
        got
    }

    /// vello 0.12 的坑：一帧里没有任何"后绑定资源"（图、渐变、字）时，它把图集换成 1×1 的空图，
    /// 却还记着图已经传上去了，之后同一个 Blob 再画就是空的（vello_encoding resolve.rs：patches 为空直接回 Images::default）。
    /// 渲染器碰到这样的帧就调这里：给每张图换一个新 id 的 Blob（像素共用，不拷贝），下次画时 vello 当新图重新上传一次。
    pub fn lost(&mut self) {
        for v in self.sets.values_mut().flatten() {
            if let State::Ready(px, b) = &mut v.state {
                b.image.data = Blob::new(Arc::new(px.clone()));
            }
        }
    }

    fn put(&mut self, d: Done) {
        let Some(v) = self.sets.get_mut(&d.src).and_then(|s| s.iter_mut().find(|v| v.side == d.side)) else { return };
        v.state = match d.image {
            Some(img) => {
                self.bytes += img.data.len();
                State::Ready(img.data.clone(), ImageBrush::new(img))
            }
            None => State::Missing,
        };
    }

    /// 超了上限：丢最久没画的那档，直到不超；这一帧画着的不丢。
    fn trim(&mut self) {
        while self.bytes > BUDGET {
            let oldest = self
                .sets
                .iter()
                .flat_map(|(k, s)| s.iter().enumerate().map(move |(i, v)| (k, i, v)))
                .filter(|(_, _, v)| matches!(v.state, State::Ready(..)) && v.used < self.frame)
                .min_by_key(|(_, _, v)| v.used)
                .map(|(k, i, _)| (k.clone(), i));
            let Some((k, i)) = oldest else { return };
            let set = self.sets.get_mut(&k).expect("刚找到的");
            if let State::Ready(px, _) = set.remove(i).state {
                self.bytes -= px.len();
            }
            if set.is_empty() {
                self.sets.remove(&k);
            }
        }
    }
}

/// 读文件、按 EXIF 摆正（手机照片）、短边缩到 side（原图更小就不放大）。失败就是 None。
fn decode(path: &Path, side: u32) -> Option<ImageData> {
    let mut dec = ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let turn = dec.orientation().ok()?;
    let mut img = DynamicImage::from_decoder(dec).ok()?;
    img.apply_orientation(turn);
    let short = img.width().min(img.height());
    if short > side {
        let k = side as f64 / short as f64;
        img = img.thumbnail((img.width() as f64 * k).ceil() as u32, (img.height() as f64 * k).ceil() as u32);
    }
    let rgba = img.into_rgba8();
    let (width, height) = rgba.dimensions();
    Some(ImageData { data: Blob::from(rgba.into_raw()), format: ImageFormat::Rgba8, alpha_type: ImageAlphaType::Alpha, width, height })
}
