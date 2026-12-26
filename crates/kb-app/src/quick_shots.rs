//! 全局独立置顶速记小窗的离屏截图（`kb-app --fake --shots quick <目录>`）：
//! 空白初始态（待打字提示 + 光标）、已输入标题与正文 + 粘贴图片附件小片、展开左下角目标白板菜单、以及深色桌面风格。
//! 输入区和真实速记共用 egui 编辑框，按窗口的像素比绘制。

use std::{path::PathBuf, sync::Arc};

use kb_domain::Snapshot;
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::Input;

use crate::{
    paper_shots,
    quick_memo::{QuickDest, QuickState},
    shots::{Env, Shooter},
};

pub fn run(c: &Env) {
    let snap = Arc::new(paper_shots::snapshot());
    let mut s = Shooter::new(&snap, c.dir);
    let warm: Theme = c.files.load().expect("主题有错");
    let dark: Theme = c.files.with_style("dark").load().expect("深色主题有错");

    for dpr in [1.0_f64, 1.25_f64, 1.5_f64] {
        let [lw, lh] = warm.ui_style("quick_memo", &[]).size;
        let (pw, ph) = ((f64::from(lw) * dpr).round() as u32, (f64::from(lh) * dpr).round() as u32);
        let tag = format!("{pw}x{ph}");

        // 1. 刚呼出的空态：提示字 + 光标 +「保存」置灰
        let mut empty = QuickState::default();
        shoot(&mut s, &warm, &snap, [pw, ph], dpr as f32, &mut empty, false, &format!("{tag}-empty"));

        // 2. 已打入首行标题 + 多行正文 + 粘贴了一张截图与一份文档
        let mut filled = QuickState::default();
        filled.text = "读《置身事内》第三章的想法\n地方政府融资平台与土地财政的耦合关系，今晚睡前整理进读书白板。".into();
        filled.files = vec![PathBuf::from("粘贴 2026-12-14 2130.png"), PathBuf::from("第三章摘录.pdf")];
        shoot(&mut s, &warm, &snap, [pw, ph], dpr as f32, &mut filled, false, &format!("{tag}-typed-media"));

        // 3. 左下角切换落点菜单展开（收集盒 / 主地图 / 子白板）
        let mut menu_open = QuickState::default();
        menu_open.text = "读书笔记\n用自己的话讲一遍，\n记下还没想明白的地方。\n\n今晚回去继续读第三章，先整理这周收集的几条摘录。\n把有疑问的段落留给明天的读书会。\n最后再整理到白板。".into();
        menu_open.dest = QuickDest::Main;
        shoot(&mut s, &warm, &snap, [pw, ph], dpr as f32, &mut menu_open, true, &format!("{tag}-dest-menu"));
    }

    let min = warm.ui_style("quick_memo_min", &[]).size.map(|v| v as u32);
    let mut many = QuickState::default();
    many.text = "今天的课件\n第三章的图例要重新看一遍。".into();
    many.files = (1..=6).map(|i| PathBuf::from(format!("第三章插图 {i}.png"))).collect();
    shoot(&mut s, &warm, &snap, min, 1.0, &mut many, false, "380x220-many");
    many.hover_files.push(PathBuf::from("笔记.pdf"));
    shoot(&mut s, &warm, &snap, min, 1.0, &mut many, false, "380x220-drop");

    // 4. 深色风格下的象牙纸面效果
    let [lw, lh] = dark.ui_style("quick_memo", &[]).size;
    let mut dark_state = QuickState::default();
    dark_state.text = "深夜灵光一闪\n不用切出正在看的全屏视频，按一下热键记完就走。".into();
    dark_state.files = vec![PathBuf::from("粘贴 2026-12-14 2345.png")];
    shoot(&mut s, &dark, &snap, [lw as u32, lh as u32], 1.0, &mut dark_state, false, "500x300-dark");
}

#[allow(clippy::too_many_arguments)]
fn shoot(s: &mut Shooter, theme: &Theme, snap: &Arc<Snapshot>, [pw, ph]: [u32; 2], dpr: f32, st: &mut QuickState, open_menu: bool, name: &str) {
    let win = [pw as f32, ph as f32];
    let input = Input::default();
    let _ = st.frame(theme, snap, &input, win, dpr, 0.0, true);
    let qf = if open_menu {
        let qs = theme.ui_style("quick_memo", &[]);
        let pad = qs.padding * dpr;
        let foot_h = qs.lift * dpr;
        let btn_h = theme.ui_style("button", &[]).size[1] * dpr;
        let by = win[1] - foot_h + (foot_h - btn_h) * 0.5;
        let btn: Rect = [pad, by, pad + 120.0 * dpr, by + btn_h];
        st.open_dest_menu(snap, btn, dpr);
        st.frame(theme, snap, &input, win, dpr, 0.0, true)
    } else {
        // 第二帧让状态与尺寸稳定
        st.frame(theme, snap, &input, win, dpr, 1.0, true)
    };

    let mut editor = crate::egui_layer::offscreen([pw, ph], dpr, |ctx| st.show_editor(ctx, qf.text_rect, theme, dpr));
    qf.clip_editor(&mut editor);
    s.save_input(name, &qf.out.list, [pw, ph], editor);
}
