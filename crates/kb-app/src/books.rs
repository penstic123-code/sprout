//! 书页位图的来源（design/reading.md 第 1、7 节）：kb-render 的位图缓存遇到 `page:` 开头的 src 就交给这里，
//! 这里翻成 kb-reader 文档线程的活（`Visible` 档），做好的页图经 `Sink` 送回缓存。kb-render 不认识书。
//! 文档线程全程序一条，由 main 起（`start_reader`）并持有；`Books` 持有它的把手，每建一个位图来源取一个客户端，阅读页（RD4）同样取自己的，不另起。
//!
//! src 的写法：`page:<书 id>/<页>`（整页）或 `page:<书 id>/<页>#<k>:<列>,<行>`（页每边切 k 份后的一块，
//! 缓存的"档"= 这一块的长边像素）。书 id 对应的文件路径由阅读页登记在 `paths`。

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc::Receiver},
    thread,
};

use kb_reader::{Book, Client, Job, Reader, Reply, Tier, Tile, Want};
use kb_render::source::{Done, PixelSource, Sink};

const DEFAULTS: &str = include_str!("../../../assets/reader/defaults.toml");

/// `[reader]` 里切块的几项。预取页数 `prefetch` 归阅读页（RD4）：它知道往哪个方向读。
#[derive(Clone, Debug)]
pub struct ReaderSettings {
    pub tile_from: u32,
    pub tile_side: u32,
}

impl ReaderSettings {
    pub fn load(vault: Option<&Path>) -> Result<Self, String> {
        let all = kb_settings::load(DEFAULTS, vault)?;
        let r = all.get("reader").and_then(|t| t.as_table()).ok_or("缺 [reader]")?;
        let num = |k: &str| r.get(k).and_then(|v| v.as_integer()).filter(|n| *n > 0).map(|n| n as usize).ok_or(format!("[reader] {k} 要写大于 0 的整数"));
        Ok(Self { tile_from: num("tile_from")? as u32, tile_side: num("tile_side")? as u32 })
    }

    /// 页放大到长边 `full_side` 像素时每边切几份：没到 `tile_from` 不切（1），到了就取让一块不超过 `tile_side` 的最小 2 的幂。
    #[allow(dead_code)] // 阅读页（RD4）算书页图元时用
    pub fn grid(&self, full_side: f32) -> u32 {
        if full_side <= self.tile_from as f32 { 1 } else { ((full_side / self.tile_side as f32).ceil() as u32).next_power_of_two() }
    }
}

/// 书 id → 文件路径。阅读页打开一本书时登记，位图来源按它找文件。
pub type Paths = Arc<Mutex<HashMap<String, Book>>>;

pub struct Books {
    /// 文档线程的把手：每建一个位图来源（窗口每次 resumed）取一个新客户端。
    reader: Reader,
    #[allow(dead_code)] // 阅读页（RD4）取切块设置用
    pub settings: ReaderSettings,
    pub paths: Paths,
}

impl Books {
    /// 在已有的文档线程上取一个客户端（线程不在这里起，全程序一条）。
    pub fn start(vault: Option<&Path>, reader: Reader) -> Self {
        let settings = ReaderSettings::load(vault).unwrap_or_else(|e| {
            eprintln!("读书设置有错，用默认: {e}");
            ReaderSettings::load(None).expect("默认读书设置")
        });
        Self { reader, settings, paths: Paths::default() }
    }

    /// 阅读页的口子：文档线程上一个客户端（打开书取页尺寸、取文字层）和书 id → 路径的登记表（位图来源按它找文件）。
    /// 回信不叫醒窗口：阅读页等回信时自己接着画（read_page/）。
    pub fn reading(&mut self) -> (Client, Receiver<Reply>, Paths) {
        let (client, replies) = self.reader.client(|| {});
        (client, replies, self.paths.clone())
    }

    /// 交给 `Renderer::add_source("page:", …)` 的工厂。
    pub fn source(&mut self) -> impl FnOnce(Sink) -> Box<dyn PixelSource> {
        // 回信由转发线程收；叫窗口重画交给 Sink（它在送进缓存之后才叫），所以客户端自己的 wake 什么也不做
        let (client, replies) = self.reader.client(|| {});
        let paths = self.paths.clone();
        move |sink| {
            let pending = Pending::default();
            let (p, s) = (pending.clone(), sink.clone());
            thread::Builder::new()
                .name("kb-book-pixels".into())
                .spawn(move || {
                    // 客户端丢掉（缓存没了）后回信的口断开，线程自己退出
                    for reply in replies {
                        let Reply::Page { want, image } = reply else { continue };
                        // 已经被新的一份换掉（滚出视野）的活，回信到了也没人要
                        let Some((src, side)) = take(&p, &want) else { continue };
                        let done = match image {
                            Ok(b) => Done::rgba(src, side, b.width, b.height, b.rgba),
                            Err(e) => {
                                eprintln!("书页 {src} 渲染失败：{e}");
                                Done::failed(src, side)
                            }
                        };
                        if !s.send(done) {
                            break;
                        }
                    }
                })
                .expect("起书页位图线程");
            Box::new(BookPixels { client, paths, pending, sink, sent: Vec::new() })
        }
    }
}

/// 起全程序唯一的文档线程（绑 pdfium.dll 在线程里做，不挡界面）。
pub fn start_reader() -> Reader {
    Reader::start(dll_dir())
}

/// 开发时库在 third_party/pdfium 下（scripts/fetch-pdfium.ps1 下的；Windows 在 bin，macOS 在 lib），发布版在程序旁边
/// （Windows 是 package.ps1 放的；macOS 的 .app 里是 Contents/MacOS 或 Contents/Frameworks）。
fn dll_dir() -> PathBuf {
    let file = kb_reader::library_file();
    let exe = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    let mut beside = exe.iter().flat_map(|d| [d.clone(), d.join("../Frameworks")]);
    let dev = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/pdfium").join(if cfg!(windows) { "bin" } else { "lib" });
    beside.find(|d| d.join(&file).exists()).unwrap_or(dev)
}

/// 交出去还没回信的活，对着缓存里的 (src, 档)。
type Pending = Arc<Mutex<Vec<(Want, Arc<str>, u32)>>>;

fn take(pending: &Pending, want: &Want) -> Option<(Arc<str>, u32)> {
    let mut l = pending.lock().expect("pending");
    let i = l.iter().position(|(w, _, _)| w == want)?;
    let (_, src, side) = l.remove(i);
    Some((src, side))
}

struct BookPixels {
    client: Client,
    paths: Paths,
    pending: Pending,
    sink: Sink,
    /// 上一次交出去的清单（排过序）：一样就不重交，免得每帧都让文档线程重排队。
    sent: Vec<(Arc<str>, u32)>,
}

impl PixelSource for BookPixels {
    fn want(&mut self, list: &[(Arc<str>, u32)]) {
        let mut list = list.to_vec();
        list.sort();
        if list == self.sent {
            return;
        }
        let paths = self.paths.lock().expect("paths");
        let (mut jobs, mut wants) = (Vec::new(), Vec::new());
        for (src, side) in &list {
            // 解不出的 src（书没登记、写法不对）立刻回失败，免得缓存一直等
            match parse(src).and_then(|(id, page, tile)| Some((paths.get(id)?.clone(), page, tile))) {
                Some((book, page, tile)) => {
                    let want = Want { book, page, job: Job::Render { side: *side, tile }, tier: Tier::Visible };
                    jobs.push((want.clone(), src.clone(), *side));
                    wants.push(want);
                }
                None => drop(self.sink.send(Done::failed(src.clone(), *side))),
            }
        }
        *self.pending.lock().expect("pending") = jobs;
        self.client.want(wants);
        self.sent = list;
    }
}

/// `page:<书 id>/<页>[#<k>:<列>,<行>]` → (书 id, 页, 块)。
fn parse(src: &str) -> Option<(&str, u32, Tile)> {
    let rest = src.strip_prefix("page:")?;
    let (rest, tile) = match rest.split_once('#') {
        Some((r, t)) => {
            let (k, cr) = t.split_once(':')?;
            let (col, row) = cr.split_once(',')?;
            let tile = Tile { k: k.parse().ok()?, col: col.parse().ok()?, row: row.parse().ok()? };
            (r, if tile.k > 0 && tile.col < tile.k && tile.row < tile.k { tile } else { return None })
        }
        None => (rest, Tile::WHOLE),
    };
    let (id, page) = rest.rsplit_once('/')?;
    Some((id, page.parse().ok()?, tile))
}

/// `parse` 的反面：书页图元（阅读页）按它写 src，写法只在这一个文件里。
pub fn page_src(id: &str, page: u32, tile: Tile) -> Arc<str> {
    if tile == Tile::WHOLE { format!("page:{id}/{page}") } else { format!("page:{id}/{page}#{}:{},{}", tile.k, tile.col, tile.row) }.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use vello::Scene;

    #[test]
    fn src_round_trips_and_rejects_bad_tiles() {
        for t in [Tile::WHOLE, Tile { k: 4, col: 3, row: 0 }] {
            let s = page_src("abc/def", 12, t);
            assert_eq!(parse(&s), Some(("abc/def", 12, t)));
        }
        assert_eq!(parse("page:x/1#2:2,0"), None);
        assert_eq!(parse("notes/a.png"), None);
    }

    #[test]
    fn grid_follows_settings() {
        let s = ReaderSettings::load(None).unwrap();
        assert_eq!(s.grid(s.tile_from as f32), 1);
        assert_eq!(s.grid(s.tile_from as f32 + 1.0), (s.tile_from / s.tile_side + 1).next_power_of_two());
    }

    /// 一页 PDF 走完：登记书 → 位图缓存按 `page:` 前缀交给文档线程 → 页图回到缓存（整页和一块各一档）。
    /// 先跑 scripts/fetch-pdfium.ps1。
    #[test]
    fn pdf_page_reaches_the_image_cache() {
        let mut books = Books::start(None, start_reader());
        let pdf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kb-reader/testdata/zh.pdf");
        books.paths.lock().unwrap().insert("zh".into(), Arc::from(pdf));
        let mut images = kb_render::Images::new(std::env::temp_dir(), 64 << 20, || {});
        images.add_source("page:", books.source());
        let (whole, tile) = (page_src("zh", 0, Tile::WHOLE), page_src("zh", 0, Tile { k: 2, col: 1, row: 1 }));
        let missing = page_src("nope", 0, Tile::WHOLE);
        let mut scene = Scene::new();
        let mut frame = |images: &mut kb_render::Images| {
            images.begin(&mut scene);
            let got = [images.get(&whole, [400.0, 560.0]).is_some(), images.get(&tile, [256.0, 256.0]).is_some(), images.get(&missing, [64.0, 64.0]).is_some()];
            images.end();
            got
        };
        assert_eq!(frame(&mut images), [false, false, false], "第一帧还没有，先交给来源");
        assert!(images.wait(), "等到页图");
        assert_eq!(frame(&mut images), [true, true, false], "整页和一块进了缓存，没登记的书画占位");
    }
}
