# 知识库在哪、开哪个

测试用户拿到程序时的第一次打开和换库。读者：以后改启动流程或设置页"知识库"一节的代理。代码在 `crates/kb-app/src/library.rs`（规则）和 `crates/kb-app/src/settings_page/library.rs`（设置页那一节）。

## 启动开哪个

- 命令行给了文件夹（快捷方式、截图、测速）：就开它，不读也不写下面那份记录。
- 没给：读程序级记录里的 `last`（上一次开的库）；它还在就开它。没有记录或那个文件夹没了：开「Sprout 教程库」（系统"文档"文件夹里，`dirs::document_dir`，Windows / macOS 同一写法）；还没建就先建（`kb-tutorial`，要几秒，窗口还没出来），建到一半出错就清掉这个新文件夹，说一句话退出。
- 老的 `%APPDATA%\knowledge-engine\demo-vault` 不再被默认打开，也从不被删改；要用它走"打开库…"选这个文件夹。
- 开了的库记成 `last`，排到最近列表最前。

## 记录放哪

程序级状态文件夹 `knowledge-engine`（`dirs::data_dir`：Windows 是 `%APPDATA%`，macOS 是 `~/Library/Application Support`），和检索模型同一处，不在任何库里。文件 `libraries.toml`：`last = "路径"`、`recent = [...]`（最多 5 个，新的在前，不重复）。读坏了当没记过。

## 设置页"知识库"一节

当前库的名字；新建（图标钮）、选择（系统文件夹框，`image_pick::Pick`）、教程库；下面一行一个最近的库（不含当前的、已不存在的）。

- 新建我自己的库：文档文件夹里建空的 `Sprout`，已有就 `Sprout 2`、`Sprout 3`……，然后换过去。
- 打开库…选的任意文件夹照样开（没有库文件的就是新库）。
- 教程库：回「Sprout 教程库」；它被删了就重新生成。

## 换库 = 干净地重新启动

写下新的 `last`，窗口关闭，进程退出后 `main` 再起一个自己（`--relaunch`，新进程等旧进程放开库，最多 10 秒）。一个进程只开一个库：存储、检索、取文字、命令线程、文档线程都认启动时那一个，进程内热切换要全拆了再接。重启换来一条启动路径，没有第二套。

## 教程库生成器

`crates/kb-tutorial`（只依赖 domain、command），`kb <空文件夹> tutorial` 和程序第一次打开都调它这一份；内容见 [tutorial.md](tutorial.md)。
