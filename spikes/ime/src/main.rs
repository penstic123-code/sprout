//! 实验 8.2：在 8.1 的窗口里再盖一个输入框到白板卡片上，随平移缩放跟着卡片走。
//! 侧栏底部的多行输入框来自 8.1。两个输入框都用 egui-winit 默认的输入法处理，
//! 测的就是这条默认路径够不够用（不够再按方案退路自己接 winit 的 Ime 事件）。

use combo::{board::Board, camera::Camera};

/// 被编辑的那张卡片（第 2 行第 2 列，启动时就在视野里）。
const CARD: usize = 101;

fn main() {
    let mut text = String::from("中文输入法测试");
    let overlay = move |ctx: &egui::Context, cam: &Camera| {
        // 卡片的世界坐标 → 屏幕物理像素 → egui 的逻辑点。
        let r = cam.to_screen(Board::card_rect(CARD));
        let d = cam.dpr;
        let (x, y, w, h) = (r.x0 / d, r.y0 / d, r.width() / d, r.height() / d);
        let z = cam.zoom as f32;
        egui::Area::new(egui::Id::unique("card_editor"))
            .fixed_pos(egui::pos2(x as f32, y as f32))
            .constrain(false)
            .show(ctx, |ui| {
                // 白底圆角盖住卡片原来的字，看起来就是"卡片进入编辑状态"。
                egui::Frame::NONE
                    .fill(egui::Color32::WHITE)
                    .corner_radius(10.0 * z)
                    .stroke(egui::Stroke::new(1.5, egui::Color32::from_rgb(0x3b, 0x6c, 0xf6)))
                    .inner_margin(12.0 * z)
                    .show(ui, |ui| {
                        let edit = egui::TextEdit::multiline(&mut text)
                            .frame(egui::Frame::NONE)
                            .margin(egui::Margin::ZERO)
                            .font(egui::FontId::proportional(15.0 * z));
                        let inner = [(w as f32 - 24.0 * z).max(1.0), (h as f32 - 24.0 * z).max(1.0)];
                        ui.add_sized(inner, edit);
                    });
            });
    };
    // --auto n 只给开发自检用（跑 n 帧存截图退出），用户双击时没有参数。
    let args: Vec<String> = std::env::args().collect();
    let auto = args.iter().position(|a| a == "--auto").and_then(|i| args.get(i + 1)?.parse().ok());
    let shot = auto.map(|_| combo::readback::out_dir().join("8.2-selfcheck.png"));
    combo::run(combo::Options { auto, vsync: true, overlay: Some(Box::new(overlay)), shot });
}
