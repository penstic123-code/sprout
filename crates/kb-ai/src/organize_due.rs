//! 今天该不该整理：纯函数 + 上次整理的日期记在库里（`.kb/organize-last`，一个整数：从 1970-01-01 起的第几天）。
//! 另记上次整理完时的快照版本号（`.kb/organize-rev`）：整理只看这之后新建或改过的卡。
//! 日期和时刻由调用方（界面的定时器）按本地时间给，这里不读时钟，所以好测，也不用管时区。

use std::{fs, path::Path};

use crate::settings::OrganizeSettings;

const FILE: &str = ".kb/organize-last";
const REV_FILE: &str = ".kb/organize-rev";

/// 设了整理时刻、今天还没整理过、而且现在已经过了那个时刻。
/// `today`：本地日期（第几天）；`minute_now`：本地时间，从 0 点起的分钟数。
pub fn due(s: &OrganizeSettings, last_day: Option<i64>, today: i64, minute_now: u32) -> bool {
    s.minute().is_some_and(|at| minute_now >= at && last_day.is_none_or(|d| d < today))
}

pub fn last_run(vault: &Path) -> Option<i64> {
    fs::read_to_string(vault.join(FILE)).ok()?.trim().parse().ok()
}

pub fn mark_run(vault: &Path, today: i64) -> Result<(), String> {
    fs::write(vault.join(FILE), today.to_string()).map_err(|e| e.to_string())
}

pub fn last_rev(vault: &Path) -> Option<u64> {
    fs::read_to_string(vault.join(REV_FILE)).ok()?.trim().parse().ok()
}

pub fn mark_rev(vault: &Path, rev: u64) -> Result<(), String> {
    fs::write(vault.join(REV_FILE), rev.to_string()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(time: &str) -> OrganizeSettings {
        OrganizeSettings { time: time.into(), ..crate::Settings::load(None).expect("默认设置").organize }
    }

    #[test]
    fn once_a_day_after_the_time() {
        let s = at("09:30");
        assert!(!due(&at(""), None, 10, 600), "没设时刻就是关");
        assert!(!due(&s, None, 10, 569), "还没到点");
        assert!(due(&s, None, 10, 570), "到点且没跑过");
        assert!(due(&s, Some(9), 10, 900), "上次是昨天");
        assert!(!due(&s, Some(10), 10, 900), "今天已经跑过");
    }
}
