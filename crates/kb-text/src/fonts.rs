//! 程序自带的字体：编进程序，注册到 parley 的字体库里，主题里按名字（"PB Kai"）就能用。
//! 为什么自带：标题的手写感、正文的宋体不能指望用户电脑上装了什么字体（Windows 自带的中易宋体小字号发虚）；
//! 系统字体（雅黑）只按字补缺。族名：楷体 "PB Kai"（霞鹜文楷子集，Regular 400 + Medium 500，各一份真字重，不靠合成粗体），宋体 "PB Serif"（Regular 400 + SemiBold 600）；
//! 主题的字体列表里写在后面的会按字补缺（自带字体只裁了常用字，见 scripts/subset-font.py）。
//! 字体和许可证在 assets/fonts/，选型见 docs/design/visual-language.md。

use std::sync::{Arc, OnceLock};

use parley::{FontContext, fontique::Blob};

/// 楷体两档（Regular 400、Medium 500）：画字的字体库注册它们，egui 的输入框也装同两份（kb-app egui_layer.rs），打字时和画出来的是同一种字。
pub const KAI: [&[u8]; 2] = [include_bytes!("../../../assets/fonts/pb-kai.ttf"), include_bytes!("../../../assets/fonts/pb-kai-medium.ttf")];

const FONTS: &[&[u8]] = &[
    KAI[0],
    KAI[1],
    include_bytes!("../../../assets/fonts/pb-serif.otf"),
    include_bytes!("../../../assets/fonts/pb-serif-semibold.otf"),
];

/// 用户自己加的字体文件（设置 `[fonts] files`）。字体是整个程序的一项配置：kb-app 开窗前读好装一次，
/// 之后画字、量字、编辑建的每个字体上下文都注册同一批——不用每个持有者各自拿到字体列表（以前三处量字没拿到，量的和画的对不上）。
static USER: OnceLock<Vec<Blob<u8>>> = OnceLock::new();

/// 装上用户字体。只认第一次（开窗前调）；没调过就是只有自带和系统字体（基准、截图）。
pub fn install(files: Vec<Vec<u8>>) {
    let _ = USER.set(files.into_iter().map(|d| Blob::new(Arc::new(d))).collect());
}

/// 一个带自带字体和用户字体的字体上下文。画字、量字、编辑各有一个，注册的是同一批字体，量的和画的才一致。
pub fn context() -> FontContext {
    let mut fonts = FontContext::default();
    let own = FONTS.iter().map(|d| Blob::new(Arc::new(*d)));
    for blob in own.chain(USER.get().into_iter().flatten().cloned()) {
        fonts.collection.register_fonts(blob, None);
    }
    fonts
}
