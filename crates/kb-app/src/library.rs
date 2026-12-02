//! 用哪个知识库（design/library.md）：第一次打开用教程库，之后记住上一次开的；新建自己的库、打开别处的库、切换最近的库。
//! 记的东西放在程序级的状态文件夹（和检索模型同一处，不在任何库里）：`libraries.toml` 里 `last` 和 `recent`。
//! 命令行给了文件夹（快捷方式、截图、测速）是临时用一下：不读也不写这份记录。
//! 切换 = 写下新的 `last`，请外壳关窗口，退出后干净地重新启动（`relaunch`）：一个进程只开一个库，
//! 存储、检索、取文字、命令线程都认启动时那一个，进程内热切换要把它们全拆了再接，不如重启简单、也不会漏。

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use crate::brand::{OWN, TUTORIAL};
/// 记录文件名；最近列表留几个（一条朴素的上限，列表只是个快捷方式，更早的从"打开库…"找）。
const FILE: &str = "libraries.toml";
const MAX_RECENT: usize = 5;
/// 重启后的新进程等旧进程放开库的最长时间（秒）。
pub const RELAUNCH_WAIT: u32 = 10;

/// 程序级状态文件夹：Windows 是 `%APPDATA%\knowledge-engine`，macOS 是 `~/Library/Application Support/knowledge-engine`。
pub fn state_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(home).join("knowledge-engine")
}

/// 默认的库放在用户的家目录，不放"文档"：Windows 11 的 OneDrive、macOS 的 iCloud 常把"文档"同步走，
/// SQLite 的 WAL 和锁文件被同步软件抢着读写会出锁错误、冲突副本；家目录默认哪边都不同步，又好找。
pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_default()
}

pub fn tutorial_folder(home: &Path) -> PathBuf {
    home.join(TUTORIAL)
}

/// 自己的库放哪：`Sprout`，已经有了就 `Sprout 2`、`Sprout 3`……
pub fn own_folder(home: &Path) -> PathBuf {
    std::iter::once(home.join(OWN)).chain((2..).map(|n| home.join(format!("{OWN} {n}")))).find(|p| !p.exists()).expect("数字用不完")
}

/// 记住的库：上一次开的、最近开过的（新的在前，不重复）。
#[derive(Default, Debug, PartialEq)]
pub struct Libraries {
    pub last: Option<PathBuf>,
    pub recent: Vec<PathBuf>,
    /// 等着在下次启动、库还关着时挪：（库，目标的上级文件夹）。启动时先取走再做，挪不成也不会每次重试。
    pub moving: Option<(PathBuf, PathBuf)>,
}

impl Libraries {
    /// 读不到或读坏了当没记过：记录只是方便，不值得为它挡住启动。
    pub fn load(state: &Path) -> Libraries {
        let table: toml::Table = std::fs::read_to_string(state.join(FILE)).ok().and_then(|t| t.parse().ok()).unwrap_or_default();
        let path = |v: &toml::Value| v.as_str().map(PathBuf::from);
        Libraries {
            last: table.get("last").and_then(path),
            recent: table.get("recent").and_then(|r| r.as_array()).into_iter().flatten().filter_map(path).collect(),
            moving: table.get("moving").and_then(|m| m.as_table()).and_then(|m| Some((m.get("from").and_then(path)?, m.get("to").and_then(path)?))),
        }
    }

    fn save(&self, state: &Path) -> Result<(), String> {
        let text = |p: &Path| toml::Value::String(p.to_string_lossy().into_owned());
        let mut table = toml::Table::new();
        if let Some((from, to)) = &self.moving {
            table.insert("moving".into(), toml::Value::Table([("from".to_string(), text(from)), ("to".to_string(), text(to))].into_iter().collect()));
        }
        if let Some(l) = &self.last {
            table.insert("last".into(), text(l));
        }
        table.insert("recent".into(), toml::Value::Array(self.recent.iter().map(|p| text(p)).collect()));
        // 先写临时文件再改名：写到一半断电或被杀，留下的仍是完整的旧记录，不会读成空的"没记过"。
        let (file, tmp) = (state.join(FILE), state.join(format!("{FILE}.tmp")));
        std::fs::create_dir_all(state)
            .and_then(|()| std::fs::write(&tmp, table.to_string()))
            .and_then(|()| std::fs::rename(&tmp, &file))
            .map_err(|e| format!("记不下上次开的库：{e}"))
    }

    /// 开了这个库：它成为上一次开的，排到最近列表最前。
    pub fn remember(&mut self, folder: &Path) {
        self.recent.retain(|p| p != folder);
        self.recent.insert(0, folder.to_path_buf());
        self.recent.truncate(MAX_RECENT);
        self.last = Some(folder.to_path_buf());
    }

    /// 挪库成了：记录里的旧路径换成新路径（最近列表、上次开的）。
    fn relocated(&mut self, from: &Path, to: &Path) {
        let swap = |p: &PathBuf| if p == from { to.to_path_buf() } else { p.clone() };
        self.last = self.last.as_ref().map(swap);
        let mut recent: Vec<PathBuf> = Vec::new();
        for p in self.recent.iter().map(swap) {
            if !recent.contains(&p) {
                recent.push(p);
            }
        }
        self.recent = recent;
    }

    /// 切换菜单里列的：还在的、不是眼下这个的。
    pub fn others(&self, current: Option<&Path>) -> Vec<PathBuf> {
        self.recent.iter().filter(|p| Some(p.as_path()) != current && p.is_dir()).cloned().collect()
    }
}

fn empty_or_missing(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|mut it| it.next().is_none()) || !dir.exists()
}

/// 启动时开哪个库：记住的上一次（还在的话），否则教程库；教程库还没建就先建出来。
/// 记下它，供下次启动和最近列表用。`state`、`home` 由调用方给，测试用临时文件夹。
/// `patient`：重启的新进程，旧进程可能还占着库，挪库时多等一会儿（同 `open_or_exit`）。
/// 记住的库找不到（拔了的盘、挪走了）时仍开教程库，同时回一句提示点名那个库，免得以为笔记没了；
/// 这时不改 `last`，盘插回去下次又能开到它。
pub fn startup(state: &Path, home: &Path, patient: bool) -> Result<(PathBuf, Option<String>), String> {
    let mut libs = Libraries::load(state);
    let moved = libs.moving.take().map(|(from, parent)| finish_move(state, &mut libs, &from, &parent, patient));
    let tutorial = tutorial_folder(home);
    // 教程库被删了不算"找不到"：下面照常重建，记录照常更新。
    let missing = libs.last.clone().filter(|p| !p.is_dir() && *p != tutorial);
    let folder = if missing.is_some() { tutorial.clone() } else { libs.last.clone().unwrap_or_else(|| tutorial.clone()) };
    if folder == tutorial && empty_or_missing(&folder) {
        build_tutorial(&folder)?;
    }
    let lost = missing.is_some();
    let notice = moved.or_else(|| missing.map(|p| format!("找不到知识库「{}」，先打开了{TUTORIAL}", p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned()))));
    if !lost {
        libs.remember(&folder);
        // 记不下不挡着打开：下次启动回到教程库而已。
        libs.save(state).unwrap_or_else(|e| eprintln!("{e}"));
    }
    Ok((folder, notice))
}

/// 启动时做记下的挪库（库此刻没人开）：先把"要挪"从记录里清掉再动手，成了换路径，败了原库不动；回一句状态条的话。
fn finish_move(state: &Path, libs: &mut Libraries, from: &Path, parent: &Path, patient: bool) -> String {
    libs.save(state).unwrap_or_else(|e| eprintln!("{e}"));
    match crate::library_move::move_library(from, parent, if patient { RELAUNCH_WAIT } else { 0 }) {
        Ok(to) => {
            libs.relocated(from, &to);
            libs.save(state).unwrap_or_else(|e| eprintln!("{e}"));
            format!("已移到 {}", to.display())
        }
        Err(e) => format!("没能移动知识库：{e}"),
    }
}

/// 在空文件夹里建教程库；建到一半出错就把这个本来是空的文件夹清掉，下次重来。
fn build_tutorial(folder: &Path) -> Result<(), String> {
    let (vault, engine) = crate::vault::open(folder, false)?;
    let built = kb_tutorial::run(&engine);
    drop((engine, vault));
    built.map(|_| ()).inspect_err(|_| _ = std::fs::remove_dir_all(folder)).map_err(|e| format!("教程库没建成：{e}"))
}

/// 新建一个自己的空库（家目录里的 `Sprout`），回它的路径。
pub fn create_own(home: &Path) -> Result<PathBuf, String> {
    let folder = own_folder(home);
    std::fs::create_dir_all(&folder).map_err(|e| format!("建不出 {}：{e}", folder.display()))?;
    Ok(folder)
}

static RELAUNCH: AtomicBool = AtomicBool::new(false);

/// 换到这个库：记下，请外壳关窗口（window.rs 每轮看 `pending`），退出后 `relaunch`。
/// 记下要换的库并请外壳重启；记不下就不重启，错误交给调用的页面说出来（发行版没有控制台）。
pub fn switch(folder: &Path) -> Result<(), String> {
    let state = state_dir();
    let mut libs = Libraries::load(&state);
    libs.remember(folder);
    libs.save(&state)?;
    RELAUNCH.store(true, Ordering::Relaxed);
    Ok(())
}

/// 把当前库挪到 `parent` 里：先当场查目标行不行（库外、不是原地），再记下要挪并请外壳重启，
/// 新进程在打开库之前动手（`startup`）。窗口关闭路径会等进行中的备份做完、放开库，所以挪的时候库一定是关着的。
pub fn request_move(current: &Path, parent: &Path) -> Result<(), String> {
    crate::library_move::destination(current, parent)?;
    let state = state_dir();
    let mut libs = Libraries::load(&state);
    libs.moving = Some((current.to_path_buf(), parent.to_path_buf()));
    libs.save(&state)?;
    RELAUNCH.store(true, Ordering::Relaxed);
    Ok(())
}

pub fn pending() -> bool {
    RELAUNCH.load(Ordering::Relaxed)
}

/// 窗口关了之后：要换库就再起一个自己（不带文件夹，启动时读到刚记下的 `last`）。
/// `--relaunch` 让新进程等旧进程放开库；失败就留着，用户再点程序图标即可。
pub fn relaunch() {
    if !pending() {
        return;
    }
    let started = std::env::current_exe().and_then(|exe| relaunch_command(&exe).spawn());
    if let Err(e) = started {
        eprintln!("没能重新打开程序：{e}");
    }
}

/// 起自己的命令。从 `.app` 里跑的程序（exe 在 `Sprout.app/Contents/MacOS/` 下）要经系统的 `open` 重新打开整个 .app，
/// 这样 Dock 图标、前台激活都正常（直接起里面的可执行文件会像命令行程序一样没有窗口焦点）；`-n` 开新实例，旧的这时还没退完。
fn relaunch_command(exe: &Path) -> std::process::Command {
    let bundle = exe.ancestors().nth(3).filter(|b| cfg!(target_os = "macos") && b.extension().is_some_and(|e| e == "app"));
    match bundle {
        Some(app) => {
            let mut c = std::process::Command::new("open");
            c.arg("-n").arg(app).args(["--args", "--relaunch"]);
            c
        }
        None => {
            let mut c = std::process::Command::new(exe);
            c.arg("--relaunch");
            c
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kb-library-{name}-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn records_round_trip_newest_first_and_capped() {
        let state = temp("state");
        let mut libs = Libraries::default();
        for n in 0..8 {
            libs.remember(&state.join(format!("lib{n}")));
        }
        libs.remember(&state.join("lib5"));
        libs.save(&state).unwrap();
        let back = Libraries::load(&state);
        assert_eq!(back, libs);
        assert_eq!(back.recent.len(), MAX_RECENT);
        assert_eq!(back.recent[0], state.join("lib5"));
        assert_eq!(back.last, Some(state.join("lib5")));
        _ = std::fs::remove_dir_all(&state);
    }

    #[test]
    fn save_leaves_no_temp_file() {
        let state = temp("atomic");
        let mut libs = Libraries::default();
        libs.remember(&state.join("a"));
        libs.save(&state).unwrap();
        assert!(!state.join(format!("{FILE}.tmp")).exists());
        assert_eq!(Libraries::load(&state), libs);
        _ = std::fs::remove_dir_all(&state);
    }

    #[test]
    fn own_library_gets_a_number_when_taken() {
        let docs = temp("docs");
        assert_eq!(create_own(&docs).unwrap(), docs.join("Sprout"));
        assert_eq!(create_own(&docs).unwrap(), docs.join("Sprout 2"));
        assert_eq!(create_own(&docs).unwrap(), docs.join("Sprout 3"));
        _ = std::fs::remove_dir_all(&docs);
    }

    #[test]
    fn first_start_builds_the_tutorial_then_remembers_the_last_library() {
        let (state, docs) = (temp("first-state"), temp("first-docs"));
        let (first, notice) = startup(&state, &docs, false).unwrap();
        assert_eq!(notice, None);
        assert_eq!(first, docs.join(TUTORIAL));
        assert!(std::fs::read_dir(&first).unwrap().next().is_some(), "教程库没建出来");
        // 之后开着自己的库退出，下次回到它；教程库不再重建。
        let own = create_own(&docs).unwrap();
        let mut libs = Libraries::load(&state);
        libs.remember(&own);
        libs.save(&state).unwrap();
        assert_eq!(startup(&state, &docs, false).unwrap(), (own.clone(), None));
        // 记住的库被删了：回教程库（还在，不动它），并点名说那个库找不到；记录里的 last 不改。
        std::fs::remove_dir_all(&own).unwrap();
        let (back, notice) = startup(&state, &docs, false).unwrap();
        assert_eq!(back, first);
        assert!(notice.is_some_and(|n| n.contains("Sprout")), "该提示找不到哪个库");
        assert_eq!(Libraries::load(&state).last, Some(own));
        _ = std::fs::remove_dir_all(&state);
        _ = std::fs::remove_dir_all(&docs);
    }

    #[test]
    fn startup_performs_a_recorded_move_and_opens_the_new_place() {
        let (state, docs, to) = (temp("mv-state"), temp("mv-docs"), temp("mv-to"));
        let own = create_own(&docs).unwrap();
        std::fs::write(own.join("a.md"), "x").unwrap();
        let mut libs = Libraries::default();
        libs.remember(&own);
        libs.moving = Some((own.clone(), to.clone()));
        libs.save(&state).unwrap();
        let (folder, notice) = startup(&state, &docs, false).unwrap();
        let moved = std::fs::canonicalize(&to).unwrap().join("Sprout");
        assert_eq!(std::fs::canonicalize(&folder).unwrap(), moved);
        assert!(notice.is_some_and(|n| n.starts_with("已移到")));
        assert!(!own.exists() && folder.join("a.md").exists());
        let back = Libraries::load(&state);
        assert_eq!((back.moving, back.recent), (None, vec![folder]));
        for d in [&state, &docs, &to] {
            _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn a_deleted_tutorial_is_rebuilt_without_a_not_found_notice() {
        let (state, docs) = (temp("tut-state"), temp("tut-docs"));
        let (tutorial, _) = startup(&state, &docs, false).unwrap();
        std::fs::remove_dir_all(&tutorial).unwrap();
        let (folder, notice) = startup(&state, &docs, false).unwrap();
        assert_eq!((folder.as_path(), notice), (tutorial.as_path(), None));
        assert!(std::fs::read_dir(&tutorial).unwrap().next().is_some(), "教程库没重建");
        assert_eq!(Libraries::load(&state).last, Some(tutorial));
        _ = std::fs::remove_dir_all(&state);
        _ = std::fs::remove_dir_all(&docs);
    }
}
