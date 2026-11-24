//! 主题文件在哪、怎么重新加载。层：内置默认 → 磁盘上的 default.toml（开发时改它也立即生效）→ 风格（--style）→ 用户 theme.toml。

use std::path::PathBuf;

use kb_theme::Theme;

/// 磁盘上的 assets/：先找 exe 旁边的（便携版），没有再找编译时的仓库里的（开发时）。
/// 默认值本来就编进了三个程序（include_str!），所以只有"磁盘上改了立即生效"这一层要找它；找不到就不加这一层。
fn assets_dir() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("assets")));
    beside.filter(|d| d.is_dir()).unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets")))
}

pub struct Files {
    /// [磁盘上的 default.toml, 用户 theme.toml]
    pub layers: Vec<PathBuf>,
    /// 内置风格名（kb_theme::STYLES），盖在 default 上、用户文件下。
    pub style: Option<String>,
}

impl Files {
    pub fn new(user: Option<PathBuf>, style: Option<String>) -> Self {
        let exe_dir: PathBuf = std::env::current_exe().ok().and_then(|p| p.parent().map(Into::into)).unwrap_or_default();
        let default = assets_dir().join("theme/default.toml");
        Self { layers: vec![default, user.unwrap_or_else(|| exe_dir.join("theme.toml"))], style }
    }

    pub fn load(&self) -> Result<Theme, String> {
        let paths: Vec<_> = self.layers.iter().map(PathBuf::as_path).collect();
        kb_theme::load_styled(&paths[..1], self.style.as_deref(), &paths[1..])
    }

    /// 重新加载：成功就换上（版本号加一），失败继续用旧的，错误写到日志（plan.md 5.5）。
    pub fn reload(&self, current: &mut Theme) {
        match self.load() {
            Ok(mut t) => {
                t.version = current.version + 1;
                eprintln!("主题已更新 v{}", t.version);
                *current = t;
            }
            Err(e) => eprintln!("主题有错，继续用旧的: {e}"),
        }
    }
}
