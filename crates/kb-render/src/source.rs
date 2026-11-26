//! 像素来源：`Images`（images.rs）不管像素从哪来，只按 src 的前缀把"还缺的"交给对应的来源，做好的经 `Sink` 送回。
//! 文件来源（`Files`）在这里；别的来源（读书的 `page:`）由 kb-app 注册，kb-render 不认识书。

use std::{
    collections::HashSet,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Sender},
    },
    thread,
};

use image::{DynamicImage, ImageDecoder, ImageReader};
use vello::peniko::{Blob, ImageAlphaType, ImageData, ImageFormat};

use crate::images::MAX_SIDE;

/// 来源做好的一张。`image` 是 None 就是解不开（文件不在、坏了、页码越界）。
pub struct Done {
    pub src: Arc<str>,
    pub side: u32,
    pub image: Option<ImageData>,
}

impl Done {
    pub fn rgba(src: Arc<str>, side: u32, width: u32, height: u32, rgba: Vec<u8>) -> Self {
        let image = ImageData { data: Blob::from(rgba), format: ImageFormat::Rgba8, alpha_type: ImageAlphaType::Alpha, width, height };
        Self { src, side, image: Some(image) }
    }

    pub fn failed(src: Arc<str>, side: u32) -> Self {
        Self { src, side, image: None }
    }
}

/// 来源把做好的送回缓存的口：送出后叫窗口重画一帧换上（可在任何线程上用）。
#[derive(Clone)]
pub struct Sink {
    pub(crate) tx: Sender<Done>,
    pub(crate) wake: Arc<dyn Fn() + Send + Sync>,
}

impl Sink {
    /// 缓存没了（渲染器丢掉）就是 false，来源线程该收工。
    pub fn send(&self, d: Done) -> bool {
        let ok = self.tx.send(d).is_ok();
        if ok {
            (self.wake)();
        }
        ok
    }
}

pub trait PixelSource {
    /// 这一帧还缺的全部 (src, 档)，整份换掉上次的：不在里面的就是不再要了，来源可以丢。做好的经 `Sink` 送回，不在这里等。
    fn want(&mut self, list: &[(Arc<str>, u32)]);
}

/// 知识库里的文件：一条线程按先后解。
pub struct Files {
    jobs: Sender<(Arc<str>, u32)>,
    /// 已经交给线程、这一帧还在要的；不重复交。
    sent: HashSet<(Arc<str>, u32)>,
}

impl Files {
    /// root：src 相对的知识库文件夹。
    pub fn new(root: PathBuf, sink: Sink) -> Self {
        let (jobs, rx) = mpsc::channel::<(Arc<str>, u32)>();
        // 一条线程：图不多，解码本身才是大头，多线程只会抢 CPU。渲染器丢掉时 jobs 跟着断，线程自己退出。
        // 解码器碰上坏文件可能 panic：接住当成解不开，线程照常活着。
        thread::Builder::new()
            .name("kb-images".into())
            .spawn(move || {
                for (src, side) in rx {
                    let image = catch_unwind(AssertUnwindSafe(|| decode(&root.join(&*src), side))).ok().flatten();
                    if !sink.send(Done { src, side, image }) {
                        break;
                    }
                }
            })
            .expect("起解码线程");
        Self { jobs, sent: HashSet::new() }
    }
}

impl PixelSource for Files {
    fn want(&mut self, list: &[(Arc<str>, u32)]) {
        self.sent.retain(|k| list.contains(k));
        for k in list {
            // 发不出去 = 解码线程没了：这张一直等不到，由 Images::wait 的超时当解不开
            if !self.sent.contains(k) && self.jobs.send(k.clone()).is_ok() {
                self.sent.insert(k.clone());
            }
        }
    }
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
