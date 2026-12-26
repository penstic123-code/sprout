//! `kb key set [claude|gemini|deepseek] [密钥]`：存 API 密钥（不写在命令后面时从标准输入读一行，免得进命令历史）；
//! `kb key clear [claude|gemini|deepseek]`：删掉。省略连接名时默认 `claude`。
//! 存在 Windows 凭据管理器（kb_ai::secret），不写进任何文件，也不打印出来。

use std::io::BufRead;

const USAGE: &str = "用法：kb key set [claude|gemini|deepseek] [密钥] | kb key clear [claude|gemini|deepseek]";

fn account_for(name: &str) -> Option<&'static str> {
    match name {
        "claude" | "api" => Some(kb_ai::secret::CLAUDE),
        "gemini" => Some(kb_ai::secret::GEMINI),
        "deepseek" => Some(kb_ai::secret::DEEPSEEK),
        _ => None,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Set { account: &'static str, key: Option<String> },
    Clear { account: &'static str },
}

fn parse(args: &[String]) -> Result<Action, String> {
    match args.first().map(String::as_str) {
        Some("set") => parse_set(&args[1..]),
        Some("clear") => parse_clear(&args[1..]),
        _ => Err(USAGE.into()),
    }
}

fn parse_set(rest: &[String]) -> Result<Action, String> {
    match rest {
        [] => Ok(Action::Set { account: kb_ai::secret::CLAUDE, key: None }),
        [flag, name] if flag == "--backend" || flag == "--provider" => {
            let account = account_for(name).ok_or_else(|| format!("不支持的连接：{name}（可选：claude / gemini / deepseek）"))?;
            Ok(Action::Set { account, key: None })
        }
        [flag, name, key] if flag == "--backend" || flag == "--provider" => {
            let account = account_for(name).ok_or_else(|| format!("不支持的连接：{name}（可选：claude / gemini / deepseek）"))?;
            Ok(Action::Set { account, key: Some(key.clone()) })
        }
        [one] => match account_for(one) {
            Some(account) => Ok(Action::Set { account, key: None }),
            None => Ok(Action::Set { account: kb_ai::secret::CLAUDE, key: Some(one.clone()) }),
        },
        [name, key] => {
            let account = account_for(name).ok_or_else(|| format!("不支持的连接：{name}（可选：claude / gemini / deepseek）"))?;
            Ok(Action::Set { account, key: Some(key.clone()) })
        }
        _ => Err(USAGE.into()),
    }
}

fn parse_clear(rest: &[String]) -> Result<Action, String> {
    match rest {
        [] => Ok(Action::Clear { account: kb_ai::secret::CLAUDE }),
        [name] => {
            let account = account_for(name).ok_or_else(|| format!("不支持的连接：{name}（可选：claude / gemini / deepseek）"))?;
            Ok(Action::Clear { account })
        }
        [flag, name] if flag == "--backend" || flag == "--provider" => {
            let account = account_for(name).ok_or_else(|| format!("不支持的连接：{name}（可选：claude / gemini / deepseek）"))?;
            Ok(Action::Clear { account })
        }
        _ => Err(USAGE.into()),
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    match parse(args)? {
        Action::Set { account, key } => {
            let key = match key {
                Some(k) => k,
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
            kb_ai::secret::set(account, &key)?;
            println!("已存");
            Ok(())
        }
        Action::Clear { account } => {
            kb_ai::secret::clear(account)?;
            println!("已删除");
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|x| (*x).into()).collect()
    }

    #[test]
    fn key_cli_supports_claude_gemini_deepseek_and_backwards_compat() {
        assert_eq!(parse(&s(&["set"])), Ok(Action::Set { account: kb_ai::secret::CLAUDE, key: None }));
        assert_eq!(parse(&s(&["set", "sk-123"])), Ok(Action::Set { account: kb_ai::secret::CLAUDE, key: Some("sk-123".into()) }));
        assert_eq!(parse(&s(&["set", "gemini"])), Ok(Action::Set { account: kb_ai::secret::GEMINI, key: None }));
        assert_eq!(parse(&s(&["set", "gemini", "AIza-1"])), Ok(Action::Set { account: kb_ai::secret::GEMINI, key: Some("AIza-1".into()) }));
        assert_eq!(parse(&s(&["set", "--backend", "deepseek", "ds-1"])), Ok(Action::Set { account: kb_ai::secret::DEEPSEEK, key: Some("ds-1".into()) }));
        assert_eq!(parse(&s(&["clear"])), Ok(Action::Clear { account: kb_ai::secret::CLAUDE }));
        assert_eq!(parse(&s(&["clear", "gemini"])), Ok(Action::Clear { account: kb_ai::secret::GEMINI }));
        assert_eq!(parse(&s(&["clear", "--backend", "deepseek"])), Ok(Action::Clear { account: kb_ai::secret::DEEPSEEK }));
        assert!(parse(&s(&["set", "unknown", "k"])).is_err());
        assert!(parse(&s(&["clear", "unknown"])).is_err());
    }
}
