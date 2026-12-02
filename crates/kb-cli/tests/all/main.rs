//! kb-cli 的全部集成测试合成一个二进制（只链接一次）。只留往返、撤销、并发、崩溃恢复，外加修 bug 真需要的几条（docs/review E19）。

mod common;
mod batch;
mod bend;
mod chat;
mod chat_import;
mod claude_code;
mod concurrent;
mod delete_duplicate;
mod instant_suggest;
mod make_room;
mod nest;
mod nest_board;
mod note_clear;
mod organize;
mod organize_hidden;
mod page_ink;
mod progress_ink;
mod properties;
mod recall;
mod relation_board;
mod sheet;
mod short_id;
mod suggest;
mod tutorial;
mod undo;
mod views;
