# knowledge-engine 代码质量审查（只读，2026-12-01）

范围：全工作区。方法：5 个只读子审查（壳层、编辑/文字、次级页面、kb-ui/kb-scene/kb-theme、后端），我抽查复核了标 ✔ 的条目。路径相对 `crates/`。行号是当日的，可能偏几行（另有 agent 同时在改）。
伤害：H 高 / M 中 / L 低。

---

## 1. 真 bug

### H
- ✔ **pending 计数下溢**：`kb-app/src/ops.rs:810` `forget_turn` 自己往 `back` 通道发 `Request::TurnGone`，worker 回 `Reply::AiChanged(None)`（ops.rs:467）；`window.rs:203-204` 对每个 `Applied` 都 `pending -= 1`，只放过 `Sessions/Transfer`。撤销 AI 一轮时 dev 下溢 panic，release 回绕成 usize::MAX，之后 `Changed::Data` 永远被忽略、`gesture.settled()`（board_page.rs:819）永不触发，拖拽预览偏移留在屏上。根治：自发请求的回复用单独变体（`Reply::Push(..)`）不计 pending。
- **回复只送当前页，切页不通知白板**：`window.rs:326-331` 非聊天回复只给 `self.pages[self.page]`；切到"我"只调 `MePage::open`（window.rs:365-382）。按 N 新建后立刻点"我"→ `Created` 丢失 → 空卡永留；卡内编辑不 flush、自动保存停。根治：回复带来源页标记（或广播），`Page` trait 加 `leave()`。
- ✔ **写入版本冲突静默丢失**：`kb-command/src/lib.rs:143-168` `exec` 用规划时的 `snap.rev` 作 `expected_rev`，`kb-store/src/core.rs:330` 冲突就拒，没人重试（全仓只 lib.rs:48 一行注释提到 Conflict）。AI 会话、导入、整理、外部改动扫描并发写时，用户的拖拽/改样式会失败，只 `eprintln`（ops.rs:696）。根治：调用方没钉 rev 时 `exec` 在 Conflict 上重新 plan（plan 是快照的纯函数），上限 3 次。
- **卡内编辑整段覆盖**：`kb-app/src/edit.rs:36-58` 用整篇 `Request::Patch`；页面编辑走 `rewrite::splice`（ops.rs:778-785）。编辑框开着时 AI 改了正文，保存会用旧缓冲覆盖。同一份正文两条冲突规则。根治：卡内编辑也发 `Rewrite{range, old, new}`。

### M
- ✔ **Shift+点未选中的卡加不进选择**：`kb-app/src/interact.rs:247-251` 按下时 shift 不插入，`:374-376` 松开 shift 且未移动就 `remove`。Shift+拖未选卡会拖走旧选择而不带它。
- ✔ **`--style dark` 被当成知识库文件夹**：`kb-app/src/main.rs:164-172` `folder_arg` 的带值参数表漏了 `--style`（main.rs:185 读它），会在当前目录建名为 `dark` 的库。根治：一张参数表（名字+元数）。
- **一次 Esc 被处理两次**：`ui_input.rs:39-48` 把 Esc 推给 kb-ui（menu.rs:30 等自关），同一键又到 `board_page.rs:329` `nav::escape`。下拉开着时一按 Esc 既关下拉又 `spot.back`。
- **撤销/重做/回退中途失败丢历史**：`ops.rs:796-831` undo 整组弹出后 `take_while`，失败点之后的丢弃；redo `map_while` 同；revert 即使部分失败也删组。
- **成组撤销只在 kb-app 内存**：`ops.rs:346-385` History；一次 AI 轮/输入/导入撤销 = N 个事务、N 次快照、N 次 `conflicts_after`（op_log.rs:123-139 每次全量解析后续操作）。不原子、重启即失、CLI/MCP 不能成组撤销。
- **外部改动可被覆盖**：`kb-store/src/core/write.rs:45-55` 写文件前不比对磁盘内容与库里记的 hash；外部改动扫描要静默 200ms（vault.rs:51 QUIET），连续打字写回会一直推迟扫描。
- **batch 把任何 `"$N"` 字符串当步骤引用**：`kb-command/src/commands/batch.rs:28-38`。标题/正文正好是 `$100` 的卡会被换成 id 或报错。根治：只替换 schema 标了 ID_MARK 的字段。
- **两套双链解析规则**：`kb-domain/src/snapshot.rs:128-135` 只按标题精确匹配，注释却说"和 kb-store 一样"；`kb-store/src/names.rs:81` 先文件名再标题。批量预览/`nest::follow` 与提交后结果不同；且每个链接线性扫全部节点。
- **`makes_cycle` 每次克隆整个快照**：`kb-command/src/notes.rs:43-47`，`nest.rs:144` 每个换父实例调一次，大库拖 50 卡进框 = 50 次克隆，命令线程热路径。
- **启动重建白板**：`kb-app/src/restore.rs:12-31` 摆所有节点（含已删、系统页、卡包、地图）、批量失败 `panic!`、用内置主题间距；是领域逻辑。
- **第二个实例启动直接 panic**：`kb-app/src/vault.rs:18` `claim(..).unwrap_or_else(panic!)`。
- **后台失败用户看不到**：ops.rs 466/478/502/568/575 只 `eprintln`；Say 失败仍回 Done。
- **页面编辑器**：
  - `page_keys.rs:42-60` 忽略 `ImeEvent::Disabled`，`Field.compose` 残留 → 自动保存被挡（page_typing.rs:230/249）直到会话结束，半截拼音留在块里。
  - `page_typing.rs:132-136` 会话结束后最后一次 Rewrite 失败，正文静默丢失。
  - `page_edit.rs:829-845` 标题开头按 Enter：标题文字被挪进新段落（降级）；待办勾选态留在空的那条。
  - `page_edit.rs:736-777` 代码块开头退格把整段代码并入上一段（丢格式）；图片后一段开头退格一键删图。
- **阅读页在界面线程编码 PNG**：`read_page/mod.rs:205-212` 在 `poll()`（frame 里）`write_to(Png)`，大截图卡帧，违反"不卡顿"。
- **"我"页颜色不随主题**：`me_page.rs:48` + `me_data.rs:52` 颜色在收到 Stats 时算死，`Event::Theme => {}`。
- **闪卡两份 Decks 类型/来源**：`recall_page/dialogs.rs:159-170` 直接读快照 `kb_domain::deck::Decks`，页其余部分用命令回复 `recall_page::Decks`（data.rs:61）。
- **悬停卡命中顺序与绘制相反**：`kb-scene/src/board.rs:522-530` 先把悬停卡挪到末尾，`hit.rs:151-159` 再把选中卡挪到其后；画的是悬停在上，点到的是选中卡。"谁在上"写在三处（cards.rs 选层、board.rs、hit.rs）。
- **组件命中含右下边，其它不含**：`kb-scene/src/components/mod.rs:102` `<=`，`draw::contains`（draw.rs:16）半开；同类内含拷贝 photo.rs:21、edges.rs:349、edge_hit.rs:65。
- **未知 spring 名 panic**：`kb-theme/src/theme.rs:555-557` 直接索引；`transition()` 有回退（theme.rs:1104）。

### L
- `chat/mod.rs:334-337` `unqueue` 用排队文本覆盖用户新打的草稿。
- `page_keys.rs:48-51` 空选择 Copy/Cut 清空系统剪贴板。
- `page_edit.rs:599-605,951` 空范围的 Delete/Cut 也标脏，未改的块被重序列化。
- `board_page.rs:323` + `page_keys.rs:47` 页面编辑里 Ctrl+V 图片和文字各贴一份。
- `page_ink.rs:200-218` 正在编辑的块笔迹锚点用含显露符号的文字偏移，打字时笔迹横移。
- `page_typing.rs:139-151` `forget()` 不清旧笔记的热点/待处理媒体；`page_view.rs:261-264` 笔记删除后仍提交 Rewrite。
- `board_bar.rs:47-53` 提示条在绘制时过期但不排唤醒，空闲时 12s 后仍挂着。
- `organize_timer.rs:62` 先 `mark_run` 后跑，失败当天不重试。
- `ops.rs:487` Act 结果按名字广播给 7 个覆盖层；`user_page` 用哨兵 tag、recall 用 next_tag、readings 无 tag。
- `ops.rs:514` `unreachable!(SetMapView)`；`ops.rs:551-572` 先拷文件后执行命令，失败留孤儿文件。
- `ops.rs:263` 启动 settle 进了用户撤销栈（应走 `run`）。
- `kb-store/src/core.rs:567-570` `write_atomic` rename 前不 `sync_all`。
- `kb-import/src/chat.rs:95` `Duration::from_secs_f64` 对负数/NaN panic；`kb-command/src/view_window.rs:35` `expect` 日期格式。
- `kb-command/src/commands/batch.rs:41-55` `fold` O(n²)。
- `kb-bridge/src/pipe.rs:81-87` 帧长无上限、无读超时。
- kb-scene 日期串切片 panic：calendar.rs:172、month.rs:103/105、timeline.rs:105（`c.now[..10]` 等）。
- `fit.rs:19` aspect=0 除零（drop_in.rs:34 宽 0 图片可达）；`edge_hit.rs:59/66` 空路径；`theme.rs:1060` 预设递归无环检测；`shelf.rs:139` `spines` 为空时取模 panic。
- `kb-motion/src/spring.rs:39` dt 不封顶，各调用方各自 clamp（camera.rs:191 0.05、play_view.rs:238 0.1、focus_view.rs:390）。
- `canvas.rs:27-32` `size_of` 忽略实例样式覆盖。
- `vault.rs:62` `let _ = put_extract(..)` 吞错。
- 文档错：`docs/ownership.md §2.6` 说 edge_index 只写不读——实际 `kb-store/src/index.rs:20-31` `linkers` 读、`core.rs:502` `relink` 用。改文档，别删表。

---

## 2. 重复 / 分散实现（每簇给"唯一形状"）

按伤害排序。

### D1 [H] Esc / 返回 —— 十几个主人
站点：`nav.rs:12-198` BackStack + `go_back`（Alt+Left board_page.rs:349、面包屑 intents.rs:157）；`Overlay::back`（board_page.rs:294）；`nav::escape`（nav.rs:427-450）；focus_view.escape（自带历史）；play_view.escape/up；spot.back ×2（nav.rs:438、intents.rs:194）；float.back、float_windows.esc（float_window.rs:427）；page_shell::back；Esc 读取点 board_page.rs:283/294/311/329、ui_input.rs:45、kb-ui 部件、egui_layer.rs:164、page_keys.rs:74/106、search_overlay.rs:195、tree_popup.rs:357、recall dialogs.rs:110/261、book.rs:324 + 1114（同页两个）、tray.rs:181。各页最后一步不一致：board_list 离开到白板（mod.rs:247）、recall 上一级（1079）、inbox/settings 不离开（288/170）、read 合书（365）。"有模态打开"手写三份且不一致：board_page.rs:413（滚轮）、:1192（egui）、nav.rs:429-433（Esc）。返回按钮 6 种画法：inbox icon_button、recall_plus、"← 未分类" 82*d、round_button（study/book）、tray 文字胶囊 56*d、crumbs "← 返回"。

**唯一形状**：
- 键只有一个消费者：kb-ui 返回 `consumed_esc`，壳层只在没被消费时继续。
- `escape.rs` 一条顺序：文字框 → 最上层弹层（每页一个 `Vec<Popup>` 栈）→ 页内一级 → 页级"返回上一页"（全局 BackStack，记来源页）。所有页最后一步相同。
- "有模态打开"只由弹层栈回答，三处手写清单删掉。
- 一个 `page_head::back(ui, rect)` 画返回钮（round_button 样式），面包屑可点。

### D2 [H] 文字输入 —— 两套引擎 + 五个同构单行编辑
A：`kb_text::Field`（page_edit::Session、page_keys、page_typing；focus_view 共用）。B：egui `TextEdit` 14 处：edit.rs:104/116、note_edit.rs:40、name_edit.rs:39、sheet_edit.rs:61、chat/input.rs:23、search_overlay.rs:198、tree_popup.rs:371、plan_page/edit.rs:85、book.rs:1082/1105、recall dialogs.rs:104/257、study.rs:563、settings_page/mod.rs:278。差异：光标闪烁、选区色/IME 框、剪贴板、冲突规则（splice vs 整段 Patch）、撤销分组。五个同构 `{was, text, fresh}+changed()+show()` 结构：NoteEdit、NameEdit、SheetEdit、plan_page/edit、设置密钥框。Enter/Esc 手写：recall dialogs.rs:108-110/261、book.rs:1097/1110/1114、study.rs:568（其余用 `egui_layer::ending`）。`egui_wants_keyboard_input` 守卫在 board_page.rs:269-327 重复 5 次。`ESC_SAVES = true` 常量让所有 Cancel 分支成死代码。

**唯一形状**：
- 短期：egui_layer 里一个 `LineEdit {was, text, fresh}`，`show(ctx, slot, rect) -> Outcome{Commit, Cancel, Typing}`，Enter/Esc 一律 `ending`；调用方只负责"映射成 Request"。删 `ESC_SAVES`。
- 正文类保存一律 `Rewrite{range, old, new}`（splice）。
- 长期：多行（卡正文、聊天草稿）迁到 `kb_text::Field`，光标/IME/闪烁/撤销只有一份。

### D3 [H] 命中测试 —— 多种形状、两种边界规则
`draw::contains`（半开）vs 含边拷贝（components/mod.rs:102、photo.rs:21、edges.rs:349、edge_hit.rs:65、hit.rs:90/100 内联 overlaps）；kb-app 手写：search_overlay.rs:161、canvas.rs:486、float_bar/mod.rs:309、study.rs:379、settings_page/mod.rs:184。三种命中记录：组件 `(Rect, Hit)`、卡脚 `FootHits`、页面 6 个 `Cell<Option<Rect>>`（page/mod.rs:201-232，可见性判断复制 5 次 457-490）+ page_typing 6 个热点 Vec（有硬编码优先级，seek 计算重复 284/330）。白板内顺序不一：interact.rs:210 与 canvas.rs:519 名字先于卡，canvas.rs:353-358 卡先于名字，board_cursor（board_page.rs:557-581）又一套。`ui.top(p)==BASE` 重复 board_page.rs:265/822、canvas.rs:487；托盘落点悬停算两次（board_page.rs:999-1004、canvas.rs:281-286）。

**唯一形状**：
- 几何：`kb-scene/draw.rs` 一套 `contains/overlaps/inset/intersect/norm/centre`（半开），kb-ui `geom` 只重导出（顺带去掉 `center`/`centre`、`grow`/`inset` 双名）。
- 记录：一个 `Vec<(Rect, Hit)>`，画的同一遍写入；页面 Cells、FootHits、page_typing 热点都变成 `Hit` 变体（`Fold(i)/Check(i)/PhotoDel(i)/Seek(i)/More/Link`）。
- 顺序：一个 `order(hovered, selected, dragging) -> Layer`，cards.rs 选层和 `hit::Index::new` 都读它；白板一个 `pick(p) -> Target` 给 interact/canvas/cursor 共用。

### D4 [M] 菜单 / 弹层
`kb-ui/widgets/menu.rs`（无 pop 淡入、不翻转不夹紧，与 pop.rs:1"唯一"说法矛盾）；`kb-app/pop_menu.rs`（有 place 规则，约 24 处用）；`toolbar.rs:256-268` 第三种手摆菜单；board_list/view.rs:107、tree_popup.rs:250 自摆 POPUP 层；book.rs:888-899 调色条手摆；recall dialogs.rs:47/~190 自带模态和外点关闭（81/225）；board_list/view.rs:266 外点关闭；page_typing.rs:430-436 `[[` 菜单自画。下拉触发器三份：menu.rs:11-17、tree_row.rs:66-76 `drop_button`、drop_title.rs。关闭路径：canvas.rs:113-116、board_page.rs:400-404 `crumbs.eat`、board_page.rs:703-714 切页只关 menu/toolbar（漏 crumbs、edge_tags、pickers、tray）。

**唯一形状**：kb-ui 一个 `menu`（建在 `pop()` 上，用 `pop_menu::place` 的翻转夹紧）+ 一个 `drop_trigger(label, open)` + 一个 `modal.rs`（底纱、居中、确定/取消、外点=取消）。所有弹层登记到 D1 的弹层栈，切页/外点/Esc 统一关。

### D5 [M] 白板读写规则在 kb-app（CLI/MCP/AI 用不到）
`canvas.rs:447-480` 手拼 `update_sheet`（硬编码"新表格/列 1-3"）/`update_portal` JSON；`sheet_edit.rs:35/44`（"新列"）；`board_act.rs:96-122` 锁/留白/置底批量；`ops.rs:557-563` 封面分支；`ops.rs:745-770` 力导排布与 `restore.rs:20-30` 重复；`ops.rs:835-846` "空新卡"规则；`board_steps.rs` 整个文件（frame_steps/create/gather_steps/attach_steps；`gather_steps` 166-179 又抄一遍 `spot_args/move_args`，根规则不同 `"parent":"root"`）；`edit.rs:40` 自由文字标题规则；`user_page/mod.rs:199-216` 模板网格计算；recall `TimeRange::keeps`（mod.rs:97-115）和"未分类"兜底（429-445，硬编码 "sun"）；`float_window.rs:1054-1086` 演示板判定被 read_page 引用。

**唯一形状**：这些都是 kb-command 的具名命令（`arrange`、`new_sheet`、`frame_from_selection`、`attach_files`、`gather`…），kb-app 只发意图；共用的读规则（演示板、默认板）放 kb-domain。

### D6 [M] 日期 / "今天"
kb-app：views.rs:48/130-139、board_page.rs:945 内联 unix、nav.rs:79 `unix_now`、inbox data.rs:230/264、inbox mod.rs:755-763、inbox card.rs:230、tray.rs:121、user_page mod.rs:730、recall mod.rs:101-109、me_data.rs:47/87-91、chat/model.rs:136-138。用词不一："昨晚" vs "昨天"、`%m.%d` vs "月日"、"一…日" vs "周一…"。kb-domain node.rs:49-75 手写历法 vs chrono。kb-scene：calendar.rs、month.rs、timeline.rs 各自算今天索引、各画"今天"药丸（244/124/106）和当前时间线（270/123）。

**唯一形状**：
- kb-app 一个 `dates.rs`：`relative_day(ts, now)`、`md(d)`、`weekday(d)`、`local_midnight(now)`，用词放主题/设置，"刚才/今天"只用于当天。时钟只从 `kb_command::clock` 来。
- kb-scene 一个 `view::parts::today(c) -> Option<usize>` + `paint_today` + `paint_now`。

### D7 [M] 文字测量 —— 五条路
kb-scene/measure.rs 按字表估宽（约 25 文件用）；kb-ui/state.rs:16 自带 `kb_text::Measurer`（与 kb-ui/measure.rs:1 说法矛盾）；`kb_ui::Measure` trait（kb-app 注入）；`page::Wrap`；capsule.rs:4 按字数估。取整三种（button.rs:47、chips.rs:103、tag.rs:45）。图标+文字钮手算宽 3 处（board_page.rs:1048、focus_view.rs:434-436、float_window.rs:677）。后果：同一张卡在白板和页面/聊天里换行不同。

**唯一形状**：一个 `Measure` trait（宽 + 换行），实现者 `kb_text::Measurer`；kb-scene 的估算降级为同 trait 的快速实现；一个 `labelled_width(text, icon)` 给图标+文字钮。

### D8 [M] 卡片尺寸 / 外观
`kb-command/commands/draw.rs:17` `CARD=[220,130]` vs 设置 `space.slot` + `Spaces::size`；`canvas.rs:30` size_of、board_list/view.rs:22-26、attach_files.rs:48（kind 写死 note）、drop_in.rs:34-36、edit.rs:43、canvas.rs:379；`slots.rs:206` 图片比例 0.62；`page/doc.rs:85-100` 自己重算卡外观（每次 `Tree::new`），树色规则与 `space.rs:419-431` 重复。

**唯一形状**：尺寸只问 `kb_layout::space::Spaces::size`（含样式覆盖）；外观只走 `Basis/looks.rs`；一个 `tree_tint(theme, role)`。

### D9 [M] 选择状态
31 处写入（canvas 14、nav 10、board_page 3、board_act 2、intents 2），反复 `selected_edge = None; selected.clear()`；选择的副本：`float_bar::Sel`、menu 目标、`cx.chat.set_board`。
**唯一形状**：`Selection` 类型（cards/edge 互斥），方法 `set/add/toggle/clear`，副本改成每帧派生。

### D10 [M] "是不是框/地图"、默认板、按标题查
- 是否框 4 种定义：`board.is_frame`、`frame.is_some()`（canvas.rs:195）、`is_board || has children`（nav.rs:56、board_act.rs:144、search.rs:200）、只看 children（board_act.rs:86，空白板被当卡播）。是否地图 `map_of(..)==Some(h)` 3 处（nav.rs:90/119/446）。
- 默认板 `"main"` 硬编码 ~8 处（board_steps.rs:68/96/139、attach_files.rs:60、board_page.rs:1091、board_picker.rs:116/154/166），设置里明明有 `default_board`。
- 收集盒按显示名识别：search.rs:123、inbox mod.rs:308/383 写死 "收集盒"，page.rs:140 有 `INBOX` 常量。
- 按标题线性查 5 处：notes.rs:16、snapshot.rs:130、kb-import pipeline.rs:408、chat/model.rs:118、float_window.rs:225；kb-store 已有索引。整理会话按标题找 3 处。
**唯一形状**：kb-domain 谓词 `is_frame(snap, id)` / `is_map(snap, id)`；`Snapshot::by_title()` 索引 + `link::resolve`；默认板只从设置读；收集盒按 id/kind 识别。

### D11 [M] 浮窗打开白板 3 套决策树
board_page.rs:771-786（`Opens::Demo`）、intents.rs:222-229（`Intent::Demo`）、board_act.rs:146-151；"白板"兜底标题抄两份。**唯一形状**：`float_window::open_target(snap, id)` 一个函数。

### D12 [M] 页内小构件（次级页面复制最多的）
- 拖拽阈值+吞点击 6 份：recall mod.rs:138（5.0*d）、board_list view.rs:128（借用 `band`）、tray.rs:393（借用 `padding`）、user_page mod.rs:393、study.rs:482、book.rs:566/579/626。→ `press::Press{from, moved}`，阈值统一 `theme.edit.slop`。
- 网格 `cols=floor((w+gap)/(cell+gap))` 7 份：recall place.rs:84、mover_tiles.rs:49、board_list place.rs:63、float_bar panel.rs:26（最干净）、me_page.rs:213、ink_pop.rs:162、floats.rs:32。→ `kb_ui::geom::grid`。
- 手写滚动 6 份：book.rs:222/487、user_page mod.rs:98/286、settings mod.rs:116/186、tray.rs:77/363（横向）、float_window.rs:79/451；book.rs:845/858 同 id 两次。→ 全用 `ui.scroll`，加横向变体。
- 手搭分段/筛选条：tray.rs:283-292、recall mod.rs:713-724。→ `ui.segmented`。
- 空状态 4 种画法（recall mod.rs:594、grid.rs:136、floats.rs:76、dialogs.rs:209）。→ `ui.empty(rect, text)`。
- 稳定哈希/亮度：inbox card.rs:243 splitmix、floats.rs:156 与 study_data.rs:109 重写 FNV（kb_domain::relation::fnv64 已有）、shelf.rs:45、shelf.rs:67 亮度 0.55。→ `fnv64` + `unit(h,k)`；`light()` 进 kb_theme。
- 区域/卡包颜色：inbox mod.rs:199、me_data.rs:52（冻结）、views.rs:154、recall grid.rs:106/161/165、folder.rs:25、recall mod.rs:430（"sun"）、book.rs:39 PALETTE；ink_pop.rs:56 与 settings_page/view.rs:175 绕过 theme.rs:1098。→ `theme.region_color(snap, id, Solid|Tint)` 绘制时查。
- 后台任务：settings mod.rs:191 裸 spawn；其余用 `background::Latest/Keyed`。
- 悬停抬起状态 3 份：recall mod.rs:208、user_page mod.rs:113、inbox card.rs:254。
- 收集盒 `Item` 手拼两份：tray.rs:146-163、board_list/view.rs:32-36。→ `Item::from_node`。
- 共享卡面渲染器 `inbox_page/card.rs` 被 board_list、tray 引用。→ 挪到顶层 `card_face.rs`。

### D13 [L] 其它
- 状态/提示：只有 `bar.notice`；所有后台失败 eprintln。→ 一个 `Reply::Failed(msg)` + 一条全局状态条（也承载"已…　撤销"）。
- 页面切换 5 个入口：`Opens::Page`（window.rs route）、`BoardPage::open`、延迟 `goto`（board_page.rs:760）、`Effect::Go`、`cx.open`。两套页系统（`Page` trait 与 `Overlay` trait）。
- 白板隐藏标志 4 个重叠：zen、opaque_cover、covered、`!zen && covers()`。
- MapView 构造复制（nav.rs:95-106、138-148），`map_ord` 重复 `MapView.ord`。
- 适配区域：瞬时 `chat::preview::fit`（nav.rs:515）vs 动画 `camera.fit_region`。
- 放置目标 `frame_at(..).or(here)` 6 处、`region_at(..).map_or("main")` 多处。
- Markdown 转纯文本：kb_command::card_face、search.rs body_snippet、kb-ui/markdown.rs（聊天另一套 runs）；`page_typing.rs:532 kind_tag` 应在 kb-domain。
- 剪贴板三条路（egui copy_text、arboard、TextEdit 内置）。
- 后端：frontmatter 写两套（kb-store md.rs+md_props vs kb-import export/notes.rs，后者不跳过 status）；"A、A 2"编号 4 份（filename.rs ×2、export/names.rs、keep.rs）；topic kind 两处定义；错误类型混杂（Error / String / StoreError）。
- 聊天自建标题匹配 `chat/links.rs`，与刚合入 main 的自动标题链接（662e62a6）重复。
- 白板按"模块名"广播 `Reply::Read`，tag 方案三种。
- 编号命名"无标题/未命名/新白板"三种占位（crumbs.rs:114/129、board_steps.rs:10）且存成真名。

---

## 3. 耦合

- [H] `board_page.rs:735-1302` `BoardPage::frame` ~570 行（场景、光标规则、kb-ui 层、阅读分栏切换钮布局 1038-1056、egui 字段、帧后分发、托盘落点规则 1135-1168、重绘判断）；`BoardPage` ~60 个 pub 字段（56-153）；`input()` 262-471 ~210 行，五个近似的键盘守卫分支。
- [H] 白板页伸手进别的覆盖层私有状态 29 处（read.zen/half/split_ratio/…、recall.open/studying/…、home.material.*、inbox.waiting、list.picking、settings.export.phase、plan.flush_edit），站点 board_page.rs、nav.rs:358-394、canvas.rs:236、intents.rs:182；还写聊天状态（board_page.rs:1258 `cx.chat.target`、inbox_count、folded）。→ 只经 `Overlay` trait + 意图。
- [H] 次级页面巨函数：book.rs:429-1050 `frame` ~620 行（62 处字面尺寸）；float_window.rs:487-967 ~480 行；recall mod.rs `Recall` ~45 字段，frame 475-850、handle 851-1022；float_bar/mod.rs:176-448 `layout` ~270；tray.rs:244-484；inbox mod.rs:303-546。
- [M] `ops.rs:388-611` `Worker::handle` ~225 行 ~70 分支；`focus_view.rs:345-683` 339 行；`play_view.rs:235-399`。
- [M] 编辑器：page_edit.rs `indent` 609-716、`enter` 784-849、`join_back` 731-782——块结构规则是 Draft 列表上的纯变换，属于 kb-domain（`block_edit.rs`）。page_typing.rs `pointer` 273-391 混媒体/勾选/折叠/删图/双击；`after` 395-437 11 个参数还画补全菜单；折叠追踪 480-572 另一件事。chat/view.rs `draw` 29-229；chat/mod.rs `handle` 416-523。
- [M] kb-scene 画法里藏规则：`Board::frame`（board.rs:398-543）悬停延迟、命中顺序、离屏成员估矩形、内联幽灵线；`page::paint`（page/mod.rs:362-511）按模式分支 + Cell 收命中，`paint_back` 535 重复 `Col{}`；calendar.rs 时间吸附/分道/落点属性、matrix.rs 碰撞沉降 + 写死轴标签 `["不急","急","重要","不重要"]`（:26）。
- [M] kb-ui 部件懂应用概念：chat_list.rs（496 行，`Ui::chat_list` 125-324 200 行）、chips.rs、star_chip.rs（"目标白板"）、demo_strip.rs、capsule.rs、search_row.rs。→ 挪进 kb-app，kb-ui 只留通用件。
- [M] 次级页面伸手：read_page/mod.rs:334 用 float_window 的演示规则；board_list、tray 引 `inbox_page::card`。
- [L] 设计内的旁路写（set_reading、set_map_view、import_file、用量、gists：ops.rs:277/484/502/551/566、kb-ai organize_concepts.rs:94-97）需在 check-rules R4 显式列例外。
- [L] recall mod.rs:774-782 自写缓动 `1-(1-t)^3`，违反"插值只在 kb-motion"。
- 依赖方向干净（kb-domain 零 kb 依赖，kb-import 经闭包不依赖 kb-command）。

---

## 4. 死代码、遗留开关、该进主题的数字

- [M] 39 个 `*_shots.rs` + `shots.rs`（~5.9k 行）+ bench/bench_map/bench_pages/fake（~1.2k 行）都接线了、不是死代码，但无 cfg/feature 门，全编进正式程序。→ `--features shots` 或独立 `kb-shots` bin。
- [M] `accept_card` / `reject_card` 命令只有 CLI 能用，界面无入口，AI 提议的卡会堆积（需主人决定：加入口还是删）。
- [L] 无调用者：`Ui::glyph_button`（glyph.rs:10）、`Ui::capsule`（capsule.rs:26）、整个 `grip_marks.rs` + `GripDrag` 重导出（kb-ui lib.rs:38）、books.rs:36/48 `#[allow(dead_code)]`、recall mod.rs:753 `let _ = nid;`、board_page.rs:96 孤儿文档注释、page_typing.rs:226-227 双重注释、:463/:466 同一判断算两次、`ESC_SAVES`、`Status::Trashed` 只解析不产生。
- [L] 主题键没人读：`[edit] side_min`、`[read] take_gap`、`[motion] page_half`、spring `drag/lift/tilt/float/far`（theme.rs:542 注释仍列七个）。代码读而主题缺的：无。
- [L] themes.rs:22/36 固定两层用 Vec + `unreachable!`，应是具名字段。
- [M] **check-rules R15 的文件模式漏了**：float_window.rs、board_list/、tray.rs、tree_popup.rs、board_picker.rs、me_page.rs、ink_pop.rs、room_button.rs、progress_row.rs、panel_rows.rs 不受检；book.rs 64 行字面数只有 2 行在 baseline。→ 放宽 `$shell`，新增条目进 baseline 后再逐包缩。
- 字面数（节选，应进主题/设置）：
  - 时间：board_bar.rs:12（12s）、interact.rs:24-25（500ms 双击、6px 不乘 dpr）、board_page.rs:844/1240、recall mod.rs:143/145、vault.rs:51 QUIET。
  - 尺寸：book.rs 大量（18/6/8/34×28/68/7/0.72/0.985/α 0.42/0.2/0.65）、book.rs:39 PALETTE、read_page/mod.rs:171 截图宽 1200、tray.rs:270-339/476、recall mod.rs:139/594-595/695/701-723、floats.rs:76/85-86、board_page.rs:1048、canvas.rs:427、focus_view.rs:141/436/537/664、play_view.rs:35、page_typing.rs:420-423/456、page_view.rs:400、page_edit.rs:624/677（缩进深度 8）、name_edit.rs:38、attach_files.rs:128、window.rs:156（1280×800）。
  - kb-scene/kb-ui：slots.rs:206/406、calendar.rs:167/190-199/257、matrix.rs:66/77、board.rs:520、pop.rs:30、edges.rs `dot*0.5`。
  - 后端：draw.rs:17/19（CARD、GAP，已在 baseline）、kb-layout radial.rs:44/53、force.rs:16、`NEW_FRAME="新白板"`、`" 副本"`、search_chat AROUND、usage_days DAYS=31。
- 借用主题字段当别的意思：tray.rs:393 用 `tray_ghost.padding` 当拖拽阈值、board_list/view.rs:128 用 `board_list_drag.band`。
- 屏上说明文字（违反主人规矩）：recall mod.rs:596、recall grid.rs:136、tray.rs:278 "拖拽单张卡片到白板"。

---

## 5. 该拆的大文件

| 文件 | 行 | 拆法 |
|---|---|---|
| read_page/book.rs | 1337 | `book/{state, place, view, input, excerpt, field}.rs`，数字进 `[ui.read]` |
| board_page.rs | 1310 | `board_input`（一张守卫表）/`board_reply`/`board_scene`/`board_layers`/`board_fields`/`board_after`；阅读分栏钮挪去 read_page |
| ops.rs | 1206 | `ops/{request, history, board, chat, transfer, read}.rs`；History 最终进 kb-command |
| float_window.rs | 1181 | `float_window/{mod, win, place, chrome, body_card, body_board}.rs`；演示规则进 kb_domain::demo |
| kb-theme/theme.rs | 1139 | `theme.rs`（Theme + look/resolve/layer/color/family）+ `frame/motion/edge/skin/pencil/ui/rules.rs` |
| recall_page/mod.rs | 1115 | `home/drag/menus/transition.rs`；TimeRange 进 kb-command |
| page_edit.rs | 1005 | `page_session.rs` + `page_commit.rs` + kb-domain `block_edit.rs` |
| inbox_page/mod.rs | 806 | `last/import/timeline/topics.rs` |
| page_typing.rs | 793 | `page_typing` + `page_folds` + `page_hits` + `page_complete` |
| user_page/mod.rs | 740 | `drag.rs` + `view.rs`；date_words 进 dates |
| kb-scene/board.rs | 743 | 悬停与命中顺序抽到 `board/order.rs` |
| focus_view.rs | 696 | `focus_place/focus_motion/focus_view` |
| kb-scene/page/mod.rs | 652 | `fold.rs`、`focus.rs`、`col.rs` |
| kb-scene/slots.rs | 648 | 页脚 274-404 → `slots/foot.rs` |
| kb-command/nest.rs | 647 | `nest/{rules, hold, work}.rs` |
| float_bar/mod.rs | 620 | `layout` 拆 place/view |
| nav.rs | 581 | `map_views.rs`、`teleport.rs`、`escape.rs` |
| canvas.rs | 581 | `create.rs`（一个放置助手）；JSON 进 kb-command |
| kb-store/core.rs | 593 | rebuild/note_texts → `core/rebuild.rs` |
| chat/mod.rs + view.rs | 524+283 | `chat/send.rs`；view 按区域拆 |
| tray.rs | 484 | `tray/{place, view, data}.rs` |
| kb-ui chat_list.rs | 496 | 挪进 kb-app 并拆 layout/paint |

---

## 6. 独立工作包草稿（每包一个 Sonnet dev）

（最终按波次排好的版本见 plan.md；这里是纯代码面的草稿。）

| 包 | 目标 | 文件 | 风险 | 可并行 |
|---|---|---|---|---|
| C1 回复路由 | pending 下溢、回复按来源页送达、`Page::leave()`、`Reply::Failed`→状态条、提示条唤醒 | window.rs、ops.rs（Request/Reply 段）、page.rs、me_page.rs、board_bar.rs、board_page.rs `reply` | 中：所有回复经过这里 | C2、C3 |
| C2 后端正确性 | Conflict 重试、batch `$N`、Snapshot 链接解析+标题索引、makes_cycle、write_atomic sync、写前比对 hash、import 时长、view_window、fold、bridge 上限、ownership.md §2.6 | kb-command lib.rs/batch.rs/notes.rs/view_window.rs、kb-domain snapshot.rs、kb-store core.rs/core/write.rs、kb-import chat.rs、kb-bridge pipe.rs | 中 | C1、C3 |
| C3 场景几何与死件 | 一套 rect 助手（半开）、一个层序函数、spring 回退、dt 封顶进 kb-motion、fit/edge_hit/日期切片 panic、删死部件和没人读的主题键 | kb-scene draw.rs/hit.rs/board.rs/board/cards.rs/components/mod.rs/photo.rs/edges.rs/edge_hit.rs/fit.rs/calendar/month/timeline、kb-motion spring.rs、kb-theme theme.rs、kb-ui geom/glyph/capsule/grip_marks/lib.rs、default.toml | 低-中 | C1、C2 |
| C4 成组撤销进命令层 | `undo{ops}` 一个 Operation；部分失败回填；History 挪走；启动 settle 改 run | kb-command commands/undo.rs、kb-app ops.rs（History 段） | 中 | C5、C6 |
| C5 Esc/返回统一 | D1 唯一形状 | nav.rs→escape.rs、ui_input.rs、kb-ui input/menu、board_page.rs `input`、page_shell.rs、各页 `back`、play_view.rs | 高：每页 | C4、C6 |
| C6 单行编辑统一 | D2 短期形状 + 卡内编辑改 splice | egui_layer.rs、note_edit/name_edit/sheet_edit/edit.rs、plan_page/edit.rs | 低 | C4、C5 |
| C7 页面编辑器修 bug | IME Disabled、Enter/退格块规则、空剪贴、空编辑、forget、未确认 Rewrite 保留、unqueue；块规则挪 kb-domain `block_edit.rs` | page_edit.rs、page_keys.rs、page_typing.rs、chat/mod.rs、kb-domain block_edit.rs | 中 | C8 |
| C8 次级页公共件 | dates、press、grid、ui.empty、region_color、fnv64、Item::from_node、card_face 挪顶层 | 新文件 + inbox/tray/board_list/recall/me/user_page 调用点 | 中：撞页面包 | C7 |
| C9 白板规则下沉 | D5：board_steps/canvas JSON/arrange/restore/封面/空卡规则变 kb-command 命令；默认板读设置；is_frame/is_map 谓词 | kb-command 新命令、kb-app board_steps/canvas/board_act/restore/ops 部分 | 高 | 与 C1/C4 撞 ops.rs，排后 |
| C10 菜单统一 | D4 唯一形状 | kb-ui menu.rs/tree_row.rs/drop_title.rs、pop_menu.rs、toolbar.rs、recall dialogs.rs→modal.rs、book.rs 调色条 | 中 | 不与 C5 同波 |
| C11 测量统一 | D7 | kb-ui state.rs/button/chips/tag/capsule、kb-scene measure.rs、kb-app measure.rs | 中：换行会变，要截图核 | 独立 |
| C12 大文件拆分 | 只搬不改：book.rs、float_window.rs、recall mod.rs、theme.rs、board_page.rs | 各自 | 低（纯搬）但撞一切 | 每个文件单独一包，放在功能包之后 |
| C13 截图工具出正式包 + R15 范围放宽 | feature 门；check-rules `$shell` 放宽并补 baseline | main.rs、shots.rs、Cargo.toml、scripts/check-rules.ps1、baseline.txt | 低 | 独立 |
