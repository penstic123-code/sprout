//! 新对象的 id：ULID，按时间有序。

use kb_domain::Id;

pub fn new_id() -> Id {
    Id(ulid::Ulid::generate().0)
}

pub fn new_op_id() -> String {
    ulid::Ulid::generate().to_string()
}
