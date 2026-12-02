//! 每帧要准时出画的线程（界面线程、帮它排字的 crew.rs）调一下，调度优先级提到"最高"（普通优先级类里的 +2）。
//! 为什么：机器忙时（本程序的后台重建、别的程序在编译、跑测试）普通优先级的界面线程会被同级线程挤掉一整个调度时间片，
//! 一帧在任意一步上停十几到几十毫秒（量过：vello 解析、提交、写缓冲、自己的编码都中过，活本身只有零点几毫秒）。
//! 这些线程大部分时间在等垂直同步、事件或活儿，不会占着核；帮忙排字的线程界面线程要等它们，所以和界面线程一样急，不然界面线程等的是被挤掉的它们。

/// 把调用它的这条线程标成"一帧等着它"。
pub fn urgent() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
        // SAFETY：只改当前线程的调度优先级；GetCurrentThread 是伪句柄，不用关。失败了就照普通优先级跑，不影响对错。
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
    }
}
