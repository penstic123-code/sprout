//! 图标：每个图标是主题 [doodle.<名>] 里的一枚线描小图标，和卡片同一个画法（kb-scene doodle：干净墨线，圆头圆角）；颜色跟着文字走，大小和线宽取主题 [ui.icon]（线宽是屏上像素，不随图标大小变）。
//! 加图标 = 在这里加一项和它的名字，再在主题里加一份 [doodle.<名>]。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Check,
    Close,
    Plus,
    ChevronRight,
    ChevronDown,
    Reset,
    Send,
    Search,
    ChevronLeft,
    /// 往上的箭头（聊天的发送）。
    ArrowUp,
    /// 小方块（停止）。
    Stop,
    /// 两条横线各带一个旋钮（设置）。
    Settings,
    /// 钟面：圆加两根针（会话历史）。
    History,
    /// 靶心：外圈加中心一点（聚焦）。
    Focus,
    /// 箭头光标（白板回到选择）。
    Pointer,
    /// 斜放的铅笔（画笔）。
    Pen,
    /// 斜放的马克笔加一道底线（荧光笔）。
    Marker,
    /// 斜放的橡皮（橡皮擦）。
    Eraser,
    /// 一个圈拖一条尾巴（套索）。
    Lasso,
    /// 圆角卡片里一个加号（新建卡片）。
    NewCard,
    /// 左边一个小方块、折线分到右边两个（树状图）。
    Tree,
    /// 一个 T（白板上放一段自由文字）。
    Text,
    /// 白板（导航栏）：四个小方块。
    Board,
    /// 一枝芽（左上 logo）。
    Sprout,
    /// 对话气泡（导航栏的会话）：主题里已有的 [doodle.chat]。
    Chat,
    /// 一个框竖着分成两半（编辑页一半 / 铺满切换）。
    Half,
    ChevronUp,
    /// 顶部导航的页面：主页（小屋）、日程（日历）、闪卡（两张叠着的卡）、阅读（书）、收集盒（托盘）。
    Home,
    Plan,
    Cards,
    Book,
    Inbox,
    /// 圈里一个勾（聊天的选取模式）。
    Pick,
    /// 一个框左边隔出一条（聊天面板收起）。
    Panel,
    /// 三个小圆点（"⋯" 更多）。
    More,
    /// 沉浸新纸的三颗记录钮：图片（主题里已有的 [doodle.image]）、话筒（语音）、回形针（附件）。
    Image,
    /// 一张图下面一个往下的箭头（笔迹存为图片）。
    SaveImage,
    Mic,
    Clip,
    /// 闪卡的"模糊"那一档（一道波浪）。
    Wave,
    /// 实心三角（开始）。
    Play,
    /// 一页纸折一个角、里面几行字（笔记卡，搜索结果的行首）。
    Doc,
    /// 浮条"⋯"和右键菜单里的操作：连线（两个点一条线）、复制（两张叠着的纸）、锁（锁定）、垃圾桶（删除）、进入（框里一个箭头）。
    Link,
    Copy,
    Lock,
    Trash,
    Enter,
    /// 一张圆角卡带一层淡彩：白板工具条的"卡片"钮，淡彩垫当前卡面的颜色。
    Card,
    /// 一个实心圆里一个对勾外的空心圈：颜色钮上"跟框走"。
    Follow,
    /// 白板底部工具条：框（四个角）、撤销（往回的弯箭头）、贴纸（一颗星，"⋯"里的贴纸工具）。
    Frame,
    Undo,
    Deco,
    /// 一个 H：浮条"标题"钮上画当前标题装饰的底。
    Heading,
    /// 左边一条窄栏、右边几张叠着的卡（目录 + 卡片流页的入口）。
    Rows,
    /// 两角往外的箭头：聚焦看的"展开"（进沉浸编辑页）、浮窗"放大"。
    Expand,
    /// 两角往里的箭头：浮窗全屏后的"还原 / 缩小"。
    Shrink,
    /// 一道居中横杠：浮窗"最小化"。
    Minimize,
    /// 两块往两边分开：白板上的"让开"钮。
    Apart,
    /// 四角星芒：演示板名字签前的记号，聊天目标白板钮。
    Spark,
    /// 浮条一级的卡面钮：右下折角、带两道纹样的一张纸。
    FaceSheet,
    /// 拱门传送门（白板工具条与浮条样式钮）。
    Portal,
    /// 往回退一步的弯箭头（复习"忘了"、收集盒撤销）；转圈的 Reset 只留给"重画 / 刷新"。
    Back,
    /// 两道反向的箭头：换一个（切换内容、换成这个）。
    Swap,
    /// 文件夹（选文件夹…）；带箭头的是"移到…"。
    Folder,
    FolderMove,
    /// 摘录（引号）、批注（铅笔）、定位到白板上的位置（准星）。
    Quote,
    Pencil,
    Locate,
    /// 圆头加肩（右上角的"我"）。
    Person,
}

impl Icon {
    /// 主题 [doodle.*] 里的名字。
    pub fn doodle(self) -> &'static str {
        match self {
            Icon::Check => "check",
            Icon::Close => "close",
            Icon::Plus => "plus",
            Icon::ChevronRight => "chevron_right",
            Icon::ChevronDown => "chevron_down",
            Icon::ChevronLeft => "chevron_left",
            Icon::Reset => "reset",
            Icon::Send => "send",
            Icon::Search => "search",
            Icon::ArrowUp => "up",
            Icon::Stop => "stop",
            Icon::Settings => "gear",
            Icon::History => "recall",
            Icon::Focus => "focus",
            Icon::Pointer => "pointer",
            Icon::Pen => "pen",
            Icon::Marker => "marker",
            Icon::Eraser => "eraser",
            Icon::Lasso => "lasso",
            Icon::NewCard => "newcard",
            Icon::Tree => "tree",
            Icon::Text => "text",
            Icon::Board => "board",
            Icon::Sprout => "sprout",
            Icon::Chat => "chat",
            Icon::Half => "half",
            Icon::ChevronUp => "chevron_up",
            Icon::Home => "home",
            Icon::Plan => "plan",
            Icon::Cards => "cards",
            Icon::Book => "book",
            Icon::Inbox => "inbox",
            Icon::Pick => "pick",
            Icon::Panel => "panel",
            Icon::More => "more",
            Icon::Image => "image",
            Icon::SaveImage => "save_image",
            Icon::Mic => "mic",
            Icon::Clip => "clip",
            Icon::Wave => "wave",
            Icon::Play => "play",
            Icon::Doc => "doc",
            Icon::Link => "link",
            Icon::Copy => "copy",
            Icon::Lock => "lock",
            Icon::Trash => "trash",
            Icon::Enter => "enter",
            Icon::Card => "card",
            Icon::Follow => "follow",
            Icon::Frame => "frame",
            Icon::Undo => "undo",
            Icon::Deco => "deco",
            Icon::Heading => "heading",
            Icon::Rows => "rows",
            Icon::Expand => "expand",
            Icon::Shrink => "shrink",
            Icon::Minimize => "minimize",
            Icon::Apart => "apart",
            Icon::Spark => "spark",
            Icon::FaceSheet => "face_sheet",
            Icon::Portal => "portal",
            Icon::Back => "back",
            Icon::Swap => "swap",
            Icon::Folder => "folder",
            Icon::FolderMove => "folder_move",
            Icon::Quote => "quote",
            Icon::Pencil => "pencil",
            Icon::Locate => "locate",
            Icon::Person => "person",
        }
    }
}
