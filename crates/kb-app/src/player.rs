//! 放声音、开视频（design/canvas-objects.md「交互」播放）：全程序唯一的音频输出，自己一条线程（第一次用时才起，architecture.md 第 3 节）。
//! 录音用 rodio 在程序里放，同一时间只放一条：再点同一条是暂停 / 接着放，点别的就换掉；解不开的格式交给系统播放器。
//! 视频第一版交给系统默认播放器（opener，Windows 上是 ShellExecute）。界面只发命令、每帧读"在放哪条、放到哪"，不等这条线程。

use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

use arc_swap::ArcSwapOption;
use kb_domain::{Id, media::{self, Media}};

use crate::{board_page::BoardPage, page::Cx};

enum Cmd {
    /// 放 / 暂停这条录音（src：库内相对路径，白板按它找卡；file：磁盘上的路径）。
    Toggle { src: Arc<str>, file: PathBuf },
    /// 交给系统默认程序打开。
    Open(PathBuf),
}

/// 正在放（或暂停在）的那一条。
struct Track {
    src: Arc<str>,
    player: rodio::Player,
}

/// 界面这一帧看到的声音：哪条、放到哪、暂停没有。
pub struct Now {
    pub src: Arc<str>,
    pub pos: Duration,
    pub paused: bool,
}

#[derive(Default)]
pub struct Player {
    tx: Option<Sender<Cmd>>,
    track: Arc<ArcSwapOption<Track>>,
}

impl Player {
    /// 正在放的那条；放完了、没放过是 None。
    pub fn now(&self) -> Option<Now> {
        let t = self.track.load_full()?;
        (!t.player.empty()).then(|| Now { src: t.src.clone(), pos: t.player.get_pos(), paused: t.player.is_paused() })
    }

    fn send(&mut self, cmd: Cmd) {
        let track = self.track.clone();
        let tx = self.tx.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel();
            thread::Builder::new().name("kb-player".into()).spawn(move || work(rx, track)).expect("起播放线程");
            tx
        });
        // 线程只在通道关掉时退出，送不出去说明它崩了：这一下就没声音，界面照旧。
        let _ = tx.send(cmd);
    }
}

fn work(rx: Receiver<Cmd>, track: Arc<ArcSwapOption<Track>>) {
    // 声卡第一次放录音时才打开，之后一直留着（关掉它声音就停）。
    let mut sink: Option<rodio::MixerDeviceSink> = None;
    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::Open(file) => open(&file),
            Cmd::Toggle { src, file } => {
                let cur = track.load_full();
                if let Some(t) = cur.as_ref().filter(|t| t.src == src && !t.player.empty()) {
                    if t.player.is_paused() { t.player.play() } else { t.player.pause() }
                    continue;
                }
                if let Some(t) = &cur {
                    t.player.stop();
                }
                if sink.is_none() {
                    sink = rodio::DeviceSinkBuilder::open_default_sink().inspect_err(|e| eprintln!("打不开声卡：{e}")).ok();
                }
                let Some(out) = &sink else { continue };
                match File::open(&file).map_err(|e| e.to_string()).and_then(|f| rodio::Decoder::try_from(f).map_err(|e| e.to_string())) {
                    Ok(dec) => {
                        let player = rodio::Player::connect_new(out.mixer());
                        player.append(dec);
                        track.store(Some(Arc::new(Track { src, player })));
                    }
                    Err(e) => {
                        eprintln!("解不开 {}：{e}，交给系统播放器", file.display());
                        track.store(None);
                        open(&file);
                    }
                }
            }
        }
    }
}

fn open(file: &Path) {
    if let Err(e) = opener::open(file) {
        eprintln!("系统打不开 {}：{e}", file.display());
    }
}

impl BoardPage {
    /// 双击录音、视频卡：录音放 / 暂停，视频交给系统播放器。不是这两种卡返回 false（照旧进编辑）。
    pub fn play(&mut self, cx: &mut Cx, inst: Id) -> bool {
        let Some(root) = cx.live.as_deref().and_then(|l| l.surface.root.clone()) else { return false };
        let Some(node) = cx.snap.instance(inst).and_then(|i| cx.snap.nodes.get(&i.node)) else { return false };
        let Some((src, m)) = media::first(&node.body).filter(|(_, m)| *m != Media::Image && node.kind == m.kind()) else { return false };
        let file = root.join(&src);
        self.player.send(match m {
            Media::Audio => Cmd::Toggle { src: src.into(), file },
            _ => Cmd::Open(file),
        });
        true
    }
}
