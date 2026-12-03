//! 部件名登记：界面里每个 `[ui.<部件>]` 段的名字，一个都不能多、不能少。部件名在代码里是字符串（有的是拼出来的：
//! `{part}_arrow`、`me_cell` 加状态……），写错一个字，画出来静悄悄变成默认样子；所以主题加载后用 `check_theme` 对一遍，
//! 主题里多出来的段（没人认的、写错的）和登记了但主题没有的都报错，错误走主题重载原有的那条路（kb-app themes.rs）。
//! 取样式时部件不在主题里，`Theme::ui_style` 在调试版里直接断言。加、删、改名一个部件：这里和主题各改一处。
//! [ui.state] 和编辑页、个人页等版面段（`UiTheme` 里单独成字段的那几个）不是部件，不在这里。

use kb_theme::Theme;

#[rustfmt::skip]
pub const PARTS: &[&str] = &[
    "board_bar", "breath", "board_count", "board_item", "board_list", "board_list_act", "board_list_count", "board_list_drag", "board_list_go",
    "board_list_switch", "board_list_tree", "board_menu", "board_zoom", "board_zoom_disabled", "panel_picker", "panel_picker_list", "panel_picker_stage", "button", "chat", "chat_accept",
    "chat_accept_selected", "chat_bubble", "chat_canvas", "chat_canvas_hover", "chat_canvas_now", "chat_canvas_now_hover",
    "chat_canvas_now_selected", "chat_chip", "chat_chip_mini", "chat_chip_mini_frame", "chat_chip_x", "chat_chips",
    "chat_day", "chat_demo", "chat_demo_hover", "chat_fab", "chat_fab_dot", "chat_head", "chat_head_arrow", "chat_input", "chat_new",
    "chat_pick", "chat_pick_button", "chat_pick_selected", "chat_pickbar", "chat_ref", "chat_send", "chat_send_disabled",
    "chat_status", "chat_step", "chat_step_disabled", "chat_step_hover", "chat_step_selected", "chat_target", "chat_target_find",
    "chat_target_list", "chat_target_selected", "chat_text", "chat_tool", "chat_tool_button", "chat_organize", "tree_cursor", "tree_find", "tree_note", "tree_pop", "tree_pop_column", "tree_preview", "tree_veil",
    "chat_unpicked", "check", "check_mark", "check_selected", "chip", "cover_back", "crumb", "crumb_arrow",
    "crumb_current", "divider", "empty", "edge_actions", "edge_button", "edge_reason", "edge_tag", "enter_btn", "export_dot",
    "export_open", "float_bar", "float_btn", "float_cap", "float_cap_hover",
    "float_dot", "float_glyph", "float_item", "hit", "pop", "color_dot", "color_dot_hover", "hit_row", "icon", "icon_button", "import_bar",
    "import_go", "import_hint", "import_orb", "import_orb_icon", "import_row", "import_title", "import_track", "import_tray",
    "import_veil", "import_well", "inbox", "inbox_all", "inbox_board", "inbox_board_tray", "inbox_box", "inbox_cab", "inbox_card", "inbox_card_hover",
    "inbox_card_tray", "inbox_cols", "inbox_day", "inbox_dest", "inbox_dot", "inbox_drawer", "inbox_fly",
    "inbox_last", "inbox_last_row", "inbox_meta", "inbox_photo", "inbox_photo_tray", "inbox_play",
    "inbox_indent", "inbox_line", "inbox_node", "inbox_node_selected", "inbox_switch", "inbox_tag", "inbox_thumb", "inbox_undo", "inbox_wave", "ink_button", "ink_button_disabled", "ink_dot",
    "ink_dot_selected", "ink_fav", "ink_pick", "ink_pick_selected", "ink_pop", "input", "input_draft",
    "input_hint", "link_preview", "link_preview_hover", "list",
    "list_item", "logo", "logo_icon", "me_big",
    "me_card", "me_cell", "me_cell_1", "me_cell_2", "me_cell_3", "me_cell_4", "me_cell_now", "me_chat", "me_chat_dot", "me_head",
    "me_legend", "me_meta", "me_name", "me_num", "me_page", "me_routine", "me_routine_dot", "me_row", "me_split", "me_split_tab",
    "me_stub", "menu", "menu_item", "menu_swatch", "narrow", "nav", "nav_corner", "nav_item", 
    "nav_strip", "nav_tint", "notice", "page_ink_orphan", "page_paper", "page_path", "page_path_current", "page_path_dot", "page_pen",
    "page_record", "page_scroll", "page_scroll_on", "page_scroll_thumb", "page_scroll_tick", "page_status", "palette", "palette_cell", "palette_cell_selected", "palette_hue", "palette_mark", "palette_sv",
    "plan_item", "plan_switch", "play_bar", "play_count", "proposal_accept", "proposal_decline", "read_cover_dark", "read_cover_light", "read_floor",
    "read_head", "read_open", "read_mark", "read_tip", "read_pages", "read_slot", "read_spine_dark", "read_spine_light", "recall", "recall_bar", "recall_card",
    "recall_card_tab", "recall_cover", "recall_deck_ghost", "recall_dot", "recall_drag", "recall_drop", "recall_due", "recall_enter", "recall_filter", "recall_filter_selected", "recall_float", "recall_float_hover", "recall_folder",
    "recall_folder_hover", "recall_front", "recall_key", "recall_lip", "recall_meter", "recall_mover", "recall_mover_back", "recall_mover_body", "recall_mover_front", "recall_mover_here", "recall_mover_mark",
    "recall_mover_side", "recall_mover_tile", "recall_mover_tile_hover", "recall_peek", "recall_peek_line", "recall_peek_rule",
    "recall_plus", "recall_search", "recall_side", "recall_start", "recall_tab", "recall_today", "round_button", "round_button_selected", "scroll", "search",
    "search_chip", "search_group", "search_input", "search_row", "search_snippet", "search_swatch",
    "search_tag", "search_veil", "segmented", "segmented_dot", "segmented_dot_ready", "segmented_item", "settings", "settings_caption", "settings_conn", "settings_desk",
    "settings_desk_card", "settings_desk_sticky", "settings_font_body", "settings_font_title", "settings_effort", "settings_label", "settings_name",
    "settings_row", "settings_section", "settings_sub", "settings_tile", "settings_tile_selected",
    "settings_title", "settings_value", "slider", "slider_fill", "slider_knob", "square_button", "study_answer", "study_card",
    "study_progress", "study_field", "study_grade", "study_grade_selected", "study_hint", "study_option", "study_option_hover", "study_option_missed",
    "study_option_off", "study_option_on", "study_pile", "study_under", "title_link", "toggle", "toggle_knob", "toggle_selected",
    "toolbar", "toolbar_badge", "toolbar_glyph", "toolbar_note", "toolbar_tag", "toolbar_tint", "toolbar_tool",
    "tray", "tray_ghost", "tray_handle", "tray_handle_hover", "tray_nav", "user_page", "user_page_close", "user_page_ghost", "user_page_plus",
    "user_page_grip", "user_page_menu_head", "user_page_row", "user_page_empty", "window_bar", "window_memo", "app_window", "app_window_min",
];

/// 主题的 `[ui.*]` 部件段和 `PARTS` 逐一对上；对不上的都列出来。
pub fn check_theme(theme: &Theme) -> Result<(), String> {
    let unknown: Vec<&str> = theme.ui.parts.keys().map(String::as_str).filter(|k| !PARTS.contains(k)).collect();
    let missing: Vec<&str> = PARTS.iter().copied().filter(|p| !theme.ui.parts.contains_key(*p)).collect();
    if unknown.is_empty() && missing.is_empty() {
        return Ok(());
    }
    Err(format!("[ui.*] 部件对不上登记（kb-ui parts.rs）：主题多了 {unknown:?}，主题缺了 {missing:?}"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn 登记和主题一致() {
        super::check_theme(&kb_theme::load(&[]).unwrap()).unwrap();
        for (name, _) in kb_theme::STYLES {
            super::check_theme(&kb_theme::load_with(&[], &[kb_theme::style_layer(name)], &[]).unwrap()).unwrap();
        }
    }
}
