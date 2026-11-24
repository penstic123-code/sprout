//! 主题合并：用户层盖内置层、token 替换、色板引用、层顺序（区域 → 类型 → 实例 → 状态）。

use kb_theme::{EMBEDDED, Lod, Rgba, Shape, load::from_layers};

#[test]
fn user_layer_overrides_only_what_it_writes() {
    let user = r##"
        [tokens]
        r_card = 20
        [node.card]
        title = { size = 18 }
    "##;
    let t = from_layers(&[EMBEDDED, user]).unwrap();
    let s = t.look(Lod::Card, "idea", None, None, &[]).style;
    assert_eq!(s.radius, 20.0, "token 换了，引用它的字段跟着变");
    assert_eq!(s.title.size, 18.0);
    assert_eq!(s.title.weight, 600.0, "同一张表里没写的字段保留内置值");
}

#[test]
fn layers_apply_in_order_and_slots_follow_tint() {
    let t = from_layers(&[EMBEDDED]).unwrap();
    let region = t.parse_patch(r#"tint = "sage""#).unwrap();
    let inst = t.parse_patch(r#"radius = 2"#).unwrap();
    let s = t.look(Lod::Card, "idea", Some(&region), None, &[]).style;
    assert_eq!(s.fill, Rgba::parse("#E1E8DB").unwrap(), "@bg 取区域选的色板");
    let s = t.look(Lod::Card, "idea", Some(&region), Some(&inst), &["hover"]).style;
    assert_eq!(s.radius, 2.0, "实例盖区域");
    assert_eq!(s.lift, 3.0, "状态在最上面");
}

#[test]
fn skin_comes_from_kind_then_region_then_instance() {
    let t = from_layers(&[EMBEDDED]).unwrap();
    let pill = t.parse_patch(r#"skin = "pill""#).unwrap();
    let note = t.parse_patch(r#"skin = "note""#).unwrap();
    let typo = t.parse_patch(r#"skin = "nope""#).unwrap();
    assert_eq!(t.look(Lod::Card, "idea", None, None, &[]).skin.shape, Shape::Card, "功能的默认皮肤");
    assert_eq!(t.look(Lod::Card, "idea", Some(&pill), None, &[]).skin.shape, Shape::Pill, "区域换皮肤");
    assert_eq!(t.look(Lod::Card, "idea", Some(&pill), Some(&note), &[]).skin.shape, Shape::Note, "实例盖区域");
    let s = t.look(Lod::Card, "idea", Some(&pill), None, &[]).style;
    assert_eq!(s.size, [176.0, 40.0], "皮肤带来自己的尺寸");
    assert_eq!(t.look(Lod::Card, "idea", None, Some(&typo), &[]).skin.shape, Shape::Card, "写错的皮肤名退回默认");
}

#[test]
fn bad_files_are_rejected() {
    assert!(from_layers(&[EMBEDDED, "[node.card]\nradus = 3"]).is_err(), "拼错字段名要报错");
    assert!(from_layers(&[EMBEDDED, "[node.card]\nfill = \"#12\""]).is_err());
    assert!(from_layers(&[EMBEDDED, "[node.card]\nradius = \"$nope\""]).is_err());
    assert!(from_layers(&[EMBEDDED, "[kind.idea]\nskin = \"nope\""]).is_err(), "功能的默认皮肤必须存在");
}
