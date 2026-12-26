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
mod compose;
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
mod map_set;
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
    &compose::Compose,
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
    &map_set::MapSet,
    &undo::Undo,
    &redo::Redo,
    &chat_session::ChatSession,
    &chat_append::ChatAppend,
];

pub use connect::reaches_over;
pub(crate) use move_::relocate;
pub(crate) use move_::frame;

pub(crate) fn check_pos(p: [f64; 2]) -> Result<[f64; 2], String> {
    if p[0].is_finite() && p[1].is_finite() { Ok(p) } else { Err("坐标必须是有限数".into()) }
}

/// 宽是正数；高是正数，或 0（`AUTO_H`：高跟内容，design/canvas-objects.md「卡多高」）。
pub(crate) fn check_size(s: [f64; 2]) -> Result<[f64; 2], String> {
    if s[0].is_finite() && s[1].is_finite() && s[0] > 0.0 && s[1] >= kb_domain::instance::AUTO_H { Ok(s) } else { Err("尺寸必须是有限正数（高可以是 0 = 跟内容）".into()) }
}

pub use propose_topic::KIND as TOPIC_KIND;
pub use inbox::card_face;

pub fn find(name: &str) -> Option<&'static dyn Command> {
    ALL.iter().copied().find(|c| c.name() == name)
}

#[cfg(test)]
pub(super) mod tests {
    use std::{
        collections::HashMap,
        path::Path,
        sync::{Arc, Mutex},
    };

    use kb_domain::{
        extract::{Attachment, FilePage, FileStamp, Page},
        recall::Review,
        Excerpt, HiddenPair, HiddenQuery, Hit, Id, Import, Key, MapView, Message, OpRecord, OpStatus, Operation, SearchMode, Session, Snapshot, Store, StoreError, Tokens, Usage, UsageDay,
    };

    #[derive(Default)]
    struct Inner {
        snap: Snapshot,
        ops: Vec<OpRecord>,
        short: Vec<Id>,
    }

    #[derive(Default)]
    pub struct MemStore(Mutex<Inner>);

    impl Store for MemStore {
        fn snapshot(&self) -> Arc<Snapshot> {
            Arc::new(self.0.lock().unwrap().snap.clone())
        }

        fn apply(&self, op: Operation) -> Result<u64, StoreError> {
            let mut g = self.0.lock().unwrap();
            if let Some(prev) = g.ops.iter().find(|r| r.op.id == op.id) {
                return Ok(prev.rev);
            }
            if let Some(exp) = op.expected_rev
                && exp != g.snap.rev
            {
                return Err(StoreError::Conflict { current: g.snap.rev });
            }
            for ch in &op.changes {
                g.snap.apply(ch);
            }
            for undone_id in &op.undoes {
                if let Some(rec) = g.ops.iter_mut().find(|r| &r.op.id == undone_id) {
                    rec.status = OpStatus::Undone;
                }
            }
            g.snap.rev += 1;
            let rev = g.snap.rev;
            g.ops.push(OpRecord { rev, op, status: OpStatus::Done });
            Ok(rev)
        }

        fn search(&self, _query: &str, _limit: usize) -> Result<Vec<Id>, StoreError> {
            Ok(Vec::new())
        }
        fn retrieve(&self, _query: &str, _limit: usize, _mode: SearchMode) -> Result<Vec<Hit>, StoreError> {
            Ok(Vec::new())
        }
        fn similar(&self, _id: Id, _k: usize) -> Result<Vec<(Id, f32)>, StoreError> {
            Ok(Vec::new())
        }
        fn embed_concepts(&self) -> Result<(), StoreError> {
            Ok(())
        }
        fn hidden_pairs(&self, _sources: &[Id], _q: &HiddenQuery) -> Result<Vec<HiddenPair>, StoreError> {
            Ok(Vec::new())
        }
        fn concept_hashes(&self) -> Result<HashMap<Id, u64>, StoreError> {
            Ok(HashMap::new())
        }
        fn put_concepts(&self, _put: Vec<(Id, u64, String, Vec<String>)>, _remove: Vec<Id>) -> Result<(), StoreError> {
            Ok(())
        }
        fn gist(&self, _id: Id, _hash: u64) -> Result<Option<String>, StoreError> {
            Ok(None)
        }
        fn put_gists(&self, _put: Vec<(Id, u64, String, String)>, _remove: Vec<Id>) -> Result<(), StoreError> {
            Ok(())
        }
        fn op(&self, id: &str) -> Result<Option<OpRecord>, StoreError> {
            Ok(self.0.lock().unwrap().ops.iter().find(|r| r.op.id == id).cloned())
        }
        fn ops_after(&self, rev: u64) -> Result<Vec<OpRecord>, StoreError> {
            Ok(self.0.lock().unwrap().ops.iter().filter(|r| r.rev > rev).cloned().collect())
        }
        fn readable_ops_after(&self, rev: u64) -> Result<Vec<OpRecord>, StoreError> {
            self.ops_after(rev)
        }
        fn conflicts_after(&self, rev: u64, keys: &[Key]) -> Result<Vec<String>, StoreError> {
            let g = self.0.lock().unwrap();
            Ok(g.ops
                .iter()
                .filter(|r| r.rev > rev && r.status == OpStatus::Done && r.op.undoes.is_empty())
                .filter(|r| r.op.changes.iter().any(|c| keys.contains(&c.key())))
                .map(|r| r.op.id.clone())
                .collect())
        }
        fn sessions(&self) -> Result<Vec<Session>, StoreError> {
            Ok(Vec::new())
        }
        fn messages(&self, _session: Id) -> Result<Vec<Message>, StoreError> {
            Ok(Vec::new())
        }
        fn last_reviews(&self) -> Result<Vec<Review>, StoreError> {
            Ok(Vec::new())
        }
        fn add_usage(&self, _usage: Usage) -> Result<(), StoreError> {
            Ok(())
        }
        fn backup_db(&self, _dest: &Path, _then: Box<dyn FnOnce() -> Result<(), String> + Send>) -> Result<(), StoreError> {
            Ok(())
        }
        fn last_usage(&self, _session: Id, _task: &str) -> Result<Option<Tokens>, StoreError> {
            Ok(None)
        }
        fn usage_days(&self, _days: u32) -> Result<Vec<UsageDay>, StoreError> {
            Ok(Vec::new())
        }
        fn import_file(&self, _file: Import) -> Result<String, StoreError> {
            Ok(String::new())
        }
        fn file_stems(&self) -> Result<HashMap<Id, String>, StoreError> {
            Ok(HashMap::new())
        }
        fn claim_stem(&self, _id: Id, title: &str) -> Result<String, StoreError> {
            Ok(title.to_string())
        }
        fn short_ids(&self, ids: &[Id]) -> Result<Vec<u32>, StoreError> {
            let mut g = self.0.lock().unwrap();
            Ok(ids
                .iter()
                .map(|&id| {
                    let at = g.short.iter().position(|x| *x == id).unwrap_or_else(|| {
                        g.short.push(id);
                        g.short.len() - 1
                    });
                    at as u32 + 1
                })
                .collect())
        }
        fn long_id(&self, n: u32) -> Result<Option<Id>, StoreError> {
            Ok(self.0.lock().unwrap().short.get((n as usize).wrapping_sub(1)).copied())
        }
        fn excerpts(&self, _book: Id) -> Result<Vec<(Id, Excerpt)>, StoreError> {
            Ok(Vec::new())
        }
        fn readings(&self) -> Result<Vec<(Id, String)>, StoreError> {
            Ok(Vec::new())
        }
        fn set_reading(&self, _book: Id, _position: &str) -> Result<(), StoreError> {
            Ok(())
        }
        fn map_views(&self) -> Result<Vec<MapView>, StoreError> {
            Ok(Vec::new())
        }
        fn map_view(&self, _map: &str) -> Result<Option<MapView>, StoreError> {
            Ok(None)
        }
        fn set_map_view(&self, _view: &MapView) -> Result<(), StoreError> {
            Ok(())
        }
        fn has_extract(&self, _hash: u64) -> Result<bool, StoreError> {
            Ok(false)
        }
        fn extract(&self, _hash: u64) -> Result<Vec<Page>, StoreError> {
            Ok(Vec::new())
        }
        fn extract_stamps(&self) -> Result<HashMap<String, FileStamp>, StoreError> {
            Ok(HashMap::new())
        }
        fn attachments(&self, _node: Option<Id>) -> Result<Vec<Attachment>, StoreError> {
            Ok(Vec::new())
        }
        fn take_attachment_dirty(&self) -> Vec<Id> {
            Vec::new()
        }
        fn attachment_hit(&self, _node: Id, _query: &str) -> Result<Option<(FilePage, String)>, StoreError> {
            Ok(None)
        }
        fn put_extract(&self, _name: &str, _stamp: FileStamp, _hash: u64, _pages: Option<Vec<Page>>) -> Result<(), StoreError> {
            Ok(())
        }
    }
}
