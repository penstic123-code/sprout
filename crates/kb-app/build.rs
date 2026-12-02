//! 构建脚本：Windows 上把程序图标（assets/icon/sprout.ico，scripts/make-icon.py 生成）写进 kb-app.exe。

fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon/sprout.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icon/sprout.ico");
        res.compile().expect("写入程序图标");
    }
}
