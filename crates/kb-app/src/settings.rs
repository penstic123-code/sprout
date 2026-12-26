//! kb-app 的设置：命令线程（ops.rs 的 Worker，经 `Ai`）读一次、持有一份，改了再读一次；
//! 整理定时器直接用这一份，界面拿到的是命令线程发来的 `Arc`（`Reply::Opened`），不自己读盘。
//! 命令层（kb-command）的设置由 vault.rs 在打开知识库时交给 Engine，不在这里。

use std::path::Path;

const LINK_DEFAULTS: &str = include_str!("../../../assets/link/defaults.toml");
const RENDER_DEFAULTS: &str = include_str!("../../../assets/render/defaults.toml");
const FONT_DEFAULTS: &str = include_str!("../../../assets/fonts/defaults.toml");
const LOOK_DEFAULTS: &str = include_str!("../../../assets/theme/look.toml");
const PEN_DEFAULTS: &str = include_str!("../../../assets/pen/defaults.toml");

/// 设置页写的几项（字体、桌面、画笔）：themes.rs 按 style、fonts 盖主题层，白板的笔开机取 pen。
#[derive(Clone, Debug)]
pub struct Look {
    /// `[look] style`：选哪张桌面（kb_theme::STYLES 的名字）。
    pub style: String,
    /// `[look] choices`：设置页列的桌面，[风格名, 名字]。
    pub styles: Vec<[String; 2]>,
    pub fonts: FontSettings,
    pub pen: PenSettings,
    /// `[recall] reveal`：闪卡复习怎么揭开答案，"flip" 翻面或 "tear" 撕封纸（recall_page/study.rs）。
    pub reveal: String,
    /// `[chat] width`：聊天面板拖出来的宽（逻辑像素），没拖过是 None（chat/mod.rs `side`）。
    pub chat_width: Option<f32>,
    /// `[toolbar] bar`：白板工具条上放哪些工具、什么顺序；没写过是 None（用默认，toolbar_set.rs）。
    pub toolbar: Option<Vec<String>>,
    /// `[reader] pick`：阅读页「选中即摘」开着没有（read_page/，默认关）。
    pub pick_take: bool,
    /// `[quick] hotkey`：系统全局速记快捷键（如 `"Ctrl+Alt+N"`，空串 = 关闭）。
    pub quick_hotkey: String,
    /// `[quick] choices`：设置页可选的速记快捷键，`[键串, 显示名]`。
    pub quick_choices: Vec<[String; 2]>,
    /// `[quick] close_tray`：点主窗关闭按钮时退到系统托盘常驻，保持全局速记可用。
    pub close_tray: bool,
    /// `[look] drag_marquee`：空白处左键拖动模式（false = 平移画布，true = 框选卡片）。
    pub drag_marquee: bool,
}

impl Look {
    /// 菜单展示和点击都使用同一份选项，避免自定义快捷键把后面的索引错开一位。
    pub fn quick_options(&self) -> Vec<[String; 2]> {
        let mut choices = self.quick_choices.clone();
        if !choices.iter().any(|[k, _]| *k == self.quick_hotkey) {
            let shown = if self.quick_hotkey.is_empty() { "关闭".into() } else { self.quick_hotkey.clone() };
            choices.insert(0, [self.quick_hotkey.clone(), shown]);
        }
        choices
    }

    pub fn load(vault: Option<&Path>) -> Result<Self, String> {
        let all = kb_settings::load(LOOK_DEFAULTS, vault)?;
        let style = all.get("look").and_then(|t| t.get("style")).and_then(|v| v.as_str()).map(str::to_string).ok_or("[look] style 要写文字")?;
        let styles = pairs(all.get("look").and_then(|t| t.get("choices")), "[look] choices")?;
        let reveal = all.get("recall").and_then(|t| t.get("reveal")).and_then(|v| v.as_str()).map(str::to_string).ok_or("[recall] reveal 要写文字")?;
        let chat_width = all.get("chat").and_then(|t| t.get("width")).and_then(|v| v.as_float()).map(|w| w as f32);
        let toolbar = all.get("toolbar").and_then(|t| t.get("bar")).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|k| k.as_str().map(str::to_string)).collect());
        let pick_take = all.get("reader").and_then(|t| t.get("pick")).and_then(|v| v.as_bool()).ok_or("[reader] pick 要写 true 或 false")?;
        let quick_hotkey = all.get("quick").and_then(|t| t.get("hotkey")).and_then(|v| v.as_str()).map(str::to_string).ok_or("[quick] hotkey 要写文字")?;
        let quick_choices = pairs(all.get("quick").and_then(|t| t.get("choices")), "[quick] choices")?;
        let close_tray = all.get("quick").and_then(|t| t.get("close_tray")).and_then(|v| v.as_bool()).ok_or("[quick] close_tray 要写 true 或 false")?;
        let drag_marquee = all.get("look").and_then(|t| t.get("drag_marquee")).and_then(|v| v.as_bool()).unwrap_or(false);
        Ok(Self { style, styles, fonts: FontSettings::load(vault)?, pen: PenSettings::load(vault)?, reveal, chat_width, toolbar, pick_take, quick_hotkey, quick_choices, close_tray, drag_marquee })
    }

    /// 坏的用户设置退回默认并写日志：样子不能因为一个写错的名字起不来。
    pub fn load_or_default(vault: Option<&Path>) -> Self {
        Self::load(vault).unwrap_or_else(|e| {
            eprintln!("外观设置有错，用默认: {e}");
            Self::load(None).expect("默认外观设置")
        })
    }
}

/// 画笔设置 `[pen]`：白板开机时的笔和颜色（设置页"画笔"一节写；笔的弹出小纸里临时换的不写回）。
#[derive(Clone, Debug)]
pub struct PenSettings {
    /// `default_brush`：assets/draw.toml brushes 里的名字。
    pub brush: String,
    /// `default_color`：色板名；"ink" = 画笔自己的墨色。
    pub color: String,
}

impl PenSettings {
    fn load(vault: Option<&Path>) -> Result<Self, String> {
        let all = kb_settings::load(PEN_DEFAULTS, vault)?;
        let text = |k: &str| all.get("pen").and_then(|t| t.get(k)).and_then(|v| v.as_str()).map(str::to_string).ok_or(format!("[pen] {k} 要写文字"));
        Ok(Self { brush: text("default_brush")?, color: text("default_color")? })
    }

    /// 白板的笔用的颜色：墨色写成 None（画笔自己的颜色）。
    pub fn color(&self) -> Option<String> {
        Some(self.color.clone()).filter(|c| c != "ink")
    }
}

/// 标题自动链接 `[link]`：门槛给白板的后台缓存（卡面、编辑页、聚焦看、聊天栏都用那一份，kb-domain mention.rs），预览行数给聊天栏（chat/links.rs）。
#[derive(Clone, Debug)]
pub struct LinkSettings {
    pub rule: kb_domain::LinkRule,
    pub preview_lines: usize,
}

/// 字体设置 `[fonts]`（themes.rs 生成主题覆盖、surface 注册用户字体用）。
#[derive(Clone, Debug, PartialEq)]
pub struct FontSettings {
    pub title: String,
    pub body: String,
    pub files: Vec<String>,
    pub size: f64,
    /// 设置页列的字体：[族名, 名字]；第一项当"没选"。
    pub choices: Vec<[String; 2]>,
    /// 设置页的字号几档：（显示名, 倍数）。
    pub sizes: Vec<(String, f64)>,
}

/// 设置里的 `[[名, 显示名], ...]` 列表（设置页的选项）。
fn pairs(v: Option<&toml::Value>, what: &str) -> Result<Vec<[String; 2]>, String> {
    let bad = || format!("{what} 要写 [[名字, 显示名], ...]");
    v.and_then(|v| v.as_array()).ok_or_else(bad)?.iter().map(|p| match p.as_array().map(|a| a.iter().map(|x| x.as_str()).collect::<Vec<_>>()).as_deref() {
        Some([Some(a), Some(b)]) => Ok([a.to_string(), b.to_string()]),
        _ => Err(bad()),
    }).collect()
}

impl FontSettings {
    pub fn load(vault: Option<&Path>) -> Result<Self, String> {
        let all = kb_settings::load(FONT_DEFAULTS, vault)?;
        let f = all.get("fonts").and_then(|t| t.as_table()).ok_or("缺 [fonts]")?;
        let text = |k: &str| f.get(k).and_then(|v| v.as_str()).map(str::to_string).ok_or(format!("[fonts] {k} 要写文字"));
        let files = f.get("files").and_then(|v| v.as_array()).ok_or("[fonts] files 要写列表")?;
        let files = files.iter().map(|v| v.as_str().map(str::to_string).ok_or("[fonts] files 里要写文件名")).collect::<Result<_, _>>()?;
        let size = f.get("size").and_then(|v| v.as_float().or(v.as_integer().map(|i| i as f64))).filter(|s| *s > 0.0).ok_or("[fonts] size 要写大于 0 的数")?;
        let bad = || "[fonts] sizes 要写 [[显示名, 倍数], ...]".to_string();
        let sizes = f.get("sizes").and_then(|v| v.as_array()).ok_or_else(bad)?.iter().map(|p| match p.as_array().map(Vec::as_slice) {
            Some([name, step]) => name.as_str().zip(step.as_float().or(step.as_integer().map(|i| i as f64))).map(|(n, s)| (n.to_string(), s)).ok_or_else(bad),
            _ => Err(bad()),
        }).collect::<Result<_, _>>()?;
        Ok(Self { title: text("title")?, body: text("body")?, files, size, choices: pairs(f.get("choices"), "[fonts] choices")?, sizes })
    }

    /// 读用户加的字体文件（`<知识库>/.kb/fonts/` 下）。读不了的跳过并写日志：文件是用户手放的，不能因为一个坏文件起不来。
    pub fn read_files(&self, vault: &Path) -> Vec<Vec<u8>> {
        let dir = vault.join(".kb/fonts");
        self.files.iter().filter_map(|f| std::fs::read(dir.join(f)).map_err(|e| eprintln!("字体文件 {f} 读不了：{e}")).ok()).collect()
    }
}

/// 渲染设置 `[render]`（surface.rs、shots.rs 建位图缓存时用）。
#[derive(Clone, Debug)]
pub struct RenderSettings {
    pub image_cache_mb: usize,
}

impl RenderSettings {
    /// 坏的用户设置退回默认并写日志：渲染不能因为一个数字起不来。
    pub fn load(vault: Option<&Path>) -> Self {
        let read = |v| -> Result<Self, String> {
            let all = kb_settings::load(RENDER_DEFAULTS, v)?;
            let n = all.get("render").and_then(|t| t.get("image_cache_mb")).and_then(|v| v.as_integer()).filter(|n| *n > 0).ok_or("[render] image_cache_mb 要写大于 0 的整数")?;
            Ok(Self { image_cache_mb: n as usize })
        };
        read(vault).unwrap_or_else(|e| {
            eprintln!("渲染设置有错，用默认: {e}");
            read(None).expect("默认渲染设置")
        })
    }

    pub fn image_cache_bytes(&self) -> usize {
        self.image_cache_mb << 20
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub ai: kb_ai::Settings,
    pub link: LinkSettings,
    /// 画笔小纸里调过的（`[pen]`，pen.rs）。
    pub pen: crate::pen::Pen,
    /// 设置页写的字体、桌面、画笔（读不懂时退回默认，不拖垮 AI 设置）。
    pub look: Look,
}

/// 没有知识库时的自动链接门槛（离屏截图、测速）：和打开知识库时同一个默认文件。
#[cfg(feature = "shots")] // 只有截图用
pub fn default_link() -> kb_domain::LinkRule {
    Settings::load(None).expect("[link] 默认设置").link.rule
}

impl Settings {
    /// 知识库文件夹里的 `settings.toml` 叠在默认值上；vault 为 None 只用默认。
    pub fn load(vault: Option<&Path>) -> Result<Self, String> {
        let all = kb_settings::load(LINK_DEFAULTS, vault)?;
        let get = |k: &str| all.get("link").and_then(|t| t.get(k)).and_then(|v| v.as_integer()).unwrap_or(1).max(1) as usize;
        let rule = kb_domain::LinkRule { min_chars: get("min_chars"), min_latin: get("min_latin"), common: get("common") };
        let link = LinkSettings { rule, preview_lines: get("preview_lines") };
        Ok(Self { ai: kb_ai::Settings::load(vault)?, link, pen: crate::pen::Pen::read(&all), look: Look::load_or_default(vault) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_look_reads_close_tray_true() {
        let look = Look::load(None).expect("默认外观设置");
        assert!(look.close_tray);
        assert!(!look.drag_marquee);
        assert_eq!(look.quick_hotkey, "Ctrl+Alt+N");
        let choices = look.quick_options();
        assert_eq!(choices[0][0], look.quick_hotkey);
        assert!(choices.iter().any(|[key, _]| key == "Alt+Space"));
        let custom = Look { quick_hotkey: "Ctrl+Alt+Q".into(), ..look };
        assert_eq!(custom.quick_options()[0][0], "Ctrl+Alt+Q");
        assert_eq!(custom.quick_options()[1..], choices);
    }
}
