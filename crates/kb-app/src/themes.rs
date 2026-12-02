//! 主题文件在哪、怎么重新加载。层：内置默认 → 磁盘上的 default.toml（开发时改它也立即生效）→ 桌面风格（设置 `[look] style`，
//! kb_theme::STYLES）→ 字体设置生成的覆盖 → 用户 theme.toml。
//! 字体设置那一层是"由设置生成的主题覆盖"的唯一一处，程序不写主题文件；设置变了（设置页改 `fonts` 后调 `reload`）就重新合并、版本加一。

use std::path::PathBuf;

use kb_theme::Theme;
use toml::{Table, Value};

use crate::settings::{FontSettings, Look};

/// 磁盘上的 assets/：先找 exe 旁边的（便携版），没有再找编译时的仓库里的（开发时）。
/// 默认值本来就编进了三个程序（include_str!），所以只有"磁盘上改了立即生效"这一层要找它；找不到就不加这一层。
/// 仓库路径只在开发构建里编进去：发布版里它会把开发者的本机路径（含用户名）带进 exe。
fn assets_dir() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("assets"))).unwrap_or_default();
    #[cfg(any(debug_assertions, feature = "shots"))]
    if !beside.is_dir() {
        return PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"));
    }
    beside
}

#[derive(Clone)]
pub struct Files {
    /// 磁盘上的 default.toml。
    pub default: PathBuf,
    /// 用户 theme.toml。
    pub user: PathBuf,
    pub fonts: FontSettings,
    /// 桌面风格名（warm / cool / dark）。
    pub style: String,
}

impl Files {
    pub fn new(user: Option<PathBuf>, fonts: FontSettings, style: String) -> Self {
        let exe_dir: PathBuf = std::env::current_exe().ok().and_then(|p| p.parent().map(Into::into)).unwrap_or_default();
        let default = assets_dir().join("theme/default.toml");
        Self { default, user: user.unwrap_or_else(|| exe_dir.join("theme.toml")), fonts, style }
    }

    pub fn load(&self) -> Result<Theme, String> {
        let theme = kb_theme::load_tweaked(&[&self.default], &[kb_theme::style_layer(&self.style)], &|tokens| self.overlay(tokens), &[&self.user])?;
        kb_ui::parts::check_theme(&theme)?;
        Ok(theme)
    }

    /// 字体设置生成的覆盖层（只有 `[tokens]`）。默认设置生成空层，所以默认外观和没有这一层时完全一样。
    /// 选的字体放最前、主题原来的列表留在后面补缺字；字号倍数乘在字号阶 `t_*` 上；原值取前面几层合好的 tokens。
    fn overlay(&self, base: &Table) -> Result<Table, String> {
        let f = &self.fonts;
        let mut tokens = Table::new();
        for (token, name) in [("font_title", &f.title), ("font_serif", &f.body)].into_iter().filter(|(_, n)| !n.is_empty()) {
            // 字体 token 可以引别的 token（font_title = "$font_ui"），顺着引用取到真正的字体列表。
            let mut list = base.get(token).and_then(Value::as_str).ok_or(format!("主题没有字体 token {token}"))?;
            while let Some(next) = list.strip_prefix('$') {
                list = base.get(next).and_then(Value::as_str).ok_or(format!("主题没有字体 token {next}"))?;
            }
            tokens.insert(token.into(), Value::String(format!("'{name}', {list}")));
        }
        if f.size != 1.0 {
            for (k, v) in base.iter().filter(|(k, _)| k.starts_with("t_")) {
                let n = v.as_float().or(v.as_integer().map(|i| i as f64)).ok_or(format!("字号 token {k} 不是数"))?;
                tokens.insert(k.clone(), Value::Float(n * f.size));
            }
        }
        Ok(tokens)
    }

    /// 同一份文件换一种桌面风格（截图看冷灰、深色用）。
    #[cfg(feature = "shots")]
    pub fn with_style(&self, style: &str) -> Self {
        Self { style: style.into(), ..self.clone() }
    }

    /// 要盯着的文件（改了就热更新主题）。
    pub fn watched(&self) -> Vec<PathBuf> {
        vec![self.default.clone(), self.user.clone()]
    }

    /// 设置页改了字体或桌面（命令线程写完 settings.toml 发回的那一份）：换上新值，返回要不要重新加载。
    /// 用户字体文件只在开窗前装一次（kb_text::fonts::install），`files` 的变化下次启动才生效。
    pub fn set_look(&mut self, look: &Look) -> bool {
        let changed = self.style != look.style || self.fonts != look.fonts;
        self.style.clone_from(&look.style);
        self.fonts.clone_from(&look.fonts);
        changed
    }

    /// 在后台线程重新加载（解析整套 TOML 要几十毫秒，不能占界面线程）；好了调 done，由它把结果送回界面线程。
    pub fn reload_in_background(&self, done: impl FnOnce(Result<Theme, String>) + Send + 'static) {
        let files = self.clone();
        std::thread::spawn(move || done(files.load()));
    }
}

/// 后台加载好了：成功就换上（版本号加一），失败继续用旧的，错误写到日志（plan.md 5.5）。
pub fn swap_in(loaded: Result<Theme, String>, current: &mut Theme) {
    match loaded {
        Ok(mut t) => {
            t.version = current.version + 1;
            eprintln!("主题已更新 v{}", t.version);
            *current = t;
        }
        Err(e) => eprintln!("主题有错，继续用旧的: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fonts(title: &str, size: f64) -> FontSettings {
        FontSettings { title: title.into(), body: String::new(), files: vec![], size, choices: vec![], sizes: vec![] }
    }

    #[test]
    fn font_settings_layer_overrides_tokens_and_default_adds_nothing() {
        let base = Files::new(None, fonts("", 1.0), "warm".into()).load().unwrap();
        let set = Files::new(None, fonts("Foo", 2.0), "warm".into()).load().unwrap();
        assert!(set.tokens["font_title"].as_str().unwrap().starts_with("'Foo', 'PB Kai'"));
        let num = |v: &Value| v.as_float().or(v.as_integer().map(|i| i as f64)).unwrap();
        assert_eq!(num(&set.tokens["t_body"]), 2.0 * num(&base.tokens["t_body"]));
        assert_eq!(base.tokens["font_title"], kb_theme::load(&[]).unwrap().tokens["font_title"]);
    }
}
