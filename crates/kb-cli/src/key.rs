//! `kb key set [密钥]`：存 API 密钥（不写在命令后面时从标准输入读一行，免得进命令历史）；`kb key clear`：删掉。
//! 存在 Windows 凭据管理器（kb_ai::secret），不写进任何文件，也不打印出来。

use std::io::BufRead;

pub fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("set") => {
            let key = match args.get(1) {
                Some(k) => k.clone(),
                None => {
                    eprintln!("粘贴密钥后回车：");
                    let mut line = String::new();
                    std::io::stdin().lock().read_line(&mut line).map_err(|e| e.to_string())?;
                    line
                }
            };
            if key.trim().is_empty() {
                return Err("密钥是空的".into());
            }
            kb_ai::secret::set(&key)?;
            println!("已存");
            Ok(())
        }
        Some("clear") => {
            kb_ai::secret::clear()?;
            println!("已删除");
            Ok(())
        }
        _ => Err("用法：kb key set [密钥] | kb key clear".into()),
    }
}
