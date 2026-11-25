# 已退役的皮肤和风格

不被程序和实验室读取，只留档。规则见 `docs/design/visual-language.md`「形式和皮肤」「风格」。

- `skins.toml`：退役的 8 个皮肤（circle、badge、index、ticket、folder、bookmark、bubble、polaroid）的主题段。找回方法写在文件头。
- `styles/`：chalk、kraft、riso、plain、bauhaus、blueprint、ink 的风格文件（每份只写和 default 不同的部分）。要用就在 `kb-theme/src/load.rs` 加回 `STYLES` 和按风格名盖层的 `load_styled`（提交 `e2e52ef` 里有），再接上 `kb-app --style`。bauhaus、blueprint、ink 2026-11-25 退役；blueprint 缺 ui_side、ui_bubble、card2、ink3、ink4、paper_edge、blue 这几个 token，放回前要补。chalk 的粉笔灰底纹已删，要从 `fa0c4c1` 取回 `TextureKind::Chalk`（kb-theme）、`Tile::Chalk`（kb-scene draw.rs、paper.rs，kb-render tiles.rs）和 `lab/paper.js` 的 chalk 分支。
- 装饰绘制代码已从 `kb-scene/src/skins/` 和 `lab/skins/` 删除，从提交 `fa0c4c1`（退役前一刻）取回：
  `crates/kb-scene/src/skins/{frame,perforation,ribbon,ring,rules,tab,tail}.rs`，
  `lab/skins/{frame,perforation,ribbon,ring,rules,tab,tail}.js`；
  再在 `kb_theme::Decor`（`crates/kb-theme/src/theme.rs`）、`skins/mod.rs`、`lab/skins/index.js` 各加回一项。
