自动生成，勿手改（scripts/gen-system-map.ps1）。谁是唯一主人、怎么裁决，见手写的 docs/ownership.md。

# 系统图

## 1. crate 依赖

怎么生成的：读每个 `crates/*/Cargo.toml` 的 `[dependencies]` 段里以 `kb-` 开头的行；dev-dependencies 不算。

| crate | 依赖 | 被谁依赖 |
|---|---|---|
| `kb-ai` | kb-command、kb-domain、kb-graph、kb-settings | kb-app、kb-cli |
| `kb-app` | kb-ai、kb-bridge、kb-command、kb-domain、kb-import、kb-layout、kb-motion、kb-reader、kb-render、kb-retrieval、kb-scene、kb-settings、kb-store、kb-text、kb-theme、kb-tutorial、kb-ui | — |
| `kb-bridge` | kb-command、kb-domain、kb-store | kb-app、kb-cli、kb-mcp |
| `kb-cli` | kb-ai、kb-bridge、kb-command、kb-domain、kb-graph、kb-import、kb-retrieval、kb-store、kb-tutorial | — |
| `kb-command` | kb-domain、kb-layout、kb-settings | kb-ai、kb-app、kb-bridge、kb-cli、kb-mcp、kb-tutorial |
| `kb-domain` | — | kb-ai、kb-app、kb-bridge、kb-cli、kb-command、kb-graph、kb-import、kb-layout、kb-mcp、kb-reader、kb-retrieval、kb-scene、kb-store、kb-tutorial |
| `kb-graph` | kb-domain | kb-ai、kb-cli |
| `kb-import` | kb-domain、kb-layout、kb-settings | kb-app、kb-cli |
| `kb-layout` | kb-domain | kb-app、kb-command、kb-import、kb-scene |
| `kb-mcp` | kb-bridge、kb-command、kb-domain、kb-retrieval | — |
| `kb-motion` | kb-theme | kb-app、kb-scene、kb-ui |
| `kb-reader` | kb-domain、kb-settings | kb-app |
| `kb-render` | kb-scene、kb-text | kb-app |
| `kb-retrieval` | kb-domain、kb-settings | kb-app、kb-cli、kb-mcp |
| `kb-scene` | kb-domain、kb-layout、kb-motion、kb-theme | kb-app、kb-render、kb-ui |
| `kb-settings` | — | kb-ai、kb-app、kb-command、kb-import、kb-reader、kb-retrieval、kb-store、kb-theme |
| `kb-store` | kb-domain、kb-settings | kb-app、kb-bridge、kb-cli |
| `kb-text` | — | kb-app、kb-render、kb-ui |
| `kb-theme` | kb-settings | kb-app、kb-motion、kb-scene、kb-ui |
| `kb-tutorial` | kb-command、kb-domain | kb-app、kb-cli |
| `kb-ui` | kb-motion、kb-scene、kb-text、kb-theme | kb-app |

```mermaid
graph BT
  kb_ai[kb-ai] --> kb_command[kb-command]
  kb_ai[kb-ai] --> kb_domain[kb-domain]
  kb_ai[kb-ai] --> kb_graph[kb-graph]
  kb_ai[kb-ai] --> kb_settings[kb-settings]
  kb_app[kb-app] --> kb_ai[kb-ai]
  kb_app[kb-app] --> kb_bridge[kb-bridge]
  kb_app[kb-app] --> kb_command[kb-command]
  kb_app[kb-app] --> kb_domain[kb-domain]
  kb_app[kb-app] --> kb_import[kb-import]
  kb_app[kb-app] --> kb_layout[kb-layout]
  kb_app[kb-app] --> kb_motion[kb-motion]
  kb_app[kb-app] --> kb_reader[kb-reader]
  kb_app[kb-app] --> kb_render[kb-render]
  kb_app[kb-app] --> kb_retrieval[kb-retrieval]
  kb_app[kb-app] --> kb_scene[kb-scene]
  kb_app[kb-app] --> kb_settings[kb-settings]
  kb_app[kb-app] --> kb_store[kb-store]
  kb_app[kb-app] --> kb_text[kb-text]
  kb_app[kb-app] --> kb_theme[kb-theme]
  kb_app[kb-app] --> kb_tutorial[kb-tutorial]
  kb_app[kb-app] --> kb_ui[kb-ui]
  kb_bridge[kb-bridge] --> kb_command[kb-command]
  kb_bridge[kb-bridge] --> kb_domain[kb-domain]
  kb_bridge[kb-bridge] --> kb_store[kb-store]
  kb_cli[kb-cli] --> kb_ai[kb-ai]
  kb_cli[kb-cli] --> kb_bridge[kb-bridge]
  kb_cli[kb-cli] --> kb_command[kb-command]
  kb_cli[kb-cli] --> kb_domain[kb-domain]
  kb_cli[kb-cli] --> kb_graph[kb-graph]
  kb_cli[kb-cli] --> kb_import[kb-import]
  kb_cli[kb-cli] --> kb_retrieval[kb-retrieval]
  kb_cli[kb-cli] --> kb_store[kb-store]
  kb_cli[kb-cli] --> kb_tutorial[kb-tutorial]
  kb_command[kb-command] --> kb_domain[kb-domain]
  kb_command[kb-command] --> kb_layout[kb-layout]
  kb_command[kb-command] --> kb_settings[kb-settings]
  kb_graph[kb-graph] --> kb_domain[kb-domain]
  kb_import[kb-import] --> kb_domain[kb-domain]
  kb_import[kb-import] --> kb_layout[kb-layout]
  kb_import[kb-import] --> kb_settings[kb-settings]
  kb_layout[kb-layout] --> kb_domain[kb-domain]
  kb_mcp[kb-mcp] --> kb_bridge[kb-bridge]
  kb_mcp[kb-mcp] --> kb_command[kb-command]
  kb_mcp[kb-mcp] --> kb_domain[kb-domain]
  kb_mcp[kb-mcp] --> kb_retrieval[kb-retrieval]
  kb_motion[kb-motion] --> kb_theme[kb-theme]
  kb_reader[kb-reader] --> kb_domain[kb-domain]
  kb_reader[kb-reader] --> kb_settings[kb-settings]
  kb_render[kb-render] --> kb_scene[kb-scene]
  kb_render[kb-render] --> kb_text[kb-text]
  kb_retrieval[kb-retrieval] --> kb_domain[kb-domain]
  kb_retrieval[kb-retrieval] --> kb_settings[kb-settings]
  kb_scene[kb-scene] --> kb_domain[kb-domain]
  kb_scene[kb-scene] --> kb_layout[kb-layout]
  kb_scene[kb-scene] --> kb_motion[kb-motion]
  kb_scene[kb-scene] --> kb_theme[kb-theme]
  kb_store[kb-store] --> kb_domain[kb-domain]
  kb_store[kb-store] --> kb_settings[kb-settings]
  kb_theme[kb-theme] --> kb_settings[kb-settings]
  kb_tutorial[kb-tutorial] --> kb_command[kb-command]
  kb_tutorial[kb-tutorial] --> kb_domain[kb-domain]
  kb_ui[kb-ui] --> kb_motion[kb-motion]
  kb_ui[kb-ui] --> kb_scene[kb-scene]
  kb_ui[kb-ui] --> kb_text[kb-text]
  kb_ui[kb-ui] --> kb_theme[kb-theme]
```

## 2. Change 变体 → 谁构造

怎么生成的：变体取 `kb-domain/src/change.rs` 的 `pub enum Change`。在 `kb-command/src` 里找 `Change::<变体> {` 出现在构造位置的行：
排除模式匹配（`let` / `if let` 紧跟、`matches!(` 里、同一行 `=>` 左边、行首 `|` 的分支）。`commands/` 下的文件换成命令名；
辅助文件（如 `notes.rs`、`nest.rs`）单列，后面括号里是引用它（`<文件名>::`）的文件。其他 crate 不扫：那里只读 Change，写入一律经命令层（check-rules R4）。

| 变体 | 命令（直接构造） | 辅助文件（括号里是引用它的文件，未必都走到构造那一支） |
|---|---|---|
| `Note` | attach、connect、create、deck_create、duplicate、excerpt、keep、map、merge、nest_board、patch、propose_card、propose_topic、reparent、review、set_property、suggest、supersede、unplace | `flashcards.rs`（accept_card、card、deck_cards、deck_create、deck_delete、deck_edit、deck_move、decks、flashcard、propose_card、review、review_queue）、`nest.rs`（lib.rs、settle）、`notes.rs`（attach、bend、confirm_relation、connect、deck_delete、delete、draw、duplicate、excerpt、flashcard、flashcards.rs、map、merge、nest.rs、patch、place、propose_card、propose_topic、query.rs、read、reject_card、reject_relation、reparent、set_property、similar、suggest、supersede、unplace） |
| `Instance` | duplicate、excerpt、keep、map、merge、move、nest_board、place、propose_topic、style、unplace | `board_tint.rs`（lib.rs、tint_boards）、`nest.rs`（lib.rs、settle）、`notes.rs`（attach、bend、confirm_relation、connect、deck_delete、delete、draw、duplicate、excerpt、flashcard、flashcards.rs、map、merge、nest.rs、patch、place、propose_card、propose_topic、query.rs、read、reject_card、reject_relation、reparent、set_property、similar、suggest、supersede、unplace）、`spot.rs`（excerpt、gather、inbox、lib.rs、make_room、map、new_card、new_frame、new_portal、new_sheet、place、place_items） |
| `Region` | delete、excerpt、keep、map、nest_board、place、style、unplace、update_page | — |
| `Session` | chat_session | — |
| `Message` | accept、chat_append、decline | — |
| `Component` | batch、delete、map、move、nest_board、update_page | `commands/component.rs`（update_portal、update_progress、update_relation_board、update_sheet、update_view）、`nest.rs`（lib.rs、settle）、`page_sync.rs`（update_page） |
| `Stroke` | batch、delete、draw、erase、move、nest_board、unplace | `nest.rs`（lib.rs、settle）、`notes.rs`（attach、bend、confirm_relation、connect、deck_delete、delete、draw、duplicate、excerpt、flashcard、flashcards.rs、map、merge、nest.rs、patch、place、propose_card、propose_topic、query.rs、read、reject_card、reject_relation、reparent、set_property、similar、suggest、supersede、unplace） |
| `Review` | review | — |
| `Bend` | bend、connect | `notes.rs`（attach、bend、confirm_relation、connect、deck_delete、delete、draw、duplicate、excerpt、flashcard、flashcards.rs、map、merge、nest.rs、patch、place、propose_card、propose_topic、query.rs、read、reject_card、reject_relation、reparent、set_property、similar、suggest、supersede、unplace） |

## 3. 命令注册表

怎么生成的：`kb-command/src/commands/mod.rs` 的 `ALL` 表逐项取 `&模块::类型`，到 `commands/<模块>.rs` 读 `fn name` 返回的字符串和 `fn traits` 里写成 `true` 的标记（没写 `fn traits` 就是全空）。最后一列来自第 2 段，只算直接构造。

| 命令 | 文件 | raw | reads_store | user_only | compound | 直接构造的 Change |
|---|---|---|---|---|---|---|
| `create` | `kb-command/commands/create.rs` |  |  |  |  | Note |
| `patch` | `kb-command/commands/patch.rs` |  |  |  |  | Note |
| `place` | `kb-command/commands/place.rs` |  |  |  |  | Instance、Region |
| `nest_board` | `kb-command/commands/nest_board.rs` |  |  | 是 |  | Component、Instance、Note、Region、Stroke |
| `unplace` | `kb-command/commands/unplace.rs` |  |  |  |  | Instance、Note、Region、Stroke |
| `attach` | `kb-command/commands/attach.rs` |  |  |  |  | Note |
| `move` | `kb-command/commands/move_.rs` |  |  |  |  | Component、Instance、Stroke |
| `connect` | `kb-command/commands/connect.rs` |  |  |  |  | Bend、Note |
| `reparent` | `kb-command/commands/reparent.rs` |  |  |  |  | Note |
| `read` | `kb-command/commands/read.rs` |  | 是 |  |  | — |
| `read_canvas` | `kb-command/commands/read_canvas.rs` |  | 是 |  |  | — |
| `read_component` | `kb-command/commands/read_component.rs` |  | 是 |  |  | — |
| `search` | `kb-command/commands/search.rs` |  | 是 |  |  | — |
| `organize` | `kb-command/commands/organize.rs` |  |  |  |  | — |
| `similar` | `kb-command/commands/similar.rs` |  | 是 |  |  | — |
| `keep` | `kb-command/commands/keep.rs` |  |  |  |  | Instance、Note、Region |
| `search_chat` | `kb-command/commands/search_chat.rs` |  | 是 |  |  | — |
| `style` | `kb-command/commands/style.rs` |  |  |  |  | Instance、Region |
| `bend` | `kb-command/commands/bend.rs` |  |  |  |  | Bend |
| `list` | `kb-command/commands/list.rs` |  |  |  |  | — |
| `query` | `kb-command/commands/query.rs` |  |  |  |  | — |
| `set_property` | `kb-command/commands/set_property.rs` |  |  |  |  | Note |
| `suggest` | `kb-command/commands/suggest.rs` |  |  |  |  | Note |
| `confirm_relation` | `kb-command/commands/confirm_relation.rs` |  |  | 是 |  | — |
| `reject_relation` | `kb-command/commands/reject_relation.rs` |  |  | 是 |  | — |
| `update_progress` | `kb-command/commands/update_progress.rs` |  |  |  |  | — |
| `review` | `kb-command/commands/review.rs` |  | 是 | 是 |  | Note、Review |
| `review_queue` | `kb-command/commands/review_queue.rs` |  | 是 |  |  | — |
| `note_stats` | `kb-command/commands/note_stats.rs` |  |  |  |  | — |
| `inbox` | `kb-command/commands/inbox.rs` |  |  |  |  | — |
| `last_organize` | `kb-command/commands/last_organize.rs` |  | 是 |  |  | — |
| `usage_days` | `kb-command/commands/usage_days.rs` |  | 是 |  |  | — |
| `card` | `kb-command/commands/card.rs` |  |  |  |  | — |
| `flashcard` | `kb-command/commands/flashcard.rs` |  |  |  |  | — |
| `decks` | `kb-command/commands/decks.rs` |  | 是 |  |  | — |
| `deck_cards` | `kb-command/commands/deck_cards.rs` |  | 是 |  |  | — |
| `deck_create` | `kb-command/commands/deck_create.rs` |  |  |  |  | Note |
| `deck_edit` | `kb-command/commands/deck_edit.rs` |  |  |  |  | — |
| `deck_delete` | `kb-command/commands/deck_delete.rs` |  |  | 是 |  | — |
| `deck_move` | `kb-command/commands/deck_move.rs` |  |  |  |  | — |
| `propose_card` | `kb-command/commands/propose_card.rs` |  |  |  |  | Note |
| `accept_card` | `kb-command/commands/accept_card.rs` |  |  | 是 |  | — |
| `reject_card` | `kb-command/commands/reject_card.rs` |  |  | 是 |  | — |
| `update_relation_board` | `kb-command/commands/update_relation_board.rs` |  |  |  |  | — |
| `update_sheet` | `kb-command/commands/update_sheet.rs` |  |  |  |  | — |
| `update_view` | `kb-command/commands/update_view.rs` |  |  |  |  | — |
| `update_page` | `kb-command/commands/update_page.rs` |  |  |  |  | Component、Region |
| `update_portal` | `kb-command/commands/update_portal.rs` |  |  |  |  | — |
| `draw` | `kb-command/commands/draw.rs` |  |  |  |  | Stroke |
| `erase` | `kb-command/commands/erase.rs` |  |  |  |  | Stroke |
| `delete` | `kb-command/commands/delete.rs` |  |  |  |  | Component、Region、Stroke |
| `duplicate` | `kb-command/commands/duplicate.rs` |  |  |  |  | Instance、Note |
| `excerpt` | `kb-command/commands/excerpt.rs` |  |  |  |  | Instance、Note、Region |
| `merge` | `kb-command/commands/merge.rs` |  |  |  |  | Instance、Note |
| `supersede` | `kb-command/commands/supersede.rs` |  |  |  |  | Note |
| `propose_topic` | `kb-command/commands/propose_topic.rs` |  |  |  |  | Instance、Note |
| `accept` | `kb-command/commands/accept.rs` |  | 是 | 是 |  | Message |
| `decline` | `kb-command/commands/decline.rs` |  | 是 | 是 |  | Message |
| `settle` | `kb-command/commands/settle.rs` | 是 |  |  |  | — |
| `tint_boards` | `kb-command/commands/tint_boards.rs` | 是 |  |  |  | — |
| `batch` | `kb-command/commands/batch.rs` |  |  |  | 是 | Component、Stroke |
| `make_room` | `kb-command/commands/make_room.rs` |  |  |  |  | — |
| `arrange` | `kb-command/commands/arrange.rs` |  |  |  | 是 | — |
| `discard_empty` | `kb-command/commands/discard_empty.rs` |  |  |  | 是 | — |
| `gather` | `kb-command/commands/gather.rs` |  |  |  | 是 | — |
| `lock` | `kb-command/commands/lock.rs` |  |  |  | 是 | — |
| `new_card` | `kb-command/commands/new_card.rs` |  |  |  | 是 | — |
| `new_frame` | `kb-command/commands/new_frame.rs` |  |  |  | 是 | — |
| `new_portal` | `kb-command/commands/new_portal.rs` |  |  |  | 是 | — |
| `new_sheet` | `kb-command/commands/new_sheet.rs` |  |  |  | 是 | — |
| `place_items` | `kb-command/commands/place_items.rs` |  |  | 是 | 是 | — |
| `set_pad` | `kb-command/commands/set_pad.rs` |  |  |  | 是 | — |
| `to_bottom` | `kb-command/commands/to_bottom.rs` |  |  |  | 是 | — |
| `set_cover` | `kb-command/commands/set_cover.rs` |  |  |  | 是 | — |
| `map` | `kb-command/commands/map.rs` |  |  |  |  | Component、Instance、Note、Region |
| `undo` | `kb-command/commands/undo.rs` | 是 |  | 是 |  | — |
| `redo` | `kb-command/commands/redo.rs` | 是 |  | 是 |  | — |
| `chat_session` | `kb-command/commands/chat_session.rs` |  |  |  |  | Session |
| `chat_append` | `kb-command/commands/chat_append.rs` |  | 是 |  |  | Message |

## 4. SQLite 表 → 谁写、谁读

怎么生成的：表名取 `kb-store/src` 里的 `CREATE [VIRTUAL] TABLE`。写 = 大写的 `INSERT … INTO` / `REPLACE INTO` / `UPDATE` / `DELETE FROM` / `DROP TABLE` 后跟表名；读 = `FROM` / `JOIN` 后跟表名（`DELETE FROM` 不算读）。
扫全部 crate 的 src，只认已知表名。拼出来的表名（`format!` 里的 `{…}`）认不出，列在表后。哪条线程执行这些语句见 docs/ownership.md。

| 表 | 写 | 读 |
|---|---|---|
| `ai_usage` | kb-store/schema.rs、kb-store/usage.rs | kb-store/usage.rs |
| `attach_index` | kb-store/attach_index.rs、kb-store/schema.rs | kb-store/attach_index.rs |
| `bend` | kb-store/persist.rs | kb-store/board_state.rs |
| `block` | kb-store/persist.rs | kb-store/chat_state.rs |
| `component` | kb-store/persist.rs | kb-store/board_state.rs |
| `concept` | kb-store/concept.rs、kb-store/schema.rs | kb-store/concept.rs |
| `declined` | kb-store/core/external.rs、kb-store/schema.rs | kb-store/core/external.rs |
| `edge_index` | kb-store/index.rs、kb-store/schema.rs | kb-store/index.rs |
| `embedding` | kb-store/embedding.rs、kb-store/schema.rs | kb-store/embedding.rs |
| `excerpt_index` | kb-store/excerpt_index.rs、kb-store/schema.rs | kb-store/excerpt_index.rs |
| `extract` | kb-store/extract.rs | kb-store/attach_index.rs、kb-store/extract.rs |
| `extract_file` | kb-store/extract.rs | kb-store/attach_index.rs、kb-store/extract.rs |
| `fts` | kb-store/index.rs、kb-store/schema.rs | kb-store/index.rs |
| `fts_file` | kb-store/attach_index.rs、kb-store/schema.rs | kb-store/attach_index.rs |
| `gist` | kb-store/gist.rs、kb-store/schema.rs | kb-store/gist.rs |
| `instance` | kb-store/persist.rs | kb-store/sql_state.rs |
| `map_state` | kb-store/map_state.rs | kb-store/map_state.rs |
| `message` | kb-store/persist.rs | kb-store/chat_state.rs |
| `meta` | kb-store/core.rs、kb-store/op_log.rs、kb-store/recover.rs、kb-store/schema.rs、kb-store/updated_index.rs | kb-store/core.rs、kb-store/op_log.rs、kb-store/recover.rs、kb-store/schema.rs、kb-store/updated_index.rs |
| `node_index` | kb-store/index.rs、kb-store/schema.rs | kb-store/index.rs |
| `op_archive` | kb-store/op_log.rs | kb-store/op_log.rs |
| `op_log` | kb-store/op_log.rs | kb-store/op_log.rs、kb-store/updated_index.rs |
| `reading` | kb-store/reading.rs | kb-store/reading.rs |
| `region` | kb-store/persist.rs | kb-store/sql_state.rs |
| `review` | kb-store/persist.rs | kb-store/recall_state.rs |
| `session` | kb-store/persist.rs | kb-store/chat_state.rs |
| `short_id` | kb-store/short_id.rs | kb-store/short_id.rs |
| `stroke` | kb-store/persist.rs | kb-store/board_state.rs |
| `updated_index` | kb-store/schema.rs、kb-store/updated_index.rs | kb-store/updated_index.rs |

拼出来的表名：`kb-store/op_log.rs:170`、`kb-store/op_log.rs:175`、`kb-store/op_log.rs:176`、`kb-store/op_log.rs:71`、`kb-store/persist.rs:101`、`kb-store/schema.rs:60`。

## 5. 主题段 → 谁读

怎么生成的：段取 `assets/theme/default.toml` 的 `[段]`，按顶层名归组（`[ui.button]` 归 `ui`）。读者 = src 里出现 `<名字含 theme 的变量>.<段>` 的文件，
加上方法：`ui_style` → ui，`component_style` → component，`transition` → motion，`kind_name` → kind，`look` → node、kind、skin、state、status。
变量不叫 theme 的（如 `t.look(`）认不出；主题文件之间的 `$token` 引用不算。

| 段 | `[段]` 个数 | 读的文件 |
|---|---|---|
| `tokens` | 1 | kb-theme/load.rs |
| `global` | 1 | kb-app/board_status.rs、kb-app/crumbs.rs、kb-app/edge_bar.rs、kb-app/edge_tags.rs、kb-app/float_bar/mod.rs、kb-app/float_window/chrome.rs、kb-app/me_page.rs、kb-app/notice.rs、kb-app/page_shell.rs、kb-app/page_view.rs、kb-app/paint.rs、kb-app/progress_row.rs、kb-app/proposal_bar.rs、kb-app/read_page/book/pages.rs、kb-app/settings_page/view.rs、kb-app/toolbar.rs、kb-app/user_page/place.rs、kb-scene/board.rs、kb-scene/board/edges.rs、kb-scene/page/mod.rs、kb-scene/painter.rs、kb-theme/load.rs、kb-theme/theme/frame.rs、kb-ui/paint.rs、kb-ui/ui.rs、kb-ui/widgets/button.rs、kb-ui/widgets/capsule.rs、kb-ui/widgets/chat_list.rs、kb-ui/widgets/chips.rs、kb-ui/widgets/demo_strip.rs、kb-ui/widgets/drop_trigger.rs、kb-ui/widgets/link_preview.rs、kb-ui/widgets/navbar.rs、kb-ui/widgets/path.rs、kb-ui/widgets/rail.rs、kb-ui/widgets/star_chip.rs、kb-ui/widgets/tag.rs |
| `view` | 1 | kb-app/bench.rs、kb-app/bench_map.rs、kb-app/board_create.rs、kb-app/board_input.rs、kb-app/camera.rs、kb-app/chat/preview.rs、kb-app/float_window/body_board.rs、kb-app/nav.rs、kb-app/stage.rs |
| `lod` | 1 | kb-app/bench_map.rs、kb-app/board_create.rs、kb-app/board_shots.rs、kb-app/chat/preview.rs、kb-app/float_window/chrome.rs、kb-app/play_view.rs、kb-scene/board.rs、kb-scene/board/cards.rs、kb-scene/components/portal.rs、kb-scene/components/view/mod.rs、kb-scene/frame.rs、kb-scene/glance.rs、kb-scene/node.rs、kb-scene/page/ink.rs、kb-scene/painter.rs、kb-scene/slots.rs、kb-scene/space.rs、kb-scene/walk.rs、kb-ui/paint.rs |
| `pencil` | 2 | kb-app/ai_board_view.rs、kb-app/board_shots.rs、kb-app/paint.rs、kb-app/recall_page/folder.rs、kb-scene/board/edges.rs、kb-scene/components/relation_board.rs、kb-scene/frame.rs、kb-scene/ink/mod.rs、kb-scene/ink/paint.rs、kb-scene/page/mod.rs、kb-scene/painter.rs、kb-scene/proposal.rs、kb-ui/paint.rs |
| `wave` | 1 | kb-app/board_scene.rs、kb-app/co2_shots.rs、kb-scene/node.rs、kb-ui/widgets/capsule.rs |
| `ease` | 1 | （没认出） |
| `type` | 1 | （没认出） |
| `elev` | 14 | kb-scene/frame.rs |
| `motion` | 6 | kb-app/ai_motion.rs、kb-app/board_shots.rs、kb-app/camera.rs、kb-app/float_bar/mod.rs、kb-app/float_window/place.rs、kb-app/focus_shots.rs、kb-app/focus_view.rs、kb-app/inbox_page/mod.rs、kb-app/notice.rs、kb-app/page_shots.rs、kb-app/page_view.rs、kb-app/play_shots.rs、kb-app/play_view.rs、kb-app/read_page/book/view.rs、kb-app/read_page/shelf.rs、kb-app/recall_page/home.rs、kb-app/recall_page/study.rs、kb-app/recall_page/study_end.rs、kb-app/recall_page/transition.rs、kb-app/tray.rs、kb-app/user_page/mod.rs、kb-scene/board/cards.rs、kb-scene/board/edges.rs、kb-scene/board/pick.rs、kb-scene/walk.rs、kb-ui/breath.rs、kb-ui/pop.rs、kb-ui/ui.rs、kb-ui/widgets/chat_list.rs、kb-ui/widgets/rail.rs、kb-ui/widgets/scroll.rs、kb-ui/widgets/tag.rs |
| `camera` | 1 | kb-app/camera.rs |
| `map` | 1 | kb-app/board_frame.rs、kb-app/full_shots.rs |
| `state` | 3 | kb-app/attach_files.rs、kb-app/board_list/view.rs、kb-app/canvas.rs、kb-app/card_face.rs、kb-app/co2_shots.rs、kb-app/drop_in.rs、kb-app/float_bar/options.rs、kb-app/toolbar.rs、kb-scene/card_ink.rs、kb-scene/components/relation_board.rs、kb-scene/fit.rs、kb-scene/glance.rs、kb-scene/looks.rs、kb-scene/marks.rs、kb-scene/page/doc.rs、kb-scene/slots.rs |
| `node` | 2 | kb-app/attach_files.rs、kb-app/board_list/view.rs、kb-app/canvas.rs、kb-app/card_face.rs、kb-app/co2_shots.rs、kb-app/drop_in.rs、kb-app/float_bar/options.rs、kb-app/toolbar.rs、kb-scene/board/cards.rs、kb-scene/card_ink.rs、kb-scene/components/relation_board.rs、kb-scene/fit.rs、kb-scene/glance.rs、kb-scene/looks.rs、kb-scene/page/doc.rs、kb-scene/page/mod.rs、kb-scene/slots.rs、kb-scene/space.rs |
| `face` | 11 | kb-theme/load.rs |
| `heading` | 4 | kb-theme/load.rs |
| `text` | 3 | kb-theme/load.rs |
| `skin` | 18 | kb-app/attach_files.rs、kb-app/board_list/view.rs、kb-app/canvas.rs、kb-app/card_face.rs、kb-app/co2_shots.rs、kb-app/drop_in.rs、kb-app/float_bar/options.rs、kb-app/toolbar.rs、kb-scene/card_ink.rs、kb-scene/components/relation_board.rs、kb-scene/fit.rs、kb-scene/glance.rs、kb-scene/looks.rs、kb-scene/page/doc.rs、kb-scene/slots.rs、kb-theme/load.rs |
| `skin_alias` | 1 | kb-app/float_bar/select.rs |
| `kind` | 17 | kb-app/attach_files.rs、kb-app/board_list/view.rs、kb-app/canvas.rs、kb-app/card_face.rs、kb-app/co2_shots.rs、kb-app/drop_in.rs、kb-app/float_bar/options.rs、kb-app/float_bar/select.rs、kb-app/toolbar.rs、kb-scene/basis.rs、kb-scene/board/cards.rs、kb-scene/card_ink.rs、kb-scene/components/relation_board.rs、kb-scene/fit.rs、kb-scene/glance.rs、kb-scene/looks.rs、kb-scene/page/doc.rs、kb-scene/slots.rs、kb-theme/load.rs |
| `palette` | 7 | kb-app/ink_pop.rs、kb-theme/load.rs |
| `region` | 1 | （没认出） |
| `palette_alias` | 1 | （没认出） |
| `float_bar` | 1 | kb-app/board_act.rs、kb-app/float_bar/mod.rs、kb-app/float_bar/options.rs、kb-app/frame_look_shots.rs、kb-app/materials_shots.rs、kb-app/ops/tests.rs、kb-app/pop_menu.rs、kb-app/toolbar.rs、kb-theme/load.rs |
| `toolbar` | 1 | kb-app/board_list/mod.rs、kb-app/board_status.rs、kb-app/chat/view.rs、kb-app/float_bar/mod.rs、kb-app/float_bar/options.rs、kb-app/inbox_page/cards.rs、kb-app/ink_pop.rs、kb-app/materials_shots.rs、kb-app/notice.rs、kb-app/page_head.rs、kb-app/read_page/book/top_bar.rs、kb-app/recall_page/study.rs、kb-app/recall_page/suggest.rs、kb-app/stroke_bar.rs、kb-app/toolbar.rs、kb-app/user_page/mod.rs、kb-theme/load.rs、kb-ui/widgets/chat_list.rs、kb-ui/widgets/suggest_strip.rs |
| `layout` | 1 | kb-app/nav.rs、kb-app/spotlight.rs |
| `tree` | 1 | kb-scene/basis.rs、kb-scene/page/doc.rs |
| `edge` | 14 | kb-app/edge_tags.rs、kb-app/note_edit.rs、kb-app/spotlight.rs、kb-scene/basis.rs、kb-scene/board.rs、kb-scene/board/edges.rs、kb-scene/components/relation_board.rs、kb-scene/lift.rs、kb-scene/space.rs |
| `component` | 29 | kb-app/chat/view.rs、kb-app/plan_page/mod.rs、kb-app/sheet_edit.rs、kb-scene/components/portal.rs、kb-scene/components/progress.rs、kb-scene/components/relation_board.rs、kb-scene/components/view/bars.rs、kb-scene/components/view/card.rs、kb-scene/components/view/gallery.rs、kb-scene/components/view/mod.rs、kb-scene/components/view/parts.rs、kb-scene/components/view/proposals.rs、kb-scene/components/view/timeline.rs、kb-scene/components/view/todo.rs |
| `stroke` | 3 | kb-app/brush_shots.rs、kb-app/ink_pop.rs、kb-app/page_ink.rs、kb-app/pen.rs、kb-app/sketch.rs、kb-scene/ink/export.rs、kb-scene/ink/mod.rs、kb-scene/ink/paint.rs、kb-scene/ink/snap.rs、kb-theme/load.rs |
| `week` | 1 | kb-app/canvas.rs、kb-app/user_page/mod.rs、kb-scene/components/view/calendar.rs、kb-scene/components/view/month.rs、kb-scene/components/view/nav.rs、kb-scene/components/view/timeline.rs |
| `matrix` | 1 | kb-scene/components/view/matrix.rs |
| `edit` | 1 | kb-app/board_scene.rs、kb-app/canvas.rs、kb-app/press.rs、kb-app/recall_page/study.rs、kb-app/tray.rs、kb-scene/board/edges.rs、kb-scene/marks.rs、kb-scene/node.rs |
| `photo` | 1 | kb-scene/slots.rs |
| `brush` | 7 | kb-app/ink_pop.rs、kb-scene/ink/export.rs、kb-scene/ink/paint.rs、kb-theme/load.rs |
| `deco` | 33 | kb-app/brush_shots.rs、kb-app/ink_pop.rs、kb-scene/components/portal.rs、kb-scene/ink/export.rs、kb-scene/ink/paint.rs、kb-scene/skins/mark.rs、kb-theme/load.rs |
| `status` | 3 | kb-app/attach_files.rs、kb-app/board_list/view.rs、kb-app/canvas.rs、kb-app/card_face.rs、kb-app/co2_shots.rs、kb-app/drop_in.rs、kb-app/float_bar/options.rs、kb-app/toolbar.rs、kb-scene/card_ink.rs、kb-scene/components/relation_board.rs、kb-scene/fit.rs、kb-scene/glance.rs、kb-scene/looks.rs、kb-scene/page/doc.rs、kb-scene/slots.rs |
| `ui` | 370 | kb-app/ai_board_view.rs、kb-app/aidemo_shots.rs、kb-app/board_bar.rs、kb-app/board_list/mod.rs、kb-app/board_list/place.rs、kb-app/board_list/view.rs、kb-app/board_page.rs、kb-app/board_picker.rs、kb-app/board_reply.rs、kb-app/board_status.rs、kb-app/card_face.rs、kb-app/chat/input.rs、kb-app/chat/mod.rs、kb-app/chat/view.rs、kb-app/chat_shots.rs、kb-app/crumbs.rs、kb-app/drop_overlay.rs、kb-app/edge_bar.rs、kb-app/edge_tags.rs、kb-app/egui_layer.rs、kb-app/float_bar/enter.rs、kb-app/float_bar/mod.rs、kb-app/float_bar/options.rs、kb-app/float_window/body_memo.rs、kb-app/float_window/chrome.rs、kb-app/float_window/mod.rs、kb-app/float_window/place.rs、kb-app/focus_view.rs、kb-app/full_shots.rs、kb-app/inbox_page/place.rs、kb-app/ink_pop.rs、kb-app/layers.rs、kb-app/list_shots.rs、kb-app/me_layout.rs、kb-app/me_page.rs、kb-app/modal.rs、kb-app/nav.rs、kb-app/notice.rs、kb-app/page_head.rs、kb-app/page_ink.rs、kb-app/page_pen.rs、kb-app/page_shell.rs、kb-app/page_shots.rs、kb-app/page_typing.rs、kb-app/page_view.rs、kb-app/paint.rs、kb-app/plan_page/edit.rs、kb-app/plan_page/mod.rs、kb-app/plan_shots.rs、kb-app/play_shots.rs、kb-app/play_view.rs、kb-app/pop_menu.rs、kb-app/progress_row.rs、kb-app/proposal_bar.rs、kb-app/read_page/book/dock.rs、kb-app/read_page/book/dots.rs、kb-app/read_page/book/excerpt.rs、kb-app/read_page/book/pages.rs、kb-app/read_page/book/sel_bar.rs、kb-app/read_page/book/top_bar.rs、kb-app/read_page/book/touch.rs、kb-app/read_page/book/view.rs、kb-app/read_page/mod.rs、kb-app/read_page/shelf.rs、kb-app/read_page/side_switch.rs、kb-app/read_shots.rs、kb-app/recall_page/dialogs.rs、kb-app/recall_page/drag.rs、kb-app/recall_page/floats.rs、kb-app/recall_page/folder.rs、kb-app/recall_page/grid.rs、kb-app/recall_page/home.rs、kb-app/recall_page/mover.rs、kb-app/recall_page/mover_tiles.rs、kb-app/recall_page/place.rs、kb-app/recall_page/study.rs、kb-app/recall_page/study_card.rs、kb-app/recall_page/study_end.rs、kb-app/recall_page/study_place.rs、kb-app/recall_page/suggest.rs、kb-app/room_button.rs、kb-app/search_overlay.rs、kb-app/settings_page/export.rs、kb-app/settings_page/library.rs、kb-app/settings_page/mod.rs、kb-app/settings_page/place.rs、kb-app/settings_page/view.rs、kb-app/stroke_bar.rs、kb-app/toolbar.rs、kb-app/tray.rs、kb-app/tree_popup.rs、kb-app/user_page/mod.rs、kb-app/user_page/picker.rs、kb-app/user_page/place.rs、kb-app/window.rs、kb-scene/board/edges.rs、kb-scene/components/view/heat.rs、kb-scene/node.rs、kb-scene/page/doc.rs、kb-scene/page/ink.rs、kb-scene/page/layout.rs、kb-scene/page/mod.rs、kb-ui/breath.rs、kb-ui/parts.rs、kb-ui/pop.rs、kb-ui/ui.rs、kb-ui/widgets/chips.rs、kb-ui/widgets/palette.rs、kb-ui/widgets/segmented.rs |
| `recall` | 4 | kb-app/recall_page/home.rs、kb-app/recall_page/menus.rs、kb-app/recall_page/study.rs、kb-app/recall_page/study_card.rs、kb-app/recall_page/study_end.rs、kb-app/recall_page/study_place.rs、kb-app/recall_page/transition.rs、kb-scene/node.rs、kb-theme/load.rs |
| `frame` | 11 | kb-app/bench_map.rs、kb-app/name_edit.rs、kb-app/proposal_bar.rs、kb-scene/board/cards.rs、kb-scene/glance.rs、kb-scene/proposal.rs、kb-scene/space.rs、kb-scene/walk.rs、kb-theme/load.rs |
| `ai_demo` | 1 | kb-app/ai_board.rs、kb-app/ai_board_view.rs、kb-app/ai_motion.rs、kb-app/board_reply.rs、kb-app/float_window/body_board.rs、kb-app/nav.rs |
| `doodle` | 87 | kb-app/card_face.rs、kb-app/recall_page/folder.rs、kb-scene/frame.rs、kb-scene/marks.rs、kb-scene/node.rs、kb-scene/painter.rs、kb-scene/slots.rs、kb-theme/load.rs、kb-ui/paint.rs、kb-ui/widgets/capsule.rs |

## 6. 线程、后台任务和通道

怎么生成的：src 里 `thread::spawn`、`thread::Builder`（带 `.name("…")` 的写出名字）、`spawn_blocking`、`tokio::spawn`、`rayon::spawn` 是起线程的地方；
`mpsc::channel` / `sync_channel` 是建通道的地方，按文件和起线程的地方放在一起（同一文件里建的通道多半就是这条线程的收发口）。
另列：ArcSwap（不等锁的交接点）、`send_event(`（回界面线程的事件）、`notify` 文件监听、用 rayon 并行的文件。各线程许做什么、不许做什么见 architecture.md 第 3 节。

| 文件 | 起线程（行：方式） | 建通道（行） |
|---|---|---|
| `kb-ai/local/process.rs` | 75：thread::spawn；77：thread::spawn；84：thread::spawn | 76 |
| `kb-ai/local/process/group.rs` | 28：thread::spawn | 27 |
| `kb-ai/session.rs` | 190：thread::spawn | 187 |
| `kb-app/ai.rs` | 177：thread::spawn | — |
| `kb-app/background.rs` | 83：thread::Builder `kb-background` | 82 |
| `kb-app/books.rs` | 48：thread::Builder `kb-book-pixels` | — |
| `kb-app/image_pick.rs` | 44：thread::spawn | 43 |
| `kb-app/open_folder.rs` | 9：thread::spawn | — |
| `kb-app/ops/backup_job.rs` | 44：thread::spawn；55：thread::spawn | — |
| `kb-app/ops/mod.rs` | 74：thread::spawn | 65、120 |
| `kb-app/ops/transfer.rs` | 45：thread::spawn | — |
| `kb-app/organize_timer.rs` | 84：thread::spawn | — |
| `kb-app/page_text.rs` | 18：thread::spawn | — |
| `kb-app/player.rs` | 88：thread::Builder `kb-player` | 87 |
| `kb-app/settings_page/mod.rs` | 256：thread::spawn | — |
| `kb-app/themes.rs` | 93：thread::spawn | — |
| `kb-app/vault.rs` | 74：thread::Builder `kb-extract-scan` | — |
| `kb-bridge/pipe.rs` | 97：thread::Builder `kb-bridge` | — |
| `kb-cli/here.rs` | 20：thread::spawn | 17 |
| `kb-import/drop_box.rs` | 71：thread::Builder `kb-import-drop` | 59 |
| `kb-import/export/mod.rs` | 135：thread::Builder `kb-export` | — |
| `kb-import/run.rs` | 203：thread::Builder `kb-import` | — |
| `kb-mcp/server.rs` | 84：spawn_blocking | — |
| `kb-reader/thread.rs` | 57：thread::Builder `kb-reader` | 56、63 |
| `kb-render/source.rs` | 86：thread::Builder `kb-images` | — |
| `kb-retrieval/worker.rs` | 30：thread::spawn | 25 |
| `kb-store/vault.rs` | 94：thread::spawn | 88、204 |
| `kb-theme/watch.rs` | 13：thread::spawn | — |

- 只建通道、不在本文件起线程：kb-app/ops/tests.rs、kb-bridge/pipe/windows.rs、kb-reader/extract/feed.rs、kb-render/images.rs
- ArcSwap：kb-store/feed.rs
- 回界面线程的事件（`send_event`）：kb-app/window.rs
- 文件监听（`notify::`）：kb-import/drop_box.rs、kb-store/vault.rs、kb-store/watch.rs
- rayon 并行：kb-render/crew.rs、kb-render/text.rs、kb-retrieval/flat.rs、kb-store/core.rs、kb-store/core/write.rs

## 7. 注册表

怎么生成的：src 里形如 `const|static 名字: &[&dyn 特征] = &[…]` 的表，逐项取 `&模块::类型`；到同目录的 `<模块>.rs`（或 `<模块>/mod.rs`）读 `fn name` / `fn kind` 返回的字符串；返回的是常量（如 `progress::KIND`）就写类型名。
模型接入不是表而是 `kb-ai/src/providers/mod.rs` 里 `fn make` 的 `"名字" =>` 分支，单独读。没有这种写法的（例如页面）就不出现在这里。

| 注册表 | 特征 | 条目 |
|---|---|---|
| `kb-command/commands/mod.rs` `ALL` | `Command` | `create`、`patch`、`place`、`nest_board`、`unplace`、`attach`、`move`、`connect`、`reparent`、`read`、`read_canvas`、`read_component`、`search`、`organize`、`similar`、`keep`、`search_chat`、`style`、`bend`、`list`、`query`、`set_property`、`suggest`、`confirm_relation`、`reject_relation`、`update_progress`、`review`、`review_queue`、`note_stats`、`inbox`、`last_organize`、`usage_days`、`card`、`flashcard`、`decks`、`deck_cards`、`deck_create`、`deck_edit`、`deck_delete`、`deck_move`、`propose_card`、`accept_card`、`reject_card`、`update_relation_board`、`update_sheet`、`update_view`、`update_page`、`update_portal`、`draw`、`erase`、`delete`、`duplicate`、`excerpt`、`merge`、`supersede`、`propose_topic`、`accept`、`decline`、`settle`、`tint_boards`、`batch`、`make_room`、`arrange`、`discard_empty`、`gather`、`lock`、`new_card`、`new_frame`、`new_portal`、`new_sheet`、`place_items`、`set_pad`、`to_bottom`、`set_cover`、`map`、`undo`、`redo`、`chat_session`、`chat_append` |
| `kb-layout/lib.rs` `LAYOUTS` | `Layout` | `force`、`radial` |
| `kb-scene/components/view/mod.rs` `DRAWINGS` | `Drawing` | `List`、`Table`、`Board`、`Calendar`、`Calendar`、`Month`、`Timeline`、`Gallery`、`Matrix`、`Tree`、`Todo`、`Proposals`、`Bars`、`Heatmap` |
| `kb-ai/providers/mod.rs` `make` | `ModelProvider` | `claude`、`fake`、`fake-draw`、`fake-organize` |
