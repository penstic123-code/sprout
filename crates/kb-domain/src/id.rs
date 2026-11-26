//! 身份：ULID（128 位）。节点、实例、区域都用它；文本形式是 26 位 Crockford base32，
//! 和 Markdown frontmatter 里的 `id:` 一致（plan.md 3.2）。

use std::{fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct Id(pub u128);

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

impl Id {
    /// 创建时间（Unix 毫秒）：ULID 前 48 位，不另存。
    pub fn millis(self) -> u64 {
        (self.0 >> 80) as u64
    }

    /// 低 64 位异或高 64 位：给画面用的稳定种子（手绘抖动、动效表的 key）。
    pub fn seed(self) -> u64 {
        (self.0 as u64) ^ ((self.0 >> 64) as u64)
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = [0u8; 26];
        for (i, c) in s.iter_mut().enumerate() {
            *c = ALPHABET[((self.0 >> (125 - 5 * i)) & 31) as usize];
        }
        f.write_str(std::str::from_utf8(&s).expect("字母表是 ASCII"))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct BadId;

impl FromStr for Id {
    type Err = BadId;
    fn from_str(s: &str) -> Result<Self, BadId> {
        if s.len() != 26 {
            return Err(BadId);
        }
        s.bytes().try_fold(0u128, |acc, b| {
            let v = ALPHABET.iter().position(|&a| a == b.to_ascii_uppercase()).ok_or(BadId)?;
            // 第一位只能是 0–7，否则超出 128 位。
            acc.checked_mul(32).map(|a| a | v as u128).ok_or(BadId)
        })
        .map(Id)
    }
}

impl Serialize for Id {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(|_| serde::de::Error::custom("不是合法的 ULID"))
    }
}
