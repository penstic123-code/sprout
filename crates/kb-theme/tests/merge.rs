//! 主题合并：用户层盖内置层、token 替换、色板引用、层顺序（区域 → 类型 → 实例 → 状态）。

use kb_theme::{EMBEDDED, Lod, Rgba, STYLES, load::from_layers};

#[test]
fn user_layer_overrides_only_what_it_writes() {
    let user = r##"
        [tokens]
        r_paper = 20
        [node.card]
        title = { size = 18 }
    "##;
    let t = from_layers(&[EMBEDDED, user]).unwrap();
    let s = t.look(Lod::Card, "idea", &[], None, None, &[]).style;
    assert_eq!(s.radius, 20.0, "token 换了，引用它的字段跟着变");
    assert_eq!(s.title.size, 18.0);
    assert_eq!(s.title.weight, 400.0, "同一张表里没写的字段保留内置值");
}

#[test]
fn layers_apply_in_order_and_slots_follow_tint() {
    let t = from_layers(&[EMBEDDED]).unwrap();
    let region = t.parse_patch(r#"tint = "sage""#).unwrap();
    let inst = t.parse_patch(r#"radius = 2"#).unwrap();
    let s = t.look(Lod::Card, "idea", &[&region], None, None, &[]).style;
    assert_eq!(s.tag_dot.color, Rgba::parse("#2F6B52").unwrap(), "@line 取区域选的色板（元信息行的类别色点）");
    let s = t.look(Lod::Card, "idea", &[&region], Some(&inst), None, &["hover"]).style;
    assert_eq!(s.radius, 2.0, "实例盖区域");
    assert_eq!(s.lift, 1.0, "状态在最上面");
}

#[test]
fn skin_comes_from_kind_then_region_then_instance() {
    let t = from_layers(&[EMBEDDED]).unwrap();
    let pill = t.parse_patch(r#"skin = "pill""#).unwrap();
    let note = t.parse_patch(r#"skin = "sticky""#).unwrap();
    let typo = t.parse_patch(r#"skin = "nope""#).unwrap();
    let skin = |region: Option<&_>, inst| t.look(Lod::Card, "idea", &region.into_iter().collect::<Vec<_>>(), inst, None, &[]).skin as *const _;
    assert_eq!(skin(None, None), &t.skin["idea"] as *const _, "功能的默认皮肤");
    assert_eq!(skin(Some(&pill), None), &t.skin["pill"] as *const _, "区域换皮肤");
    assert_eq!(skin(Some(&pill), Some(&note)), &t.skin["sticky"] as *const _, "实例盖区域");
    let s = t.look(Lod::Card, "idea", &[&pill], None, None, &[]).style;
    assert_eq!(s.size, [170.0, 52.0], "皮肤带来自己的尺寸");
    assert_eq!(skin(None, Some(&typo)), &t.skin["idea"] as *const _, "写错的皮肤名退回功能的默认皮肤");
    let old = t.parse_patch(r#"skin = "badge""#).unwrap();
    assert_eq!(skin(None, Some(&old)), &t.skin["pill"] as *const _, "退役的旧皮肤名按 skin_alias 换");
}

#[test]
fn every_style_loads() {
    for (name, text) in STYLES {
        assert!(from_layers(&[EMBEDDED, text]).is_ok(), "{name}");
    }
}

#[test]
fn bad_files_are_rejected() {
    assert!(from_layers(&[EMBEDDED, "[node.card]\nradus = 3"]).is_err(), "拼错字段名要报错");
    assert!(from_layers(&[EMBEDDED, "[node.card]\nfill = \"#12\""]).is_err());
    assert!(from_layers(&[EMBEDDED, "[node.card]\nradius = \"$nope\""]).is_err());
    assert!(from_layers(&[EMBEDDED, "[kind.idea]\nskin = \"nope\""]).is_err(), "功能的默认皮肤必须存在");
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
