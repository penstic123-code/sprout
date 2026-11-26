//! PDF 取字：PDFium 的文字层按行切开；字太少（扫描页）就把这页画成位图交给 OCR，字框换回页面坐标（点）。

use kb_domain::extract::Page;

use super::{Ctx, Settings};
use crate::{text::TextLayer, Book, Tile};

pub(super) fn pages(cx: &mut Ctx, book: &Book) -> Result<u32, String> {
    Ok(cx.docs()?.sizes(book)?.len() as u32)
}

pub(super) fn page(cx: &mut Ctx, book: &Book, page: u32, s: &Settings) -> Result<Page, String> {
    let lines = lines(&cx.docs()?.text(book, page)?);
    let count: usize = lines.iter().map(|(t, _)| t.chars().filter(|c| !c.is_whitespace()).count()).sum();
    if count >= s.pdf_min_chars as usize {
        return Ok(Page::new(lines, "pdfium".into()));
    }
    let Some(max) = cx.ocr.max_side() else {
        // 没有 OCR 引擎就留下文字层里那几个字：整份文件照样存下，不在每次打开时为它重试
        return Ok(Page::new(lines, "pdfium".into()));
    };
    let docs = cx.docs()?;
    let [w, h] = docs.sizes(book)?[page as usize];
    let side = ((w.max(h) / 72.0 * s.ocr_dpi as f32) as u32).min(max);
    let image = docs.render(book, page, side, Tile::WHOLE)?;
    // 位图像素 → 点：位图原点在左上、y 向下，页面原点在左下、y 向上
    let k = w / image.width as f32;
    let mut out = cx.ocr.rgba(&image)?;
    for r in &mut out.lines {
        *r = [r[0] * k, h - (r[1] + r[3]) * k, r[2] * k, r[3] * k];
    }
    Ok(out)
}

/// 文字层按 PDFium 补的换行切成行，每行的框是它里面有宽高的字的并集；没有可见字的行不要。
fn lines(layer: &TextLayer) -> Vec<(String, [f32; 4])> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut rect: Option<[f32; 4]> = None;
    for c in layer.chars.iter().chain([&crate::Char { ch: '\n', rect: [0.0; 4] }]) {
        if c.ch == '\n' || c.ch == '\r' {
            if let Some(r) = rect.take()
                && !text.trim().is_empty()
            {
                out.push((std::mem::take(&mut text), r));
            }
            text.clear();
            continue;
        }
        text.push(c.ch);
        let r = c.rect;
        if r[2] > 0.0 && r[3] > 0.0 {
            rect = Some(match rect {
                None => r,
                Some(l) => union(l, r),
            });
        }
    }
    out
}

/// 两个 `[左, 下, 宽, 高]` 的并集。
pub(super) fn union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let (x0, y0) = (a[0].min(b[0]), a[1].min(b[1]));
    let (x1, y1) = ((a[0] + a[2]).max(b[0] + b[2]), (a[1] + a[3]).max(b[1] + b[3]));
    [x0, y0, x1 - x0, y1 - y0]
}
