//! 主题合并：用户层盖内置层、token 替换；token 成环报错不崩。

use kb_theme::{EMBEDDED, Lod, load::from_layers};

#[test]
fn user_layer_overrides_only_what_it_writes() {
    let user = r##"
        [tokens]
        r_card = 20
        [node.card]
        title = { size = 18 }
    "##;
    let t = from_layers(&[EMBEDDED, user]).unwrap();
    let s = t.look(Lod::Card, "concept", &[], None, None, &[]).style;
    assert_eq!(s.radius, 20.0, "token 换了，引用它的字段跟着变");
    assert_eq!(s.title.size, 18.0);
    assert_eq!(s.title.weight, 500.0, "同一张表里没写的字段保留内置值");
}

#[test]
fn token_cycle_is_an_error_not_a_crash() {
    let user = r##"
        [tokens]
        a = "$b"
        b = "$a"
        [node.card]
        radius = "$a"
    "##;
    let e = from_layers(&[EMBEDDED, user]).err().expect("成环要报错");
    assert!(e.contains("a → b → a"), "{e}");
}

/// P0-6 & P1-7：卡面（plain / sticky）不能压掉用户显式指定的标题装饰（heading），且所有选中态按钮均为 elev = flat。
#[test]
fn face_does_not_override_explicit_heading_and_selected_buttons_are_flat() {
    let t = kb_theme::load(&[]).unwrap();

    // plain 卡面 + 显式 heading = "none" → 无荧光笔；plain 卡面 + 显式 heading = "mark" → 有荧光笔。
    let p_none = t.parse_patch("face = \"plain\"\nheading = \"none\"").unwrap();
    let s_none = t.look(Lod::Card, "note", &[], Some(&p_none), None, &[]).style;
    assert_eq!(s_none.hl.mark.0[3], 0.0, "plain + heading=none 不应强加荧光笔");

    let p_mark = t.parse_patch("face = \"plain\"\nheading = \"mark\"").unwrap();
    let s_mark = t.look(Lod::Card, "note", &[], Some(&p_mark), None, &[]).style;
    assert!(s_mark.hl.mark.0[3] > 0.0, "plain + heading=mark 应显示荧光笔");

    // sticky 卡面 + 显式 heading = "line" → 下划线生效（不被 sticky 压掉）。
    let p_sticky = t.parse_patch("face = \"sticky\"\nheading = \"line\"").unwrap();
    let s_sticky = t.look(Lod::Card, "note", &[], Some(&p_sticky), None, &[]).style;
    assert!(s_sticky.hl.line > 0.0, "sticky + 显式 heading=line 必须生效");

    // 浮条与工具条选中态均为 flat（不叠重阴影）。
    for part in ["float_btn_selected", "float_cap_selected", "toolbar_tool_selected", "toolbar_glyph_selected"] {
        let st = t.ui_style(part, &[]);
        assert_eq!(st.shadow.blur, 0.0, "{part} 选中态应为 elev=flat 无重影");
    }
}
