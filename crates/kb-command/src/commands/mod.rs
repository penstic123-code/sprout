//! 命令注册表：加一个命令 = 新建一个文件 + 在这张表里加一行（plan.md 6）。

use crate::command::Command;

mod batch;
mod chat_append;
mod chat_session;
mod connect;
mod create;
mod list;
mod move_;
mod patch;
mod place;
mod read;
mod read_canvas;
mod redo;
mod search;
mod style;
pub mod suggest;
mod undo;

pub const ALL: &[&dyn Command] = &[
    &create::Create,
    &patch::Patch,
    &place::Place,
    &move_::Move,
    &connect::Connect,
    &read::Read,
    &read_canvas::ReadCanvas,
    &search::Search,
    &style::Style,
    &list::List,
    &suggest::Suggest,
    &batch::Batch,
    &undo::Undo,
    &redo::Redo,
    &chat_session::ChatSession,
    &chat_append::ChatAppend,
];

pub fn find(name: &str) -> Option<&'static dyn Command> {
    ALL.iter().copied().find(|c| c.name() == name)
}
