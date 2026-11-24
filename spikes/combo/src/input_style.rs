//! 把 egui 输入框的默认外观全部去掉（方案 5.1 [input]）：透明底、无边框、
//! 光标用强调色、选区淡蓝、输入法拼音带下划线。字体换成和白板一样的微软雅黑。

use egui::{Color32, FontData, FontDefinitions, FontFamily, Stroke};

const INK: Color32 = Color32::from_rgb(0x1b, 0x1b, 0x1f);
const ACCENT: Color32 = Color32::from_rgb(0x3b, 0x6c, 0xf6);

pub fn apply(ctx: &egui::Context) {
    load_cjk_font(ctx);
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|s| {
        let v = &mut s.visuals;
        v.dark_mode = false;
        v.override_text_color = Some(INK);
        v.extreme_bg_color = Color32::TRANSPARENT;
        v.text_edit_bg_color = Some(Color32::TRANSPARENT);
        v.text_cursor.stroke = Stroke::new(1.5, ACCENT);
        v.selection.bg_fill = Color32::from_rgba_unmultiplied(0x3b, 0x6c, 0xf6, 0x33);
        v.selection.stroke = Stroke::new(1.0, INK);
        // Windows 上 egui 默认把拼音画成"像选区"的老样式，改成下划线（8.2 的检查项）。
        v.ime_composition.legacy_visuals = false;
        v.ime_composition.active_underline_stroke = Stroke::new(1.5, ACCENT);
        v.ime_composition.inactive_underline_stroke = Stroke::new(1.0, INK.gamma_multiply(0.5));
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.bg_stroke = Stroke::NONE;
            w.bg_fill = Color32::TRANSPARENT;
            w.weak_bg_fill = Color32::TRANSPARENT;
        }
        s.text_styles.iter_mut().for_each(|(_, f)| f.size = 14.0);
    });
}

/// egui 自带字体没有汉字，读系统的微软雅黑（ttc 第 1 号是 "Microsoft YaHei UI"）。
fn load_cjk_font(ctx: &egui::Context) {
    let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\msyh.ttc") else { return };
    let mut data = FontData::from_owned(bytes);
    data.index = 1;
    let mut defs = FontDefinitions::default();
    defs.font_data.insert("yahei".into(), data.into());
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        defs.families.entry(fam).or_default().insert(0, "yahei".into());
    }
    ctx.set_fonts(defs);
}
