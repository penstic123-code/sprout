//! 命令行参数：一张表（`OPTS`）列出每个开关带几个值，解析、认文件夹都按这张表走。
//! 不在表里的 `--xxx` 直接报错退出（以前它会被当成知识库文件夹）。新加开关只在表里加一行。

use std::path::PathBuf;

/// （开关, 后面跟几个值）。`--shots`、`--bench` 这类离屏开关只在带 `shots` 功能的构建里有（Cargo.toml `[features]`）。
const OPTS: &[(&str, usize)] = &[
    ("--empty", 0),
    ("--relaunch", 0),
    ("--close", 1),
    ("--theme", 1),
    ("--style", 1),
    #[cfg(feature = "shots")]
    ("--fake", 0),
    #[cfg(feature = "shots")]
    ("--nodes", 1),
    #[cfg(feature = "shots")]
    ("--bench", 0),
    #[cfg(feature = "shots")]
    ("--map", 0),
    #[cfg(feature = "shots")]
    ("--map-shots", 1),
    #[cfg(feature = "shots")]
    ("--shots", 2),
];

pub struct Cli {
    /// 知识库文件夹：第一个不是开关、也不是开关的值的参数。
    pub folder: Option<PathBuf>,
    given: Vec<(&'static str, Vec<String>)>,
}

impl Cli {
    pub fn parse() -> Self {
        Self::from(std::env::args().skip(1).collect()).unwrap_or_else(|msg| {
            eprintln!("{msg}");
            std::process::exit(2)
        })
    }

    fn from(args: Vec<String>) -> Result<Self, String> {
        let (mut folder, mut given) = (None, Vec::new());
        let mut it = args.into_iter();
        while let Some(a) = it.next() {
            if !a.starts_with("--") {
                folder.get_or_insert(a.into());
                continue;
            }
            let &(name, n) = OPTS.iter().find(|(o, _)| *o == a).ok_or_else(|| format!("没有这个开关：{a}（见 main.rs 开头）"))?;
            let values: Vec<String> = it.by_ref().take(n).collect();
            if values.len() < n {
                return Err(format!("{name} 后面要跟 {n} 个值"));
            }
            given.push((name, values));
        }
        Ok(Self { folder, given })
    }

    pub fn has(&self, name: &str) -> bool {
        self.given.iter().any(|(n, _)| *n == name)
    }

    /// 开关的值（一个值的开关取第一个）。
    pub fn value(&self, name: &str) -> Option<&str> {
        self.values(name).and_then(|v| v.first()).map(String::as_str)
    }

    pub fn values(&self, name: &str) -> Option<&[String]> {
        self.given.iter().find(|(n, _)| *n == name).map(|(_, v)| v.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, String> {
        Cli::from(args.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn style_value_is_not_the_folder() {
        let c = parse(&["--style", "dark", "vault"]).unwrap();
        assert_eq!(c.folder.as_ref().unwrap().to_str(), Some("vault"));
        assert_eq!(c.value("--style"), Some("dark"));
    }

    #[test]
    fn unknown_switch_and_missing_value_fail() {
        assert!(parse(&["--nope"]).is_err());
        assert!(parse(&["--close"]).is_err());
    }
}
