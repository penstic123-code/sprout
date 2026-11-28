//! 位图（`Prim::Image`）：缓存 + 按 src 前缀分发的像素来源（source.rs）。
//! 界面线程每帧只查表：解好的图换成 ImageBrush 存着，同一个 Blob 一直用下去——vello 的图集按 Blob 的 id 认，
//! 所以一张图只上传一次（tiles.rs 的纸纹也靠这一点）。要的尺寸还没好时，先画手上最接近的一张；一张都没有就不画，
//! 底下是场景自己铺的占位。尺寸按 2 的幂分档：缩放时只有跨档才再要一次，不是每帧。
//! 缺的不在 `get` 里交出去，帧末（`end`）把"这一帧还在要的全部"整份交给各来源：滚出视野没再画的就此不要了。
//! 解不开（文件不在、坏图）的 src 另记一份集合交给界面（`missing`）：场景据此改画占位或退回不带图的样子，kb-scene 自己不碰文件。

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    time::Duration,
};

use vello::{
    Scene,
    kurbo::{Affine, Rect},
    peniko::{Color, Fill, Gradient, ImageBrush},
};

use crate::source::{Done, Files, PixelSource, Sink};

/// 尺寸分档的两头（像素）：再小看不出差别；再大屏幕上用不着、白占显存。MAX_SIDE 同时卡长边，
/// 所以任何一张图都远小于 vello 图集的上限 8192，超宽图也放得进。
const MIN_SIDE: u32 = 64;
pub(crate) const MAX_SIDE: u32 = 2048;
/// `wait` 等一张最久等多久：来源线程没了或卡死时不让离屏截图一直挂着。
const WAIT: Duration = Duration::from_secs(60);

pub struct Images {
    /// (src 前缀, 来源)：先登记的先认，最后一个前缀是空串，认全部（文件）。
    sources: Vec<(&'static str, Box<dyn PixelSource>)>,
    sink: Sink,
    done: Receiver<Done>,
    /// 每个 src 已有的各档。
    sets: HashMap<Arc<str>, Vec<Version>>,
    frame: u64,
    bytes: usize,
    /// 缓存上限（解好的 RGBA 字节），超了就丢最久没画过的；丢掉的再出现时后台重新要，界面不等。
    /// 这是我们自己拿着的那份。vello 另有两处：驻留表（按 Blob 共用同一份像素，不另拷，但被我们丢掉的图要等 vello
    /// 自己因图集放不下而清理时才真正释放）和 GPU 上的图集纹理（按需翻倍，最大 8192²，约 256 MB 显存）。
    budget: usize,
    /// 在等的清单（哪些 (src, 档) 还缺）自上次交给来源后变过：没变就不重建、不重交（每帧不分配）。
    wants_changed: bool,
    /// 解不开的 src（任一档 Missing）。共用一份、变了才换新的：界面按指针比就知道变没变（`missing`）。
    missing: Arc<HashSet<Arc<str>>>,
}

struct Version {
    side: u32,
    state: State,
    /// 最后一次画它的帧。
    used: u64,
}

enum State {
    Loading,
    /// 曾解码失败、换快照后后台静默重投（期间保留 `missing` 集合以防 A2 闪跳，解码成功后再原子移除并重绘）。
    Retrying,
    Ready(ImageBrush),
    /// 文件不在或解不开：画占位，换快照时（`retry`）静默重投。
    Missing,
}

impl Images {
    /// root：文件 src 相对的知识库文件夹。budget：缓存上限（字节，渲染设置 `[render] image_cache_mb`）。
    /// wake：来源做好一张时调用（在后台线程上），让窗口重画一帧把它换上。
    pub fn new(root: PathBuf, budget: usize, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let (tx, done) = mpsc::channel();
        let sink = Sink { tx, wake: Arc::new(wake) };
        let files = Files::new(root, sink.clone());
        Self { sources: vec![("", Box::new(files))], sink, done, sets: HashMap::new(), frame: 0, bytes: 0, budget, wants_changed: false, missing: Arc::default() }
    }

    /// 登记一个来源：src 以 prefix 开头的都交给它（比文件先认）。
    pub fn add_source(&mut self, prefix: &'static str, make: impl FnOnce(Sink) -> Box<dyn PixelSource>) {
        self.sources.insert(0, (prefix, make(self.sink.clone())));
    }

    /// 每帧开头：收下来源做好的图，给场景垫上保住图集的那一笔（keep_atlas）。
    pub fn begin(&mut self, scene: &mut Scene) {
        self.frame += 1;
        while let Ok(d) = self.done.try_recv() {
            self.put(d);
        }
        keep_atlas(scene);
    }

    /// 同一帧分批渲染的后续批次：只垫保住图集的一笔，不推进帧号。
    pub fn keep_atlas(&self, scene: &mut Scene) {
        keep_atlas(scene);
    }

    /// 每帧画完：这一帧没再要的"还在等"的撤掉（保留静默重试项），其余整份交给各来源；超了上限就丢最久没画的（这一帧画过的都留着，所以要在画完之后做）。
    pub fn end(&mut self) {
        // 这一帧没再要的"还在等"的撤掉；撤掉了、或有新要的（get）、做好了（put），清单才算变。
        for set in self.sets.values_mut() {
            let before = set.len();
            set.retain(|v| !matches!(v.state, State::Loading) || v.used == self.frame);
            self.wants_changed |= set.len() != before;
        }
        self.sets.retain(|_, s| !s.is_empty());
        if std::mem::take(&mut self.wants_changed) {
            self.dispatch_wants();
        }
        while self.bytes > self.budget {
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

    fn dispatch_wants(&mut self) {
        let mut wants: Vec<Vec<(Arc<str>, u32)>> = vec![Vec::new(); self.sources.len()];
        for (src, set) in &self.sets {
            let i = self.sources.iter().position(|(p, _)| src.starts_with(p)).expect("最后一个来源认全部");
            wants[i].extend(set.iter().filter(|v| matches!(v.state, State::Loading | State::Retrying)).map(|v| (src.clone(), v.side)));
        }
        for ((_, source), list) in self.sources.iter_mut().zip(&wants) {
            source.want(list);
        }
    }

    /// 这一帧要在 px（屏幕像素宽高）里画 src：返回手上最合适的一张；该有的那档没有就记下，帧末交给来源。
    pub fn get(&mut self, src: &Arc<str>, px: [f32; 2]) -> Option<ImageBrush> {
        let want = (px[0].max(px[1]).ceil() as u32).next_power_of_two().clamp(MIN_SIDE, MAX_SIDE);
        let set = self.sets.entry(src.clone()).or_default();
        if set.iter().any(|v| matches!(v.state, State::Missing | State::Retrying)) {
            return None;
        }
        match set.iter_mut().find(|v| v.side == want) {
            Some(v) => v.used = self.frame,
            None => {
                set.push(Version { side: want, state: State::Loading, used: self.frame });
                self.wants_changed = true;
            }
        }
        // 先要不比要的小的里最接近的，再退而求其次。
        let best = set.iter_mut().filter(|v| matches!(v.state, State::Ready(_))).min_by_key(|v| (v.side < want, v.side.abs_diff(want)))?;
        best.used = self.frame;
        match &best.state {
            State::Ready(b) => Some(b.clone()),
            _ => None,
        }
    }

    /// 解不开的 src。同一份一直交出去，有新的解不开或 `retry` 清掉时才换一份。
    pub fn missing(&self) -> Arc<HashSet<Arc<str>>> {
        self.missing.clone()
    }

    /// 换了快照（笔记可能刚放进图）：主动向后台静默重投曾失败的图，期间保留 `missing` 集合避免无关封面闪跳（A2），
    /// 仅当后台解码真正成功进入 `put` 时原子移除 `missing` 并由 `Sink::wake` 触发重绘。
    pub fn retry(&mut self) {
        let mut any = false;
        for set in self.sets.values_mut() {
            for v in set.iter_mut() {
                if matches!(v.state, State::Missing) {
                    v.state = State::Retrying;
                    any = true;
                }
            }
        }
        if any {
            self.wants_changed = false;
            self.dispatch_wants();
        }
    }

    /// 离屏截图用：等在要的都好。有新图到了返回 true（再画一遍才看得到）。
    pub fn wait(&mut self) -> bool {
        let mut got = false;
        while self.sets.values().flatten().any(|v| matches!(v.state, State::Loading | State::Retrying)) {
            match self.done.recv_timeout(WAIT) {
                Ok(d) => {
                    self.put(d);
                    got = true;
                }
                // 来源没了或卡死：还在等的都当解不开。
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                    let missing = Arc::make_mut(&mut self.missing);
                    for (src, set) in &mut self.sets {
                        for v in set.iter_mut().filter(|v| matches!(v.state, State::Loading | State::Retrying)) {
                            v.state = State::Missing;
                            missing.insert(src.clone());
                        }
                    }
                    break;
                }
            }
        }
        got
    }

    /// 只收还在等的那一档：撤掉又重新要的、重复做好的，都不会把字节记两遍。
    fn put(&mut self, d: Done) {
        let Some(v) = self.sets.get_mut(&d.src).and_then(|s| s.iter_mut().find(|v| v.side == d.side && matches!(v.state, State::Loading | State::Retrying))) else { return };
        self.wants_changed = true;
        v.state = match d.image {
            Some(img) => {
                if self.missing.contains(&d.src) {
                    Arc::make_mut(&mut self.missing).remove(&d.src);
                }
                self.bytes += img.data.len();
                State::Ready(ImageBrush::new(img))
            }
            None => {
                if !self.missing.contains(&d.src) {
                    Arc::make_mut(&mut self.missing).insert(d.src);
                }
                State::Missing
            }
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

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use vello::peniko::{Blob, ImageAlphaType, ImageData, ImageFormat};

    use super::*;

    struct FakeSource {
        sink: Sink,
        ready: Arc<Mutex<bool>>,
        wants: Arc<Mutex<Vec<(Arc<str>, u32)>>>,
    }

    impl PixelSource for FakeSource {
        fn want(&mut self, list: &[(Arc<str>, u32)]) {
            *self.wants.lock().unwrap() = list.to_vec();
            let ok = *self.ready.lock().unwrap();
            for (src, side) in list {
                let image = ok.then(|| ImageData {
                    data: Blob::from(vec![255u8; 4]),
                    format: ImageFormat::Rgba8,
                    alpha_type: ImageAlphaType::Alpha,
                    width: 1,
                    height: 1,
                });
                self.sink.send(Done { src: src.clone(), side: *side, image });
            }
        }
    }

    /// P0-5：失败的图片经 retry() 静默重投后台；期间保留 missing 防 A2 闪跳，解码成功后自动清出 missing 并命中缓存。
    #[test]
    fn retry_re_dispatches_without_clearing_missing_until_decoded() {
        let ready = Arc::new(Mutex::new(false));
        let wants = Arc::new(Mutex::new(Vec::new()));
        let mut imgs = Images::new(PathBuf::from("."), 1024 * 1024, || {});
        let (r2, w2) = (ready.clone(), wants.clone());
        imgs.add_source("fake:", move |sink| Box::new(FakeSource { sink, ready: r2, wants: w2 }));

        let src: Arc<str> = Arc::from("fake:pic");
        let mut scene = Scene::new();
        imgs.begin(&mut scene);
        assert!(imgs.get(&src, [128.0, 128.0]).is_none());
        imgs.end();
        imgs.begin(&mut scene);
        assert!(imgs.missing().contains(&src), "首次解码失败进入 missing");

        // 文件尚未就绪时 retry：仍保留 missing（不闪跳），后台收到重投。
        imgs.retry();
        assert!(imgs.missing().contains(&src), "retry 期间保留 missing");
        assert!(!wants.lock().unwrap().is_empty(), "retry 必须主动向后台重投");
        imgs.begin(&mut scene);
        assert!(imgs.missing().contains(&src));

        // 文件落盘后 retry：后台解出像素并原子移出 missing。
        *ready.lock().unwrap() = true;
        imgs.retry();
        imgs.begin(&mut scene);
        assert!(!imgs.missing().contains(&src), "解码成功后原子移除 missing");
        assert!(imgs.get(&src, [128.0, 128.0]).is_some(), "新解出的位图立刻可用");
    }
}
