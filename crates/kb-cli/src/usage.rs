//! `kb <知识库> usage [--days N]`：按任务、模型汇总模型用量（design/tokens.md 第 7 节），默认最近 7 天。
//! 每组一行：请求数、总输入、缓存命中率、等价全价输入、输出。倍率在命令层设置 `[usage]`（assets/commands/defaults.toml）。界面不显示。

use std::path::Path;

use kb_store::Vault;

const DAYS: u32 = 7;

pub fn run(vault: &Path, store: &Vault, args: &[String]) -> Result<(), String> {
    let days = match args {
        [] => DAYS,
        [flag, n] if flag == "--days" => n.parse().map_err(|_| format!("天数要是整数：{n}"))?,
        _ => return Err("用法：kb <知识库文件夹> usage [--days N]".into()),
    };
    let rates = kb_command::Settings::load(Some(vault))?.usage;
    println!("最近 {days} 天\n任务 | 模型 | 请求 | 总输入 | 缓存命中 | 等价全价输入 | 输出");
    for s in store.usage(days).map_err(|e| e.to_string())? {
        let t = s.tokens;
        let total = t.input + t.cache_write + t.cache_read;
        let hit = if total == 0 { 0.0 } else { t.cache_read as f64 / total as f64 * 100.0 };
        let full = rates.full_input(&s.model, &t);
        println!("{} | {} | {} | {total} | {hit:.0}% | {full:.0} | {}", s.task, s.model, s.requests, t.output);
    }
    Ok(())
}
