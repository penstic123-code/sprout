//! 主题合并：用户层盖内置层、token 替换、色板引用、层顺序（区域 → 类型 → 实例 → 状态）。

use kb_theme::{EMBEDDED, Lod, Rgba, load::from_layers};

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
fn layers_apply_in_order_and_slots_follow_tint() {
    let t = from_layers(&[EMBEDDED]).unwrap();
    let region = t.parse_patch(r#"tint = "sage""#).unwrap();
    let inst = t.parse_patch(r#"radius = 2"#).unwrap();
    let paint = t.parse_patch(r#"fill = "@bg""#).unwrap();
    let s = t.look(Lod::Card, "idea", &[&region], Some(&paint), None, &[]).style;
    // 旧数据：色板旧名 sage 指回 green，旧格名 @bg 读作 @soft（源色 16% 进纸色）
    assert_eq!(s.fill, Rgba::parse("mix(oklch(0.76 0.14 150), #FDFCFA, 0.84)").unwrap(), "@bg 取区域那一家的淡底（调色盘涂的色纸）");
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
    let skin = |region: Option<&_>, inst| t.look(Lod::Card, "todo", &region.into_iter().collect::<Vec<_>>(), inst, None, &[]).skin as *const _;
    assert_eq!(skin(None, None), &t.skin["todo"] as *const _, "功能的默认皮肤");
    assert_eq!(skin(Some(&pill), None), &t.skin["pill"] as *const _, "区域换皮肤");
    assert_eq!(skin(Some(&pill), Some(&note)), &t.skin["sticky"] as *const _, "实例盖区域");
    let s = t.look(Lod::Card, "todo", &[&pill], None, None, &[]).style;
    assert_eq!(s.size, [170.0, 52.0], "皮肤带来自己的尺寸");
    assert_eq!(skin(None, Some(&typo)), &t.skin["todo"] as *const _, "写错的皮肤名退回功能的默认皮肤");
    let old = t.parse_patch(r#"skin = "badge""#).unwrap();
    assert_eq!(skin(None, Some(&old)), &t.skin["pill"] as *const _, "退役的旧皮肤名按 skin_alias 换");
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
