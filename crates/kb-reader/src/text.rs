//! 一页的文字层：按阅读顺序排的逐字框。原生 PDF 由文档线程现取；扫描版没有字（chars 为空），
//! 将来用导入管线 OCR 出的字框造同一个类型（design/reading.md 第 5 节）。

/// 一个字和它的框 `[左, 下, 宽, 高]`（PDF 用户空间，点）。
/// PDFium 自己补出来的换行和空格也在里面（保住文字顺序和断行），它们的框宽高为 0，选字的命中测试跳过它们。
#[derive(Clone, Debug, PartialEq)]
pub struct Char {
    pub ch: char,
    pub rect: [f32; 4],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextLayer {
    pub chars: Vec<Char>,
}
