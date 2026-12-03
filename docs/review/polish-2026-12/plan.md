# 体验 + 代码清理 合并施工计划（2026-12-01）

来源：代码审查 audit + 三份测试报告 report1（记录/收集）、report2（白板）、report3（闪卡/阅读/日程/设置/导航），原文已清（战役收尾，见 git 历史）。下文用 R1#n、R2#n、R3#n 指测试报告条目，用 D1–D13 指审查的重复簇。

主人的定调：
- 现在不做任何视觉改版，保持现在的样子。
- 优先级是体验、功能、合适的交互、对用户更简单（步数少、每屏控件少、反馈清楚、行为一致），以及代码清理。
- 主人已定、不能违反的：
  - 保留"地图"一词，保留"浮窗"这个名字。
  - 表格工具留在 ⋯ 里。
  - 不加小地图，不加"全部适配"。
  - 不改查看行为（包括缩远时的画法）。
  - 删除不弹确认框。
  - 屏上不放说明文字。
  - 用图标钮，名字悬停才出。
  - 纸质感，不描边，只用柔和阴影。

## 0. 测试报告复核结论

测试员没法点，下面这些主张我已经对着代码查过。

- **代码里确认是真的，进计划**：
  - R1#2：收集盒右键只有"放到…"（inbox_page/mod.rs:518）。
  - R1#25：收集盒返回固定去白板（mod.rs:571）。
  - R2#8：白板单卡右键菜单没有删除（board_act.rs:55-72）。
  - R3#2：播放没有退出钮，只在嵌套时有"上"钮（play_view.rs:388）。
  - R3#3：没设最小窗口尺寸（全仓没有 min_inner_size）。
  - R3#41：设置页 `back` 只关密钥框（settings_page/mod.rs:170）。
  - R1#19：拖入覆盖层是虚线描边（drop_overlay.rs:22-25）。
  - R1#8：整理开场提示 KICKOFF 和卡片表一起作为消息发出（kb-ai organize.rs:29/136）。
  - R2#5 等：撤销没有任何反馈（全局只有 bar.notice）。
- **查下来不成立或已有**：
  - R3#18 说"笔记上没有就地转闪卡"：白板 ⋯ 里已有"闪卡"开关（board_act.rs:50），问题只是藏得深。
  - R2#4、R2#7 提的改名和主人的决定冲突，不做。
- **可能是截图夹具造成的，只复核不施工**：
  - 页面截图里左侧聊天栏不见了（R1 开头、R3#46），截图 Rig 用的是 plain 界面状态。
  - R1#24：收集盒里 11 月 25 日的卡显示"刚才"，是演示数据固定了时钟。代码本身也确实没限制"刚才"只用于当天，这一点在 W3-B 里修。
  - R2#14：目录视图里同一张卡重复出现。
  - R2#24：聚焦时顶栏高亮"主页"。
  - R3#16：闪卡页收集盒区两张歪斜卡片。
- **属于视觉改版，本轮不做（等主人选方向）**：
  - R1#42、R3#44：阴影。
  - R2#25：大绿面板。
  - R2#28：传送门贴纸画风。
  - R1#14、R3#32、R3#45：内容列和标题位置对齐。
  - R3#43：按钮样式体系。
  - R2#41：区域样式缩略图。
  - 例外：违反"不描边"规则的算 bug，照修。包括 R2#6 选中卡的黑硬框加四角方块、R1#19 拖入虚线、R3#11 摘录选框粗描边、R3#13 空书架虚线框。

## A. 工作包

通用规矩：
- 每包一个 Sonnet dev，在自己的 worktree 里做（docs/package-rules.md）。
- 迭代时只跑 `cargo check`。
- 交回前跑 `scripts/check.ps1` 和本包列出的截图组：`kb-app --shots <组> <目录>`，两种窗口尺寸由 shots 自动出。
- 测试只跑本包点名的；四个全量测试（往返、撤销、并发写、崩溃恢复）每波结束时由协调者跑一次。
- 每波最多 3 个包同时编译，同一波里的包文件不相交。
- 改了行为，就在同一提交里更新拥有那条事实的那一份文档。

### 第 1 波：地基 bug（三个包分在不同 crate）

**W1-A 回复路由 + 全局状态条**
- 目标：
  - pending 下溢：自发请求的回复不计数（audit 1-H）。
  - 回复按来源页送达。`Page` trait 加 `leave()`，切页时让白板 flush 卡内编辑。
  - 新增 `Reply::Failed(msg)`，ops.rs 里只打 eprintln 的失败全部改走它。
  - 状态条（bar.notice）升级成全局唯一的"已…　[撤销图标]"短条：到时有唤醒，图标钮悬停出名，点一下等于 Ctrl+Z。
  - "我"页的颜色在主题变化时重算。
  - 本包只建好通道和条，各动作接入在后面的 UX 包里做。
- 文件：kb-app window.rs、ops.rs（Request/Reply 段和失败分支）、page.rs、me_page.rs、me_data.rs、board_bar.rs、board_page.rs（只动 `reply`/`apply`）。
- 验收：
  - 截图组 board、me。
  - kb-cli 测试 undo。
  - 手测：按 N 后立刻切到"我"，再切回来，空卡不能留下；撤销一轮 AI 后拖卡正常。
- 冲突：凡是碰 window.rs、ops.rs、board_page.rs 的包，都排在它后面。

**W1-B 后端正确性**
- 目标（audit 1 中后端各条）：
  - `Engine::exec` 遇到 Conflict 重新规划，最多 3 次。
  - batch 只替换 ID 字段里的 `$N`。
  - Snapshot 的链接解析改用 `link::resolve`，加标题索引（`by_title`）。
  - `makes_cycle` 不再克隆整个快照。
  - 写文件前比对磁盘 hash；`write_atomic` 加 sync。
  - 导入时长 `try_from`；view_window 的 expect 改成返回 None。
  - batch `fold` 改用 HashMap。
  - bridge 帧长加上限、加读超时。
  - 修正 ownership.md §2.6（edge_index 有人读）。
- 文件：kb-command lib.rs、commands/batch.rs、notes.rs、view_window.rs；kb-domain snapshot.rs；kb-store core.rs、core/write.rs、names.rs（只读参考）；kb-import chat.rs；kb-bridge pipe.rs；docs/ownership.md。
- 验收：kb-cli 测试 concurrent、undo、nest、delete_duplicate，外加一个"标题是 `$100`"的回归测试。
- 冲突：无（不碰 kb-app）。

**W1-C 场景几何统一 + 违反不描边的修正**
- 目标：
  - D3 的几何部分：`kb-scene/draw.rs` 收拢一套半开区间的 rect 助手，kb-ui geom 只重导出。消掉包含边界的拷贝（components/mod.rs:102、photo.rs:21、edges.rs:349、edge_hit.rs:65、hit.rs:90/100）。
  - 一个 `order(hovered, selected, dragging)` 函数，cards.rs 选层和 hit::Index 都用它（修悬停卡点不中）。
  - spring 找不到名字时回退到 default；dt 封顶统一挪进 kb-motion，删掉各调用方自己的 clamp。
  - 修几处 panic：fit 除零、edge_hit 空路径、calendar/month/timeline 日期切片、shelf spines 为空。
  - 删死件：glyph_button、capsule、grip_marks、没人读的主题键。
  - 选中态改成柔和垫色或光圈，手柄悬停才出（R2#6）。
  - 拖入覆盖层去掉虚线，改柔和下沉（R1#19）。
- 文件：kb-scene draw.rs、hit.rs、board.rs、board/cards.rs、components/mod.rs、page/photo.rs、board/edges.rs、edge_hit.rs、fit.rs、components/view/{calendar,month,timeline}.rs；kb-motion spring.rs；kb-theme theme.rs（spring 段）；kb-ui geom.rs、widgets/{glyph,capsule,grip_marks,mod}.rs、lib.rs；assets/theme/default.toml；kb-app drop_overlay.rs，以及 camera.rs、play_view.rs、focus_view.rs 里各一行 clamp。
- 验收：截图组 board、edit、views、plan、import、pile（重叠卡悬停）。
- 冲突：default.toml 本波只有它碰。

### 第 2 波：撤销、返回、输入三个统一

**W2-A 成组撤销进命令层**
- 目标：
  - kb-command 加 `undo { ops: [...] }`，生成一个 Operation，`undoes` 扩成列表。
  - 撤销、重做、回退中途失败时，把剩下的放回栈里。
  - kb-app 的 History 只记组，不再逐条发 undo。
  - 启动时的 settle 改走 `run`，不进用户撤销栈。
- 文件：kb-command commands/undo.rs（以及 mod.rs 里那一行条目）、kb-domain operation 相关；kb-app ops.rs 的 History、undo、redo、revert 段。
- 验收：kb-cli 测试 undo、organize、chat；新增"撤销一轮 AI = 一个操作"测试。
- 冲突：ops.rs（W1-A 之后做）。

**W2-B Esc / 返回统一（D1）**
- 目标：
  - （W1-A 留下）`BoardPage::leave` 复用了 `quit()`，切页会关掉沉浸编辑页；拆成 flush 和 close，离开只 flush，回来编辑页还开着。
  - kb-ui 报告 Esc 是否已被消费，一次 Esc 只有一个消费者。
  - 新建 `escape.rs`，一条顺序：文字框 → 弹层栈 → 页内一级 → 回上一页。
  - 全局 BackStack 记来源页。修 R1#25（收集盒回到来的页）、R3#41（设置页能返回）。
  - 一个 `page_head::back` 返回钮，用 round_button 样式。
  - 白板只留一个返回图标：面包屑的"← 返回"换成图标，去掉状态句里重复的那个（R2#35）。
  - 播放加左上返回钮（R3#2）。
  - 复习、看书时顶部导航悬停出现（R3#4）。
  - "有模态打开"只由弹层栈回答，删掉手写的三份清单。
  - 修页面编辑里 Ctrl+V 图片和文字各贴一份。
- 文件：
  - kb-app：nav.rs（拆出 escape.rs）、ui_input.rs、board_page.rs `input`、page_shell.rs、play_view.rs、crumbs.rs、board_bar.rs。
  - 各页的 back/escape 函数：inbox_page/mod.rs、recall_page/mod.rs、read_page/mod.rs 和 book.rs（只动 escape 段）、settings_page/mod.rs、board_list/mod.rs、user_page/mod.rs、plan_page/mod.rs、tray.rs、float_window.rs（esc 段）。
  - kb-ui：input.rs、widgets/menu.rs、link_preview.rs、star_chip.rs。
- 验收：
  - 截图组 play、inbox、settings、cards、read、board。
  - 手测：每页按 Esc 一路退回上一页；下拉开着时按 Esc 只关下拉。
- 冲突：碰到几乎每一页的 back 函数，本波另两包不碰这些文件。

**W2-C 单行编辑统一 + 卡内编辑改 splice（D2 短期）**
- 目标：
  - egui_layer 里建一个 `LineEdit`，NoteEdit、NameEdit、SheetEdit、plan_page/edit 都改用它。
  - 删 `ESC_SAVES` 和随之死掉的 Cancel 分支。
  - recall dialogs 和 book.rs 里手写的 Enter/Esc 判断改用 `ending`。这两处留到它们所在页的包里做，本包只提供 API。
  - edit.rs 卡正文改发 `Rewrite{range, old, new}`。
  - 自由文字标题规则（edit.rs:40）挪到 kb-domain。
- 文件：egui_layer.rs、note_edit.rs、name_edit.rs、sheet_edit.rs、edit.rs、plan_page/edit.rs、kb-domain（新增一个标题规则函数）。
- 验收：
  - 截图组 edit、sheet、plan。
  - 手测：编辑卡时让 AI 改同一张卡，保存后两边的改动都在。
- 冲突：无。

### 第 3 波：编辑器、页内公共件、白板规则下沉

**W3-A 页面编辑器修 bug**
- 目标：
  - （W2-B 留下）页面编辑 Ctrl+V 图片和文字各贴一份：按下粘贴时读一次剪贴板，有图片就只贴图片，丢掉 egui 的文字那份。
  - （协调者加）`--shots plan` 在 plan_shots.rs:157 断言失败"点空处没开始新写"，早就存在：查根因修好。
  - IME `Disabled` 当作取消输入法组字。
  - 修标题开头 Enter、代码块开头退格、图片后退格。
  - 空选择时 Copy/Cut 不动剪贴板；空编辑不标脏。
  - `forget()` 清干净旧笔记状态；删掉的笔记不再提交。
  - 没收到确认的 Rewrite 保留，失败时发 `Reply::Failed`。
  - 笔迹锚点映射修正。
  - 聊天 `unqueue` 改成拼接，不覆盖草稿。
  - 块结构规则（indent、enter、join_back、table merge、toggle、delete block）挪到 kb-domain `block_edit.rs`。
  - page_typing 的六个热点 Vec 合成一个 `Vec<(Rect, PageHit)>`。
- 文件：page_edit.rs、page_keys.rs、page_typing.rs、page_view.rs、page_ink.rs、chat/mod.rs、kb-domain block_edit.rs（新）。
- 验收：截图组 page、focus；kb-cli 测试 page_ink；新增 block_edit 纯函数测试（只测这三个 bug）。
- 冲突：无。

**W3-B 日期与页内公共件（D6 + D12）**
- 目标：
  - 新建 `dates.rs`。"刚才/今天"只用于当天（R1#24）；"昨天/昨晚"、日期格式各统一成一种。
  - kb-scene 加 `view::parts::today`、`paint_today`、`paint_now`。日程、主页、四象限的"今天"用同一画法（R3#24），沿用现有样式。
  - 新建 `press.rs`，统一拖拽阈值；加 `kb_ui::geom::grid`、`ui.empty`；加 `theme.region_color`，画的时候才查颜色。
  - 统一用 `fnv64`；加 `Item::from_node`。
  - `inbox_page/card.rs` 挪到顶层 `card_face.rs`。
  - 删掉屏上的说明句：recall grid.rs:136（R3#17）、recall mod.rs:596、tray.rs:278。
- 文件：新 dates.rs、press.rs、card_face.rs；inbox_page/{card,data,mod}.rs、tray.rs、board_list/{view,place}.rs、recall_page/{mod,place,mover_tiles,grid,floats,study_data,folder}.rs、user_page/mod.rs、views.rs、me_page.rs、ink_pop.rs、float_bar/panel.rs；kb-ui geom.rs、ui.rs；kb-scene components/view/{calendar,month,timeline,parts}.rs；kb-theme（加 `light()` 和 `region_color`）。
- 验收：截图组 inbox、tray、list、cards、home、me、plan。
- 冲突：页面文件多，本波另两包不碰这些。

**W3-C 白板规则下沉到命令层（D5 + D10）**
- 目标：
  - 以下改成 kb-command 具名命令，kb-app 只发意图：board_steps 里的 frame、create、gather、attach 组合，canvas 里新建表格和传送门的 JSON，锁定、留白、置底，arrange（同时用在 restore），封面分支，"空新卡"规则。
  - restore 只摆活着的笔记，失败报错，不再 panic。
  - 默认板只从设置读。
  - kb-domain 加 `is_frame` / `is_map` 谓词。
  - 收集盒按 id/kind 识别，不再按显示名。
  - 新建时不再把"无标题/未命名/新白板"存成真名，改成统一的灰色占位（R2#13）。
  - 第二个实例启动时给提示并退出，不再 panic（vault.rs:18）。
- 文件：kb-command 新命令若干；kb-app board_steps.rs、canvas.rs、board_act.rs、restore.rs、attach_files.rs、board_picker.rs、search.rs、vault.rs、ops.rs（arrange、封面、empty 段）、board_page.rs:1091、nav.rs（只动 is_map 调用点）、crumbs.rs（占位名）。
- 验收：截图组 board、sheet、portal、room；kb-cli 测试 nest_board、sheet、make_room。
- 冲突：和 W3-A、W3-B 文件不相交。ops.rs 在 W2-A 之后。

### 第 4 波：菜单、测量、壳层拆分（为 UX 包铺路）

**W4-A 菜单 / 弹层统一（D4）**
- 目标：
  - kb-ui 一个 `menu`，建在 pop() 上，带翻转和夹紧，自动留边（修 R3#49 菜单贴边）。
  - 一个 `drop_trigger` 取代菜单触发器、`drop_button`、`drop_title` 三份。
  - 新建 `modal.rs`，recall 的 Prompt 和 Picker 改用它。
  - toolbar 的手摆菜单、book 的调色条、`[[` 补全菜单都走 place。
  - 所有弹层登记到弹层栈；切页、点外面、Esc 统一关闭。
- 文件：kb-ui widgets/{menu,tree_row,drop_title}.rs、pop.rs；kb-app pop_menu.rs、toolbar.rs、recall_page/dialogs.rs、新 modal.rs、read_page/book.rs（调色条段）、page_typing.rs（补全菜单段）、board_list/view.rs（POPUP 段）、tree_popup.rs。
- 验收：截图组 toolbar、cards、read、list、settings。
- 冲突：碰 book.rs 和 page_typing.rs，W6-B 要等它做完。

**W4-B 文字测量统一（D7）**
- 目标：
  - （W3-B 留下）手写滚动全换 `ui.scroll`；`ui.segmented` 筛选条；悬停抬起状态合并；settings 的裸 spawn；book.rs PALETTE/ink_pop 与 settings_page 绕过 theme 的取色；floats.rs 右栏空状态两句提示删掉；清 `[ui.board_list_drag] band`、`[ui.tray_ghost] padding` 若无人用；me_data 区域色改成画时查。
  - 一个 `Measure` trait 管宽度和换行，由 `kb_text::Measurer` 实现。
  - kb-ui 去掉自带的 Measurer；capsule 不再按字数估宽。
  - 取整规则统一。
  - 加 `labelled_width(text, icon)`。
- 文件：kb-ui state.rs、measure.rs、widgets/{button,chips,tag,capsule,navbar,rail}.rs；kb-scene measure.rs；kb-app measure.rs、page_text.rs。
- 验收：截图组 board、chat、page、float（同一张卡在白板和页面里换行要一致）。
- 风险：换行会变，必须两种尺寸都看过。
- 冲突：无。

**W4-C 壳层大文件拆分（只搬不改）**
- 目标：
  - board_page.rs 拆成 board_input（`input` 里的五个守卫分支合成一张表）、board_reply、board_scene、board_layers、board_fields、board_after。阅读分栏切换钮挪进 read_page。
  - ops.rs 拆成 ops/{request,history,board,chat,transfer,read}.rs。
  - 顺手去掉孤儿注释。
- 文件：board_page.rs 及新文件、ops.rs 及新目录。
- 验收：截图组 board、read，结果和拆分前逐像素一致；cargo test 现有的 ops 测试。
- 冲突：所有碰 board_page.rs、ops.rs 的包都在它之后。

### 第 5 波：体验（白板、收集与主页、对话）

**W5-A 白板交互**
- 目标：
  - （W3-C 留下）board_picker.rs 116/154/166 硬编码 "main" 改读 `[space] default_board`；crumbs.rs 112/127"未命名"和 float_window.rs:196"无标题/白板"统一走 theme.shown_title（R2#13）。
  - 主人定（2026-12-01）：去掉卡片「边框」选项——浮条一级删 Group::Border，主题 borders 名单、PatchEdit::Border、选区 border 字段、卡面画边框的代码一并删；旧卡上存的 border 值读到就忽略（不描边规矩）。卡浮条变成 卡面·标题·装饰·字号·⋯。
  - 修 Shift+点加选（interact.rs）。先把选择收进一个 `Selection` 类型（D9），31 处写入都改走它。
  - 右键菜单等于 ⋯ 里的常用项加上不常用项，两处都有删除（R2#8）。
  - 单选时右键和浮条 ⋯ 加：
    - "连线"：进入"点第二张卡"状态，复用 canvas.rs:107 那个状态（R2#1）。
    - "改名"：子白板用（R2#33）。
    - "移到…"：复用 board_picker（R2#36）。
  - "放到底层"只在有重叠时出现（R2#7）。
  - 锁定的卡角上显示小锁（R2#46）。
  - 缩放百分比在缩放时淡入，点一下回到 100%（R2#16）。
  - 新建子白板时找空位，不压在邻居上（R2#11，复用 kb-command spot）。
  - 删除、撤销、移动接入 W1-A 的"已…　撤销"条（R2#5）。
  - 工具条的卡片工具：双击按钮锁定连放（R2#12）。
- 文件：interact.rs、board_act.rs、canvas.rs（或 W3-C 拆出的 create.rs）、board_status.rs、float_bar/{mod,options,select}.rs、nav.rs（选择写入）、board_*（W4-C 拆出的那些）、room_button.rs、toolbar.rs（连放）。
- 验收：截图组 board、edit、float、toolbar、room。
- 冲突：无（本波另两包不碰白板文件）。

**W5-B 收集盒 + 主页 + 导入**
- 目标：
  - 收集盒：
    - 卡右键加"删除"，删后弹撤销条（R1#2）。
    - 卡悬停出现"放到…"图标钮，名字悬停出（R1#3）。
    - 放好之后在原位弹撤销条（R1#4）。
    - 默认只展开最近一周（R1#21）。
    - 缩略图没生成时显示类型图标，不再显示灰块（R1#23）。
    - "都照建议放好"之前，在卡上露出每张的目的地（R1#5）。
  - 主页"待确认"：
    - ✓ ✗ 悬停出名，点 ✗ 后弹撤销条（R1#10、R3#29）。
    - 关系用不同图标区分（R1#10）。
    - 文案用"归入 X"（R3#29）。
  - 主页空块收成一行矮条（R1#12、R3#30），只改高度规则，不改样式。
  - 导入：
    - 失败项可以点开，看一句原因，能重试（R1#18）。
    - 确认条用图标加数字，"认不出"可以点开看是哪些（R1#17）。
- 文件：inbox_page/*、card_face.rs、user_page/*、progress_row.rs、kb-scene components/view/proposals.rs、kb-import（导入失败原因字段）。
- 验收：截图组 inbox、home、import、tray。
- 冲突：无。

**W5-C 对话**
- 目标：
  - 整理会话里隐藏开场提示和卡片表，只显示 AI 的结果（R1#8）。
  - 整理结果给"新增 N / 关联 M"小卡，可以点进去看，可以整体撤销（R1#9，依赖 W2-A 成组撤销）。
  - 状态角改成状态点加图标："没有密钥"点了直达设置（R1#6）；整理时刻旁加"现在整理"图标钮（R1#37）。
  - 顶部两个图标悬停出名（R1#7）。
  - 引用里显示人话名，不再显示 "main"（R1#33）。
  - 去掉"第 N 版"字样，刷新钮悬停出名（R1#34）。
  - 卡和白板引用用图标区分（R1#35）。
  - 系统会话（整理、演示）在会话列表里单独成组（R1#32）。
  - 聊天自建的标题匹配 chat/links.rs 改用 main 上刚合入的自动标题链接匹配器（662e62a6），删掉重复的那份。
  - chat_list、chips、star_chip、demo_strip 从 kb-ui 挪进 kb-app（它们懂应用概念）。
- 文件：kb-app chat/*；kb-ui widgets/{chat_list,chips,star_chip,demo_strip,search_row}.rs（挪走）；kb-ai organize.rs（开场提示标成隐藏）。
- 验收：截图组 chat；kb-cli 测试 chat、organize。
- 冲突：无。

### 第 6 波：体验（闪卡、阅读与日程、设置与全局）

**W6-A 闪卡（第一步：先把 recall_page/mod.rs 拆成 home、drag、menus、transition）**
- 目标：
  - 闪卡页顶部一个"今日复习 N"按钮，跨包连着复习；包卡片上直接显示到期数（R3#1）。
  - 结束页显示三项计数，不足 1 分钟不显示时长，结束后回到包（R3#5）。
  - 跳过没评分的卡时，这张留在卡堆里（R3#6）。
  - 进度显示成"3 / 6"（R3#38）。
  - 菜单里的颜色改成色点行（R3#19）。
  - 状态点用统一的颜色，颜色只留给卡包（R3#20）。
  - "从笔记选卡"换个图标（R3#18）。
  - 合并两份 Decks 类型（bug）。
  - 自写的缓动改用 kb-motion。
  - TimeRange 和"未分类"兜底挪进命令层。
  - 字面数挪进主题。
- 文件：recall_page/*、kb-command decks/deck_cards 读、default.toml（[ui.recall] 段）。
- 验收：截图组 cards；kb-cli 测试 recall。
- 冲突：default.toml 本波只有它碰。另两包需要加主题键的，交给协调者合并。

**W6-B 阅读 + 日程（第一步：先把 book.rs 拆成 state、place、view、input、excerpt、field）**
- 目标：
  - （W1-A 留下）ops.rs"保存框选截图失败"仍只 eprintln：让阅读页拿到失败并走全局状态条。
  - 阅读：
    - 截图的 PNG 编码挪到文档线程（bug，卡帧）。
    - 摘录后右栏的卡短暂闪一下并滚进视野，同时弹"已加入　[跳过去]"短条（R2#38、R3#10）。
    - 区域摘录卡显示真截图（R3#11）。
    - 选框改淡填充加柔影，不描边（R3#11）。
    - 空书架去掉虚线框，点占位就能加书（R3#13）。
    - 顶栏全换成图标钮，名字悬停出（R3#12）。
    - book.rs 里手写的 Enter/Esc 改用 `ending`。
  - 日程：
    - 周视图里同一时间的事件分列显示（R3#25）。
    - 拖走任务后，原来那一行收拢（R3#26）。
    - 目标卡显示两行，不截断（R3#22）。
    - 拖动时显示起止时间（R3#27）。
    - 四象限轴标签字号进主题、放大一档（R3#28）。
    - matrix.rs 写死的轴标签进主题。
- 文件：read_page/*、plan_page/*、user_page（只动日程用到的目标卡布局）、kb-scene components/view/{calendar,matrix}.rs、kb-reader（截图输出）。
- 验收：截图组 read、plan。
- 冲突：主题新键交给协调者合并。

**W6-C 设置 + 全局**
- 目标：
  - （W2-B 留下）复习、看书时顶部导航指针靠上才浮出（R3#4）；剩下的返回钮并进 `page_head::back`：阅读页头、闪卡"未分类"退一层、托盘"返回"胶囊、聚焦看和浮条返回箭头；弹层改成每页一个 `Vec<Popup>` 栈替掉 `close_popup` 的 `||` 链；复习页进来源栈。
  - 设最小窗口尺寸，并补截 800 宽的图（R3#3）。
  - 设置：
    - 模型显示人话名（快 / 均衡 / 强），原始 ID 放进悬停名（R3#7）。
    - "每日整理"用开关，开了才出时间（R3#42）。
    - 导出完成后出现"已导出到…"，可以点开文件夹（R3#8）。
  - 右上的"我"改成人形图标，悬停出名（R1#27、R3#14）。需要新画一个 doodle 图标，按现有画风画，不算改版。
  - 设置页里的字面数进主题。
  - 设置页预览改用 `background::Keyed`，不再裸 spawn。
- 文件：window.rs、settings_page/*、me_page.rs、顶栏导航所在文件（kb-ui widgets/navbar.rs 及其调用方）、assets/theme 的 doodle 段（交给协调者合并）。
- 验收：截图组 settings、me、home（顶栏）。
- 冲突：无。

### 第 7 波：收尾清理

**W7-A 浮窗**
- 目标：
  - （W3-C 留下）ops.rs SetCover 非传送门分支下沉命令层（PatchEdit 样式合并要有命令层认识的格式）；`float_window::is_demo_board` 和按标题线性查改用 `Snapshot::by_title()`。
  - 拆 float_window.rs，拆成 mod、win、place、chrome、body_card、body_board。
  - 演示板规则挪到 kb_domain::demo，read_page 改为引用那里。
  - 合并"在浮窗里开白板"的三套决策树（D11）。
  - 浮窗按钮减到关闭加放大，标题显示白板名（R3#35，名字"浮窗"不变）。
- 文件：float_window.rs 和新目录、board_act.rs、intents.rs、kb-domain demo.rs。
- 验收：截图组 float、read。

**W7-B 主题拆分 + 规则脚本收紧**
- 目标：
  - kb-theme/theme.rs 拆成 frame、motion、edge、skin、pencil、ui、rules。
  - check-rules R15 的检查范围放宽到漏掉的那些文件，新出的条目进 baseline，之后只减不增。
  - check-rules R4 显式列出旁路写的例外。
- 文件：kb-theme/src/*、scripts/check-rules.ps1、scripts/baseline.txt。
- 验收：check.ps1 全绿；截图组 board 和拆分前一致。

**W7-C 截图工具出正式程序 + 零碎死代码**
- 目标：
  - （W6-B 留下）阅读页 Esc 丢掉 T 标注草稿（`escape()` 里 take），改成和 `ending` 一样存；书页文字标注小框去掉描边；`read_page/book/view.rs` 620 行 frame 拆小；`[ui.read]` 字面数进主题。
  - （W6-C 留下）弹层改每页一个 `Vec<Popup>` 栈（加 trait 适配七类弹层）；浮条返回箭头走 `page_head::back_as`；800 宽主页热力图月份标签重叠；截图夹具在窄窗口也走聊天自动收起。
  - （W4-B 留下）kb-ui 去掉自带 Measurer（`Ui::new` 接窗口测量器，拿掉 17 处 `m` 参数）；board_page 字表估宽与 card_face 标题折行改真排版；悬停抬起三处（recall/user_page/inbox card）合成一个 `Lift` 状态。tray 筛选不换 segmented（视觉变化，不做）。
  - *_shots、bench、fake 放到 `--features shots` 后面，正式程序不编进去。
  - main.rs 改成一张参数表，修 `--style` 被当成知识库文件夹的问题。
  - 删 books.rs 的 dead_code、recall 的 `let _ = nid`、themes.rs 的 Vec+unreachable、organize_timer 先标记后跑的顺序问题。
- 文件：main.rs、shots.rs、Cargo.toml（kb-app）、books.rs、themes.rs、organize_timer.rs、scripts（截图命令加 feature）。
- 验收：`cargo build --workspace` 和 `--features shots` 都能编过；能跑截图组 board。

波次总览：

| 波 | A | B | C |
|---|---|---|---|
| 1 | 回复路由 + 状态条 | 后端正确性 | 几何统一 + 去描边 |
| 2 | 成组撤销 | Esc/返回统一 | 单行编辑统一 |
| 3 | 页面编辑器 | 日期 + 页内公共件 | 白板规则下沉 |
| 4 | 菜单统一 | 测量统一 | 壳层拆分 |
| 5 | 白板交互 | 收集盒/主页/导入 | 对话 |
| 6 | 闪卡 | 阅读 + 日程 | 设置 + 全局 |
| 7 | 浮窗 | 主题拆分 + 规则 | 截图工具 + 死代码 |

### 第 8 波：后续（各包留下、单独成包的）

**W8-A 整理结果小卡**
- 目标：（W5-C 留下，R1#9）每日整理完在整理会话里出一张结果小卡："新增 N · 关联 M"，点开看改了哪些，一钮整体撤销（走已有的 `Request::Revert`）。持久化：kb-domain 加一种 Block 变体并改各 provider。点"现在整理"但没有密钥/没装 Claude Code 时，状态条出一句短话并能点去设置，不要静默。


## B. 需主人点头

下面这些会挪走、去掉或改变已有东西，主人点头再做（没点头的不进任何包）。

1. **白板工具条减钮**：现在 11 颗，常用的留 6 颗左右，附件、传送门、橡皮挪进 ⋯（R2#17）。
2. **收集盒入口二选一**：现在工具条和顶部导航各有一个，去掉工具条那个；工具条上改成未整理数字角标，轻点开托盘（R2#18、R1#16）。
3. **空白处拖动改成框选**，平移改用空格、中键或滚轮（R2#2）。
4. **双击空白改成新建卡**，现在是"飞过去"（R2#32）。
5. **浮条按钮去掉下方文字**，只留图标，名字悬停出；按钮数固定 4-5 个（R2#9）。
6. **区域封面只留"图片 / 无"**，荧光笔和下划线挪到标题装饰；区域浮条去掉"留白"（拖边就能留白）（R2#10、R2#40）。
7. **画笔小纸简化**：默认 5 色加粗细，其余颜色和取色器收进"更多颜色"（R2#21）；设置页里的画笔和墨色挪到画笔小纸里（R3#9）。
8. **阅读摘录的 5 个色点**收成默认一种暖黄，改色到卡上改（R2#39、R3#10）。
9. **"我"页去掉页内的"设置"按钮**，右上已经有一个（R1#28）；AI 花费只显示金额，去掉 token 数（R1#30）；分类图例只留主题，去掉页面名（R1#29）。
10. **聊天输入框上方的"演示白板"入口**挪到设置里（R1#31）。
11. **主页默认少放几种块**（现在 7 种）；"今天"块里卡片前的空圈去掉，免得像待办（R1#11、R1#12）。
12. **日程 4 个小"＋"合成一个**，点了再选加到哪（R3#23）。
13. **闪卡页里叫"收集盒"的卡包改名**（比如"未归类"），免得和收集盒页同名（R3#15）。
14. **在主页和收集盒点右上"＋"改成"记一笔"**：直接落进收集盒，不再跳去白板新建（R1#1、R1#26）。
15. **AI 提议的卡（accept/reject）**现在界面上没有入口，只有命令行能处理，会越堆越多：是加一个入口，还是干脆不让 AI 提议卡？
16. **目录 / 白板切换**从文字分段钮换成两个图标钮（R2#15）。
17. **卡面菜单第一项"卡片"改叫"默认"**；卡面选择统一用缩略图面板，去掉文字菜单那一套（R2#19、R2#20）。

暂缓（主人说现在不改样子）：阴影、颜色和材质、传送门贴纸画风、内容列和标题对齐、按钮样式体系、区域样式缩略图。

### B 节主人裁决（2026-12-01 晚）

- 做：1、2、5、6、7、9、11、12、13、16、17。
- 不做：3（保持左键拖空白 = 平移，Shift+拖 = 框选，现状就是）、8（5 个色点留着）、10（「演示白板」片是 AI 目标白板选择器，不挪）。
- 4 按我的提案：双击空白在看得清卡的缩放下新建卡（落在双击处）；缩得太远（远看档）时双击仍是飞过去。
- 14 按我的提案：右上「＋」改「记一笔」，就地弹一张小浮窗卡（不跳页），写完落进收集盒；左边聊天栏照旧。
- 15：AI 提议的卡在聊天栏给入口（像整理结果小卡：一张小纸条列出提议，逐张或整批接受/拒绝）。
- 看一眼的 4 处：浮窗三颗按钮留着，最小化小条从贴底改到右边中间竖排（免得压工具条）；「我」小人图标留；闪卡筛选条和「未分类」小钮留；链接下划线不改。

### 第 9 波（主人裁决的 B 项）

- W9-A 白板：B1 工具条减钮、B2 收集盒工具条入口改未整理数角标、B4 双击空白新建卡（远看档仍飞过去）、B16 目录/白板切换换两颗图标钮。
- W9-B 浮条与皮肤：B5 浮条钮去字、B6 区域封面只留图片/无 + 去「留白」、B7 画笔小纸简化 + 设置页画笔挪进去、B17 卡面菜单「默认」+ 统一缩略图面板、浮窗最小化小条挪到右边中间竖排。
- W9-C 页面：B9「我」页三处精简、B11 主页默认块减少 + 「今天」去空圈、B12 日程 4 个＋合一、B13 闪卡「收集盒」卡包改名「未归类」、B14「记一笔」小浮窗。
- W9-D 聊天：B15 AI 提议卡入口（W9 前三包合完再开，少同时编译）。

### 第 12 波（主人 2026-12-02 排）

- W12-A 接 Codex，且让用户自己在界面里接入：设置页「AI」一节列出可用的连接（Claude 密钥、本机 Claude Code、本机 Codex），自动检测装没装、登没登录，用户点选即用、可随时换；没装的给一个去安装的入口，不写说明文字。Codex 走和 Claude Code 同一套路子（本机 CLI + kb-mcp 工具），聊天、演示白板、每日整理尽量都能走。本机已装 codex-cli 0.169.0 且已登录，可实测（只在实验库）。
