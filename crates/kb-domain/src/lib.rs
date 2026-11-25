//! 类型和纯规则。不依赖任何内部 crate，不碰 GPU、数据库、异步（plan.md 2.1、2.2）。

pub mod block;
pub mod change;
pub mod chat;
pub mod component;
pub mod id;
pub mod instance;
pub mod link;
pub mod node;
pub mod note;
pub mod progress;
pub mod relation_board;
pub mod region;
pub mod relation;
pub mod replay;
pub mod retrieval;
pub mod snapshot;
pub mod store;
pub mod shape;
pub mod stroke;
pub mod title_link;

pub use id::Id;
pub use instance::Instance;
pub use node::{Node, Status};
pub use region::Region;
pub use relation::{body_version, Relation, RelationKind, RelationStatus, Source};
pub use retrieval::{text_hits, BlockVec, Hit, Retriever, SearchMode, VectorStore};
pub use snapshot::Snapshot;
pub use replay::{region_view, rewind, RegionView};
pub use block::Block;
pub use change::{invert_all, Change, Key};
pub use chat::{Message, Role, Session};
pub use note::{Note, Props};
pub use component::Component;
pub use stroke::Stroke;
pub use title_link::TitleLinks;
pub use store::{Actor, OpRecord, OpStatus, Operation, Store, StoreError};
