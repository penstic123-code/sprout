//! 放声音、开视频（design/canvas-objects.md「交互」播放）：全程序唯一的音频输出，自己一条线程（第一次用时才起，architecture.md 第 3 节）。
//! 录音用 rodio 在程序里放，同一时间只放一条：再点同一条是暂停 / 接着放，点别的就换掉；解不开的格式交给系统播放器。
//! 视频第一版交给系统默认播放器（opener，Windows 上是 ShellExecute）。界面只发命令、每帧读"在放哪条、放到哪"，不等这条线程。

use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

use arc_swap::ArcSwapOption;
use kb_domain::{Id, media::{self, Media}};
use rodio::Source;

use crate::{board_page::BoardPage, page::Cx};

enum Cmd {
    /// 放 / 暂停这条录音（src：库内相对路径，白板按它找卡；file：磁盘上的路径）。
    Toggle { src: Arc<str>, file: PathBuf },
    /// 跳转到指定时间点播放（未在播时直接从该位置开始播，已暂停时保持跳转后位置继续或停在目标点）。
    Seek { src: Arc<str>, file: PathBuf, pos: Duration },
    /// 交给系统默认程序打开。
    Open(PathBuf),
}

/// 正在放（或暂停在）的那一条。
struct Track {
    src: Arc<str>,
    player: rodio::Player,
    /// 回退到 `skip_duration` 重建解码器时的起始偏移毫秒数；原生 `try_seek` 成功时为 0。
    base_ms: AtomicU64,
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
        let base = Duration::from_millis(t.base_ms.load(Ordering::Relaxed));
        (!t.player.empty()).then(|| Now { src: t.src.clone(), pos: base + t.player.get_pos(), paused: t.player.is_paused() })
    }

    /// 播放 / 打开知识库里的某条音频或视频文件（root 为知识库根目录，src 为库内相对路径）。
    pub fn play_file(&mut self, root: &Path, src: &str, m: Media) -> bool {
        if m == Media::Image {
            return false;
        }
        let file = root.join(src);
        self.send(match m {
            Media::Audio => Cmd::Toggle { src: src.into(), file },
            _ => Cmd::Open(file),
        });
        true
    }

    /// 跳转到音频的指定进度比例 `frac`（0–1），总时长 `secs`（秒）。
    pub fn seek_file(&mut self, root: &Path, src: &str, frac: f32, secs: f32) -> bool {
        if secs <= 0.0 || !secs.is_finite() {
            return false;
        }
        let target = (frac.clamp(0.0, 0.995) * secs).max(0.0);
        self.send(Cmd::Seek { src: src.into(), file: root.join(src), pos: Duration::from_secs_f32(target) });
        true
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

fn spawn_track(out: &rodio::MixerDeviceSink, src: Arc<str>, file: &Path, pos: Duration, paused: bool) -> Result<Track, String> {
    let f = File::open(file).map_err(|e| e.to_string())?;
    let dec = rodio::Decoder::try_from(f).map_err(|e| e.to_string())?;
    let player = rodio::Player::connect_new(out.mixer());
    if paused {
        player.pause();
    }
    if pos > Duration::ZERO {
        player.append(dec);
        if player.try_seek(pos).is_ok() {
            return Ok(Track { src, player, base_ms: AtomicU64::new(0) });
        }
        // 部分音频容器不支持直接 try_seek：重新解码并用 skip_duration 跳过前缀，记录 base_ms 补偿进度读取。
        player.stop();
        let f2 = File::open(file).map_err(|e| e.to_string())?;
        let dec2 = rodio::Decoder::try_from(f2).map_err(|e| e.to_string())?;
        let player2 = rodio::Player::connect_new(out.mixer());
        if paused {
            player2.pause();
        }
        player2.append(dec2.skip_duration(pos));
        return Ok(Track { src, player: player2, base_ms: AtomicU64::new(pos.as_millis() as u64) });
    }
    player.append(dec);
    Ok(Track { src, player, base_ms: AtomicU64::new(0) })
}

fn work(rx: Receiver<Cmd>, track: Arc<ArcSwapOption<Track>>) {
    // 声卡第一次放录音时才打开，之后一直留着（关掉它声音就停）。
    let mut sink: Option<rodio::MixerDeviceSink> = None;
    // 合并跳转时多取出来的那条别的命令，下一圈先做它。
    let mut next: Option<Cmd> = None;
    while let Some(cmd) = next.take().or_else(|| rx.recv().ok()) {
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
                match spawn_track(out, src, &file, Duration::ZERO, false) {
                    Ok(t) => track.store(Some(Arc::new(t))),
                    Err(e) => {
                        eprintln!("解不开 {}：{e}，交给系统播放器", file.display());
                        track.store(None);
                        open(&file);
                    }
                }
            }
            Cmd::Seek { mut src, mut file, mut pos } => {
                // 拖波形条时界面每动一下鼠标发一条：只做排在最后的那条，前面的都过时了（逐条做要一次次重开解码器，越拖越落后）。
                while let Ok(c) = rx.try_recv() {
                    match c {
                        Cmd::Seek { src: s, file: f, pos: p } => (src, file, pos) = (s, f, p),
                        other => {
                            next = Some(other);
                            break;
                        }
                    }
                }
                let cur = track.load_full();
                if let Some(t) = cur.as_ref().filter(|t| t.src == src && !t.player.empty())
                    && t.base_ms.load(Ordering::Relaxed) == 0
                    && t.player.try_seek(pos).is_ok()
                {
                    continue;
                }
                let keep_paused = cur.as_ref().is_some_and(|t| t.src == src && t.player.is_paused());
                if let Some(t) = &cur {
                    t.player.stop();
                }
                if sink.is_none() {
                    sink = rodio::DeviceSinkBuilder::open_default_sink().inspect_err(|e| eprintln!("打不开声卡：{e}")).ok();
                }
                let Some(out) = &sink else { continue };
                match spawn_track(out, src, &file, pos, keep_paused) {
                    Ok(t) => track.store(Some(Arc::new(t))),
                    Err(e) => eprintln!("跳转音频失败 {}：{e}", file.display()),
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
    /// 播放 / 打开知识库里的某条音频或视频文件（src 为库内相对路径）。
    pub fn play_path(&mut self, cx: &Cx, src: &str, m: Media) -> bool {
        let Some(root) = cx.live.as_deref().and_then(|l| l.surface.root.as_deref()) else { return false };
        self.player.play_file(root, src, m)
    }

    /// 双击录音、视频卡：录音放 / 暂停，视频交给系统播放器。
    /// 若卡片正文只有一条音视频（如把视频插进照片卡/空白卡），双击同样直接播放；否则返回 false 进聚焦编辑。
    pub fn play(&mut self, cx: &mut Cx, inst: Id) -> bool {
        let Some(node) = cx.snap.instance(inst).and_then(|i| cx.snap.nodes.get(&i.node)) else { return false };
        let Some((src, m)) = media::first(&node.body).filter(|(_, m)| *m != Media::Image) else { return false };
        let only_media = node.kind == m.kind()
            || kb_domain::markdown::parse(&node.body).iter().all(|b| matches!(b.kind, kb_domain::markdown::Kind::Image { .. } | kb_domain::markdown::Kind::Gap { .. }));
        if !only_media {
            return false;
        }
        self.play_path(cx, &src, m)
    }
}
