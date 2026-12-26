//! 读书（design/reading.md）：打开 PDF、取页尺寸、按档渲染页面位图、取逐字的文字层、选字；解析 EPUB 并渲染封面；附件取文字（`extract`，design/inbox.md 5.5）。
//! PDFium 不能并发，全程序只有一条文档线程持有它（`Reader`）；阅读页和导入管线各拿一个 `Client` 往同一个优先队列里交活。
//! 坐标一律是页面自己的 PDF 用户空间（点，原点在左下），和缩放、渲染分辨率无关——摘录的 `source.rects` 存的就是它。

pub mod epub;
pub mod extract;
mod pdf;
mod queue;
mod select;
mod text;
mod thread;

pub use epub::{EpubBlock, EpubBook, EpubChapter, EpubToc};
pub use pdf::{library_file, Bitmap, OutlineItem, SearchHit, Tile};
pub use select::{hit, quote, rects, span};
pub use text::{Char, TextLayer};
pub use thread::{Client, Reader, Reply};

use std::{path::Path, sync::Arc};

/// 一本书 = 它的文件路径（调用方给什么就按什么认，同一本书各处要给同一个路径）。
pub type Book = Arc<Path>;

/// 队列的档，越靠前越先做（design/reading.md 第 7 节）。`Import` 是导入管线取字专用的最低一档：
/// 只在前三档都空时做，一次一页，做完一页就回头看有没有更急的。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    Visible,
    Prefetch,
    TextLayer,
    Import,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    /// 渲染页的 `tile` 那一块，这一块的长边约 `side` 像素（整页 = `Tile::WHOLE`，长边正好 `side`）。
    /// 尺寸分档由调用方定，和 kb-render 的位图缓存同一套 2 的幂。
    Render { side: u32, tile: Tile },
    /// 逐字的文字层。
    Text,
    /// 取文字第一步：文件的内容哈希和大小、修改时间（extract 模块）。不打开文档：已取过的文件到这一步就结束。
    Hash,
    /// 取文字第二步：数页（要打开文档，所以只对还没取过的文件做）。
    Pages,
    /// 取文字：这一页的文字和行框，扫描页走 OCR（extract 模块）。
    Extract(extract::Settings),
}

/// 一件要文档线程做的活。做完原样放在回信里，调用方靠它对上号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Want {
    pub book: Book,
    pub page: u32,
    pub job: Job,
    pub tier: Tier,
}
