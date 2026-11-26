//! 命令注册表：加一个命令 = 新建一个文件 + 在这张表里加一行（design/extending.md）。

use crate::command::Command;

mod accept;
mod attach;
mod batch;
mod bend;
mod chat_append;
mod chat_session;
mod confirm_relation;
mod connect;
mod create;
mod decline;
mod draw;
mod erase;
mod excerpt;
mod list;
mod merge;
mod move_;
mod patch;
mod place;
mod propose_topic;
mod query;
mod read;
mod read_canvas;
mod read_component;
mod redo;
mod reject_relation;
mod review;
mod review_queue;
mod search;
mod set_property;
mod settle;
mod style;
mod suggest;
mod supersede;
mod undo;
mod update_progress;
mod update_relation_board;
mod update_view;

pub const ALL: &[&dyn Command] = &[
    &create::Create,
    &patch::Patch,
    &place::Place,
    &attach::Attach,
    &move_::Move,
    &connect::Connect,
    &read::Read,
    &read_canvas::ReadCanvas,
    &read_component::ReadComponent,
    &search::Search,
    &style::Style,
    &bend::Bend,
    &list::List,
    &query::Query,
    &set_property::SetProperty,
    &suggest::Suggest,
    &confirm_relation::ConfirmRelation,
    &reject_relation::RejectRelation,
    &update_progress::UpdateProgress,
    &review::Review,
    &review_queue::ReviewQueue,
    &update_relation_board::UpdateRelationBoard,
    &update_view::UpdateView,
    &draw::Draw,
    &erase::Erase,
    &excerpt::ExcerptCmd,
    &merge::Merge,
    &supersede::Supersede,
    &propose_topic::ProposeTopic,
    &accept::Accept,
    &decline::Decline,
    &settle::Settle,
    &batch::Batch,
    &undo::Undo,
    &redo::Redo,
    &chat_session::ChatSession,
    &chat_append::ChatAppend,
];

pub use connect::reaches;
use move_::frame;

pub use propose_topic::KIND as TOPIC_KIND;

pub fn find(name: &str) -> Option<&'static dyn Command> {
    ALL.iter().copied().find(|c| c.name() == name)
}
