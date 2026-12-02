//! 字形轮廓缓存：一个字形（字体、字形号、加粗外扩、斜体）编成一小段 vello 场景（一条填充路径），文字（text.rs）按行拼起来。
//! 为什么不交给 vello 的 `draw_glyphs`：vello 每帧把整个场景的路径数据拷进 GPU 缓冲再展平，开销跟路径数据的字数走；
//! 楷体的汉字轮廓又细又多（一个字八十多段），一屏几千个字时每帧要搬好几 MB，渲染提交就要好几毫秒。
//! 这里轮廓按字体单位（整数）存成 16 位整数点（vello 编码本来就有的格式，GPU 照样读），路径数据只有 32 位浮点的一半；
//! 画时整体缩到字号，所以不加粗的字形各种字号共用一份。
//! 轮廓的取法和 vello 一样（skrifa 不微调的轮廓；合成粗体用同一个 `expand_path` 往外扩；斜体是字形内的错切），形状一样，
//! 只差取整到字体单位（千分之一 em 量级，屏上看不出）。

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock, PoisonError},
};

use skrifa::{
    GlyphId, MetadataProvider,
    instance::{NormalizedCoord, Size},
    outline::{DrawSettings, OutlinePen},
    raw::{TableProvider, types::F2Dot14},
};
use vello::{
    FontEmbolden, Scene,
    kurbo::{self, Affine, BezPath, Point},
    low_level::vello_encoding::PathTag,
    peniko::{Color, Fill, FontData},
};

/// （字体数据 id、字体在集合里的下标、字形号、字号、加粗外扩、斜体错切、可变字体坐标的哈希），浮点按位。
/// 加粗外扩的宽是按字号给的，换成字体单位跟字号有关，所以加粗的字形带上字号；不加粗的字号记 0、各种字号共用。
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    font: (u64, u32),
    glyph: u32,
    size: u32,
    grow: u64,
    skew: u64,
    coords: u64,
}

impl Key {
    fn new(face: &Face, id: u32) -> Self {
        let grow = face.embolden.amount.xx;
        Key {
            font: (face.font.data.id(), face.font.index),
            glyph: id,
            size: if grow == 0.0 { 0 } else { face.size.to_bits() },
            grow: grow.to_bits(),
            skew: face.skew.map_or(0, |a| a.as_coeffs()[2].to_bits()),
            coords: face.coords.iter().fold(0u64, |h, &c| h.wrapping_mul(0x0000_0100_0000_01b3) ^ u64::from(c as u16)),
        }
    }
}

/// 拼行时取字形的地方：界面线程直接用缓存（`Glyphs`），别的线程只读缓存、缺的自己取了先记着（`Local`）。
pub trait Outlines {
    fn get(&mut self, face: &Face, scale: f64, id: u32) -> Option<&Scene>;
}

impl Outlines for Glyphs {
    fn get(&mut self, face: &Face, scale: f64, id: u32) -> Option<&Scene> {
        Glyphs::get(self, face, scale, id)
    }
}

/// 一批新字里缓存没有的字形：几个帮忙线程共用一张表，同一个字形只取一次（别的线程要同一个就等它取完）；排完交回界面线程 `Glyphs::absorb`。
/// 常用字在一批里的好多段字里都有，各取各的话同一个字形要重取好几遍。
#[derive(Default)]
pub struct Fresh(Mutex<HashMap<Key, Arc<OnceLock<Option<Scene>>>>>);

/// 一个帮忙拼行的线程手里的字形：缓存里有的照用（只读，几个线程同时读），没有的到 `Fresh` 里取。
/// 缓存里那份用到了也不在这里续命（只读）：拼好的行自己留着路径，字形丢了只是下回新字再取一次。
pub struct Local<'a> {
    shared: &'a Glyphs,
    fresh: &'a Fresh,
    /// 这个线程已经从 `Fresh` 拿过的，再要不用上锁。
    mine: HashMap<Key, Arc<OnceLock<Option<Scene>>>>,
}

impl<'a> Local<'a> {
    pub fn new(shared: &'a Glyphs, fresh: &'a Fresh) -> Self {
        Self { shared, fresh, mine: HashMap::new() }
    }
}

impl Outlines for Local<'_> {
    fn get(&mut self, face: &Face, scale: f64, id: u32) -> Option<&Scene> {
        let key = Key::new(face, id);
        if let Some(s) = self.shared.cache.get(&key) {
            return s.scene.as_ref();
        }
        let fresh = self.fresh;
        let cell = self.mine.entry(key).or_insert_with(|| fresh.0.lock().unwrap_or_else(PoisonError::into_inner).entry(key).or_default().clone());
        cell.get_or_init(|| outline(face, scale, id)).as_ref()
    }
}

/// 一个字形编好的样子：字体单位里一条填充路径（颜色是占位的黑，拼进行里再换）；空白字形（空格）是 None。
struct Shape {
    scene: Option<Scene>,
    last: u64,
}

/// 一次取字形的参数：同一段字（一个 glyph run）里都一样。
pub struct Face<'a> {
    pub font: &'a FontData,
    pub size: f32,
    pub embolden: FontEmbolden,
    /// 字形内的变换（合成斜体的错切），None = 不变。
    pub skew: Option<Affine>,
    /// 可变字体坐标（裸 i16，平时为空）。
    pub coords: &'a [i16],
}

impl Face<'_> {
    /// 字体单位 → 字号单位的倍数（字号 / 每 em 的字体单位数）。读不了字体是 None。
    pub fn scale(&self) -> Option<f64> {
        let font = skrifa::FontRef::from_index(self.font.data.as_ref(), self.font.index).ok()?;
        let upm = font.head().ok()?.units_per_em();
        Some(f64::from(self.size) / f64::from(upm.max(1)))
    }
}

#[derive(Default)]
pub struct Glyphs {
    cache: HashMap<Key, Shape>,
    frame: u64,
}

/// 字形多少帧没用到就丢：只在新排的字拼行时用到，拼好的行自己留着路径，所以丢了也不影响画。
const KEEP_FRAMES: u64 = 180;
const MAX_ENTRIES: usize = 8192;

impl Glyphs {
    /// 字形 id 编好的那一段（字体单位，原点在字形原点，y 朝下；贴时乘 `Face::scale` 缩到字号）。空白字形 None。
    pub fn get(&mut self, face: &Face, scale: f64, id: u32) -> Option<&Scene> {
        let frame = self.frame;
        let shape = self.cache.entry(Key::new(face, id)).or_insert_with(|| Shape { scene: outline(face, scale, id), last: frame });
        shape.last = frame;
        shape.scene.as_ref()
    }

    /// 帮忙线程拼行时新取的字形收进来（这时各线程的 `Local` 都已放手）。
    pub fn absorb(&mut self, fresh: Fresh) {
        let frame = self.frame;
        for (key, cell) in fresh.0.into_inner().unwrap_or_else(PoisonError::into_inner) {
            if let Some(scene) = Arc::into_inner(cell).and_then(OnceLock::into_inner) {
                self.cache.entry(key).or_insert(Shape { scene, last: frame });
            }
        }
    }

    /// 一帧结束：推进帧号，丢掉很久没用到的；太多时只留最近用到的。
    pub fn sweep(&mut self) {
        let frame = self.frame;
        self.frame = frame.wrapping_add(1);
        let cutoff = frame.saturating_sub(KEEP_FRAMES);
        self.cache.retain(|_, s| s.last >= cutoff);
        if self.cache.len() > MAX_ENTRIES {
            let mut stamps: Vec<u64> = self.cache.values().map(|s| s.last).collect();
            stamps.sort_unstable();
            let keep_from = stamps[stamps.len() - MAX_ENTRIES];
            self.cache.retain(|_, s| s.last >= keep_from);
        }
    }
}

/// 取轮廓（字体单位、y 朝上），合成粗体就往外扩（宽、容差从字号单位换成字体单位），再斜体错切、翻成 y 朝下，编成一条填充路径，
/// 最后把点换成 16 位整数。
fn outline(face: &Face, scale: f64, id: u32) -> Option<Scene> {
    let font = skrifa::FontRef::from_index(face.font.data.as_ref(), face.font.index).ok()?;
    let glyph = font.outline_glyphs().get(GlyphId::new(id))?;
    let coords: Vec<NormalizedCoord> = face.coords.iter().map(|&c| F2Dot14::from_bits(c)).collect();
    let mut path = BezPath::new();
    glyph.draw(DrawSettings::unhinted(Size::unscaled(), coords.as_slice()), &mut Pen(&mut path)).ok()?;
    if path.elements().is_empty() {
        return None;
    }
    let e = &face.embolden;
    if e.amount != kurbo::Diagonal2::new(0.0, 0.0) {
        let k = 1.0 / scale;
        path = kurbo::expand_path(&path, kurbo::Diagonal2::new(e.amount.xx * k, e.amount.yy * k), e.join, e.miter_limit, e.tolerance * k);
    }
    path.apply_affine(Affine::FLIP_Y * face.skew.unwrap_or(Affine::IDENTITY));
    let mut scene = Scene::new();
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::BLACK, None, &path);
    narrow(&mut scene);
    Some(scene)
}

/// 路径点从 32 位浮点（每点两个字）换成 16 位整数（每点一个字，低 16 位 x、高 16 位 y，vello 着色器 `read_i16_point` 的格式）：
/// 段标记去掉浮点位，点四舍五入到字体单位。每段读几个点、往后跳几个字由段标记各自算，所以和别的路径的浮点点混在一个场景里也对得上。
fn narrow(scene: &mut Scene) {
    let enc = scene.encoding_mut();
    for tag in enc.path_tags.iter_mut().filter(|t| t.is_path_segment()) {
        *tag = PathTag(tag.0 & !F32_BIT);
    }
    let int = |w: u32| u32::from(f32::from_bits(w).round().clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16 as u16);
    enc.path_data = enc.path_data.chunks_exact(2).map(|p| int(p[0]) | int(p[1]) << 16).collect();
}

/// vello 段标记里"点是 32 位浮点"的那一位（vello_encoding `PathTag::F32_BIT`，没有公开）。
const F32_BIT: u8 = 0x8;

struct Pen<'a>(&'a mut BezPath);

impl OutlinePen for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(Point::new(x.into(), y.into()));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(Point::new(x.into(), y.into()));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0.quad_to(Point::new(cx0.into(), cy0.into()), Point::new(x.into(), y.into()));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.curve_to(Point::new(cx0.into(), cy0.into()), Point::new(cx1.into(), cy1.into()), Point::new(x.into(), y.into()));
    }

    fn close(&mut self) {
        self.0.close_path();
    }
}

