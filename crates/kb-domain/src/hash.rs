//! 存下来的哈希：FNV-1a 64 位，全程序只此一份（结果不许变，值写在文件和数据库里）。

/// 正文的内容版本：FNV-1a 64 位，十六进制。不用标准库的哈希，因为它不保证跨版本稳定，而这个值写在文件里。
pub fn body_version(body: &str) -> String {
    format!("{:016x}", fnv64(body))
}

/// FNV-1a 64 位：存下来的哈希（正文版本、块哈希、附件内容哈希）都用它，所以只此一份，结果不许变。
pub fn fnv64(s: &str) -> u64 {
    fnv64_bytes(s.as_bytes())
}

/// 同一个哈希，算任意字节（附件文件的内容哈希，`extract` 表按它存）。
pub fn fnv64_bytes(b: &[u8]) -> u64 {
    fnv64_parts(&[b])
}

/// 几段字节接起来的哈希，结果同 `fnv64_bytes(拼好的)`，但不拼：大文件（投递口收下的视频）不必为了算哈希再复制一份。
pub fn fnv64_parts(parts: &[&[u8]]) -> u64 {
    parts.iter().flat_map(|p| p.iter()).fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}
