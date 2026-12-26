//! AI 演示白板这边的整窗截图（chat_shots.rs 最后调用，进 `--shots chat`，放 aidemo/；design/ai-demo.md）：
//! 讲到一半（镜头切到演示板、第二步的卡正从上方落下）、讲着（淡紫光圈、卡角步数、保留 / 拿掉）、
//! 目标是主白板的一轮之后（「AI 改了 N 张」+ 保留 / 撤回，新卡摆在空位上不压别人）、演示板保留进主白板。
//! 每帧走 full_shots.rs 的窗口（和 board_page.rs 同一套 AI 演示的步骤）；写入走真的会话循环和命令层，在 chat_shots 开的临时库里。

use std::sync::{Arc, atomic::AtomicBool};

use kb_ai::{Chat, Picks, SessionEvent, Settings, Target, providers};
use kb_command::Engine;
use kb_domain::{Id, Snapshot};
use kb_scene::cull::Job;
use kb_theme::Theme;

use crate::{ai::AiInfo, aidemo_shots::Demo, chat::ChatPane, full_shots::Win, shot_seed::act, shots::{SIZES, Shooter}};

/// after：演示那一轮刚讲完时的快照（演示板上两步各一张卡）。
pub fn run(s: &mut Shooter, theme: &Theme, engine: &Arc<Engine>, settings: &Settings, ai: &Arc<AiInfo>, demo: &Demo, after: &Arc<Snapshot>) {
    let Some(board) = after.nodes.values().find(|n| kb_domain::demo::is_demo(n)).map(|n| n.id) else { return };
    let Some(frame) = kb_domain::demo::frame(after, board) else { return };
    // 讲第二步之前那一版：板里只有第一步的卡（截图里把第二张拿掉、版本退一格；窗口里是会话线程一步步写的）。
    let steps: Vec<Vec<Id>> = demo.steps();
    let second: Vec<Id> = steps.get(1).cloned().unwrap_or_default();
    let mut before = (**after).clone();
    before.instances.retain(|i| !(i.parent == Some(frame) && second.contains(&i.node)));
    before.rev -= 1;
    let before = Arc::new(before);
    let cull = |snap: &Arc<Snapshot>| Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None, aspect: None }.run());

    // 目标是主白板的一轮：放一张新草稿（找空位）、挪一张用户的卡；「AI 改了 N 张」按命令线程同一个数法（turn_changes.rs）。
    let (main_snap, changed) = main_turn(engine, settings, after);
    // 保留：演示板变成主白板上的普通子白板（命令线程同一批命令，demo_steps.rs）。
    let g = engine.settings().space.geometry();
    let steps_keep = crate::demo_steps::keep(&main_snap, g, engine.settings().space.pad, board, crate::focus::home(&main_snap));
    act(engine, "batch", serde_json::json!({ "commands": steps_keep }));
    let kept = engine.store().snapshot();

    for size in SIZES {
        let tag = crate::shots::tag(size);
        // 讲到一半：开讲切到演示板；第二步的卡写进来，落下走了一小截。
        let mut w = Win::new(theme, engine, cull(&before), demo.pane(ai, true), size);
        w.settle();
        w.load(after.clone());
        for _ in 0..2 {
            w.step();
        }
        w.shoot(s, &format!("aidemo/{tag}-drop"));
        // 讲着：落完，正在讲的那张一圈淡紫光，卡角步数，板上保留 / 拿掉。
        w.settle();
        w.shoot(s, &format!("aidemo/{tag}-live"));

        // 主白板上那一轮之后：镜头对着被改的那块区域，「AI 改了 N 张」+ 保留 / 撤回。
        let mut w = Win::new(theme, engine, cull(&main_snap), ChatPane { ai: ai.clone(), changed: changed.clone(), ..ChatPane::default() }, size);
        if let Some(r) = main_snap.region_named(&engine.settings().space.default_board).map(|r| r.id) {
            let side = w.area()[0];
            crate::nav::fit_region(&mut w.stage, &main_snap, theme, g, r, side);
        }
        w.settle();
        w.shoot(s, &format!("aidemo/{tag}-strip"));

        // 保留以后：主白板上多了一块普通子白板（没有淡紫、没有步数）。
        let mut w = Win::new(theme, engine, cull(&kept), ChatPane { ai: ai.clone(), ..ChatPane::default() }, size);
        if let Some(i) = kept.instances.iter().find(|i| i.node == board) {
            w.stage.view.center_on(i.pos);
        }
        w.settle();
        w.shoot(s, &format!("aidemo/{tag}-kept"));
    }
}

/// 跑一轮目标是主白板的假模型：demo_step 摆一张新草稿（主白板上没有它，按格子找空位）、move 挪一张主白板上的卡。
/// 返回这一轮之后的快照和「AI 改了 N 张」。
fn main_turn(engine: &Arc<Engine>, settings: &Settings, snap: &Snapshot) -> (Arc<Snapshot>, Option<crate::turn_changes::Changed>) {
    let draft = act(engine, "create", serde_json::json!({ "title": "AI 放到主白板的一张" }))["id"].as_str().and_then(|s| s.parse::<Id>().ok());
    let main = snap.region_named(&engine.settings().space.default_board).map(|r| r.id);
    let moved = snap.instances.iter().find(|i| Some(i.region) == main && i.parent.is_none() && kb_domain::board::on_map(snap, i));
    let (Some(draft), Some(moved)) = (draft, moved) else { return (engine.store().snapshot(), None) };
    let script = providers::Fake::new(vec![
        vec![
            providers::text("放一张、挪一张。"),
            providers::call("p", "demo_step", serde_json::json!({ "title": "放上主白板", "cards": [draft.to_string()] })),
            providers::call("m", "move", serde_json::json!({ "instance": moved.id.to_string(), "pos": [moved.pos[0] + 200.0, moved.pos[1] + 120.0] })),
        ],
        vec![providers::text("好了。")],
    ]);
    let Ok(chat) = Chat::new(engine.clone(), Arc::new(script), Arc::new(providers::Fake::new(vec![])), settings) else { return (engine.store().snapshot(), None) };
    let session = chat.new_session("主白板").expect("建会话");
    let mut ops = Vec::new();
    chat.run_with(session, "整理一下主白板", &Picks { ids: Vec::new(), target: Some(Target::Main) }, &AtomicBool::new(false), &mut |e| {
        if let SessionEvent::Action(o) = e {
            ops = o;
        }
    });
    let after = engine.store().snapshot();
    let t = crate::turn_changes::outside_demo(engine.store(), &after, &ops);
    let changed = (!t.cards.is_empty()).then(|| crate::turn_changes::Changed { ops, n: t.cards.len(), boards: t.boards.into_iter().collect() });
    (after, changed)
}
