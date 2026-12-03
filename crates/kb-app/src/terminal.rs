//! 在新开的终端窗口里跑一条命令（设置页"去登录"：CLI 的登录要在终端里走，网页授权也由它拉起）。

/// 不等它（只起进程、不收结果，界面线程不会卡）：开不了就写日志（界面没有错误位置）。命令放进终端自己的 shell，所以程序按终端的 PATH 找。
pub fn run(argv: &[String]) {
    if let Err(e) = open(argv).and_then(|mut c| c.spawn().map(drop).map_err(|e| e.to_string())) {
        eprintln!("打不开终端：{e}");
    }
}

#[cfg(windows)]
fn open(argv: &[String]) -> Result<std::process::Command, String> {
    // start 开一个新的控制台窗口；cmd /K 让命令跑完窗口还留着。
    let mut c = std::process::Command::new("cmd");
    c.args(["/C", "start", "", "cmd", "/K"]).args(argv);
    Ok(c)
}

#[cfg(target_os = "macos")]
fn open(argv: &[String]) -> Result<std::process::Command, String> {
    let mut c = std::process::Command::new("osascript");
    c.args(["-e", &format!("tell application \"Terminal\" to do script \"{}\"", argv.join(" ")), "-e", "tell application \"Terminal\" to activate"]);
    Ok(c)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn open(_: &[String]) -> Result<std::process::Command, String> {
    Err("这个系统还没接终端".into())
}
