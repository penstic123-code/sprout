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
