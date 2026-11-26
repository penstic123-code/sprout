//! 基准的"盖页"一段：盖在白板上的页（主页、日程、收集盒、目录 + 卡片流、闪卡）各装一份大数据，来回滚 `shots::PAN_FRAMES` 帧，
//! 每帧量"页出清单 + 渲染提交"（界面线程的活），和白板那几段一样进门槛：最大 ≤ 16 ms、P99 ≤ 8 ms。
//! 每页的假数据和一帧怎么走都在它自己的 `*_shots.rs` 里（`pan`），这里只管计时。

use std::time::{Duration, Instant};

use kb_render::{Renderer, readback};
use kb_scene::DrawList;
use kb_theme::Theme;

use crate::bench::{MAX_MS, P99_MS, stats};

type Pan = fn(&Theme, (u32, u32, f64), &mut dyn FnMut(DrawList));

/// 页名 → 它的 `pan`。
const PAGES: [(&str, Pan); 5] = [
    ("主页", crate::user_page_shots::pan),
    ("日程", crate::plan_shots::pan),
    ("收集盒一千张", crate::inbox_shots::pan),
    ("目录 + 卡片流两千张", crate::list_shots::pan),
    ("闪卡包两千张", crate::recall_shots::pan),
];

/// 头几帧是当场建缓存、页自己的过渡，不计。
const WARM: usize = 10;

/// 返回过没过门槛。
pub fn run(theme: &Theme, device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut Renderer, size: (u32, u32, f64)) -> bool {
    let (w, h, _) = size;
    let tex = readback::target(device, w, h, wgpu::TextureFormat::Rgba8Unorm);
    let target = tex.create_view(&Default::default());
    let mut pass = true;
    for (name, pan) in PAGES {
        let mut times: Vec<Duration> = Vec::new();
        let (mut n, mut from) = (0, Instant::now());
        pan(theme, size, &mut |list| {
            renderer.render(device, queue, &list, &target, [w, h]);
            if n >= WARM {
                times.push(from.elapsed());
            }
            n += 1;
            readback::read(device, queue, &tex);
            from = Instant::now();
        });
        let (p50, p99, max) = stats(&mut times);
        let ok = max <= MAX_MS && p99 <= P99_MS;
        println!("  {name:<20} P50 {p50:.1}  P99 {p99:.1}  最大 {max:.1}  {}", if ok { "过" } else { "没过" });
        pass &= ok;
    }
    pass
}
