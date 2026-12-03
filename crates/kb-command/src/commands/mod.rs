//! 命令注册表：加一个命令 = 新建一个文件 + 在这张表里加一行（design/extending.md）。

use crate::command::Command;

mod accept;
mod arrange;
mod discard_empty;
mod gather;
mod lock;
mod new_card;
mod new_frame;
mod new_portal;
mod new_sheet;
mod place_items;
mod set_pad;
mod to_bottom;
mod accept_card;
mod attach;
mod batch;
mod bend;
mod card;
mod chat_append;
mod chat_session;
mod component;
mod confirm_relation;
mod connect;
mod create;
mod deck_cards;
mod deck_create;
mod deck_delete;
mod deck_edit;
mod deck_move;
mod decks;
mod decline;
mod delete;
mod draw;
mod duplicate;
mod erase;
mod excerpt;
mod flashcard;
mod keep;
mod list;
mod make_room;
mod map;
mod merge;
mod move_;
mod nest_board;
mod patch;
mod place;
mod propose_card;
mod propose_topic;
mod query;
mod read;
mod read_canvas;
mod read_component;
mod reject_card;
mod reparent;
mod redo;
mod reject_relation;
mod review;
mod review_queue;
mod inbox;
mod last_organize;
mod note_stats;
mod usage_days;
mod search;
mod organize;
mod similar;
mod search_chat;
mod set_cover;
mod set_property;
mod settle;
mod tint_boards;
mod style;
mod suggest;
mod supersede;
mod undo;
mod unplace;
mod update_page;
mod update_portal;
mod update_progress;
mod update_relation_board;
mod update_sheet;
mod update_view;

pub const ALL: &[&dyn Command] = &[
    &create::Create,
    &patch::Patch,
    &place::Place,
    &nest_board::NestBoard,
    &unplace::Unplace,
    &attach::Attach,
    &move_::Move,
    &connect::Connect,
    &reparent::Reparent,
    &read::Read,
    &read_canvas::ReadCanvas,
    &read_component::ReadComponent,
    &search::Search,
    &organize::Organize,
    &similar::Similar,
    &keep::Keep,
    &search_chat::SearchChat,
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
    &note_stats::NoteStats,
    &inbox::Inbox,
    &last_organize::LastOrganize,
    &usage_days::UsageDays,
    &card::CardCmd,
    &flashcard::Flashcard,
    &decks::DecksCmd,
    &deck_cards::DeckCards,
    &deck_create::DeckCreate,
    &deck_edit::DeckEdit,
    &deck_delete::DeckDelete,
    &deck_move::DeckMove,
    &propose_card::ProposeCard,
    &accept_card::AcceptCard,
    &reject_card::RejectCard,
    &update_relation_board::UpdateRelationBoard,
    &update_sheet::UpdateSheet,
    &update_view::UpdateView,
    &update_page::UpdatePage,
    &update_portal::UpdatePortal,
    &draw::Draw,
    &erase::Erase,
    &delete::Delete,
    &duplicate::Duplicate,
    &excerpt::ExcerptCmd,
    &merge::Merge,
    &supersede::Supersede,
    &propose_topic::ProposeTopic,
    &accept::Accept,
    &decline::Decline,
    &settle::Settle,
    &tint_boards::TintBoards,
    &batch::Batch,
    &make_room::MakeRoom,
    &arrange::Arrange,
    &discard_empty::DiscardEmpty,
    &gather::Gather,
    &lock::Lock,
    &new_card::NewCard,
    &new_frame::NewFrame,
    &new_portal::NewPortal,
    &new_sheet::NewSheet,
    &place_items::PlaceItems,
    &set_pad::SetPad,
    &to_bottom::ToBottom,
    &set_cover::SetCover,
    &map::MapCmd,
    &undo::Undo,
    &redo::Redo,
    &chat_session::ChatSession,
    &chat_append::ChatAppend,
];

pub use connect::reaches_over;
pub(crate) use move_::relocate;
use move_::frame;

pub(crate) fn check_pos(p: [f64; 2]) -> Result<[f64; 2], String> {
    if p[0].is_finite() && p[1].is_finite() { Ok(p) } else { Err("坐标必须是有限数".into()) }
}

pub(crate) fn check_size(s: [f64; 2]) -> Result<[f64; 2], String> {
    if s[0].is_finite() && s[1].is_finite() && s[0] > 0.0 && s[1] > 0.0 { Ok(s) } else { Err("尺寸必须是有限正数".into()) }
}

pub use propose_topic::KIND as TOPIC_KIND;
pub use inbox::card_face;

pub fn find(name: &str) -> Option<&'static dyn Command> {
    ALL.iter().copied().find(|c| c.name() == name)
}
