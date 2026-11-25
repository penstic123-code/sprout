//! update_progress：建一个进度组件，或更新它的状态和分子分母（roadmap P5 包 ②）。每次都带一条证据。
//! 规则（轨道、"已验证"要用户反馈或问答）在 kb-domain progress.rs；这里只组装 Change。走操作日志，可撤销。

use kb_domain::{
    progress::{self, Evidence, Progress, Proof, State, Track},
    Change, Component, Id,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id};

pub struct UpdateProgress;

#[derive(Deserialize)]
struct Args {
    component: Option<Id>,
    title: Option<String>,
    track: Option<Track>,
    region: Option<String>,
    pos: Option<[f64; 2]>,
    parent: Option<String>,
    state: State,
    done: Option<u32>,
    total: Option<u32>,
    evidence_kind: Proof,
    evidence: String,
    message: Option<Id>,
}

impl Command for UpdateProgress {
    fn name(&self) -> &'static str {
        "update_progress"
    }

    fn schema(&self) -> Value {
        let states: Vec<&str> = progress::STATES.iter().map(|s| s.key()).collect();
        obj(
            "建一条学习或任务进度，或更新已有的一条。每次都要带证据。讲过不等于学会：verified 只能凭用户自评（self_report）或问答结果（quiz）。只有明确知道总数时才填 done / total。",
            &[
                ("component", string("要更新的进度组件 id；不填就新建")),
                ("title", string("新建时：学什么 / 做什么")),
                ("track", one_of("新建时：learning（学习）或 task（任务）", &["learning", "task"])),
                ("region", string("新建时：放在哪块白板（区域 id 或名字）")),
                ("pos", pair("新建时：中心位置 [x, y]，可省略；放进框时是框里的局部坐标")),
                ("parent", string("新建时：放进哪个框（框的实例 id），要同时给 pos；不写放在根空间。更新时不改所在的空间")),
                ("state", one_of("新状态。学习：not_started introduced questioning practicing verified；任务：todo doing blocked done cancelled", &states)),
                ("done", integer("已完成几项（有明确分母时）")),
                ("total", integer("一共几项（明确的分母）")),
                ("evidence_kind", one_of("证据来源：self_report 用户自评，quiz 问答结果，message 对话里的某条消息", &["self_report", "quiz", "message"])),
                ("evidence", string("证据：一句话说明凭什么这样更新")),
                ("message", string("对应的消息 id，可省略")),
            ],
            &["state", "evidence_kind", "evidence"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let before = match a.component {
            Some(id) => Some(cx.snap.components.get(&id).filter(|c| c.kind == progress::KIND).ok_or("找不到这个进度组件")?.clone()),
            None => None,
        };
        let (mut comp, mut p) = match &before {
            Some(c) => (c.clone(), serde_json::from_str::<Progress>(&c.data).map_err(|e| format!("进度数据坏了：{e}"))?),
            None => {
                let want = a.region.as_deref().ok_or("新建进度要给 region")?;
                let region = cx.snap.regions.values().find(|r| r.name == want || r.id.to_string() == want).ok_or_else(|| format!("找不到白板：{want}"))?;
                let p = Progress { title: a.title.clone().ok_or("新建进度要给 title")?, track: a.track.ok_or("新建进度要给 track")?, state: a.state, done: None, total: None, evidence: Vec::new() };
                // 放进框要写清放在框里哪里；框的白板就是组件的白板。
                let frame = a.parent.as_deref().map(|p| super::frame(cx.snap, p, None)).transpose()?.flatten();
                if a.parent.is_some() && a.pos.is_none() {
                    return Err("放进框要同时给 pos".into());
                }
                // 没给位置就放在区域的左上角：用户之后自己拖。
                let pos = a.pos.unwrap_or([region.bounds[0], region.bounds[1]]);
                (Component { id: new_id(), kind: progress::KIND.into(), region: frame.map_or(region.id, |f| f.region), parent: frame.map(|f| f.id), pos, data: String::new() }, p)
            }
        };
        progress::check(p.track, a.state, a.evidence_kind)?;
        p.state = a.state;
        if let Some(t) = a.title.filter(|_| before.is_some()) {
            p.title = t;
        }
        p.done = a.done.or(p.done);
        p.total = a.total.or(p.total);
        p.evidence.push(Evidence { kind: a.evidence_kind, note: a.evidence, message: a.message, state: a.state });
        comp.data = serde_json::to_string(&p).map_err(|e| e.to_string())?;
        let id = comp.id;
        Ok(Plan::write(vec![Change::Component { before, after: Some(comp) }], json!({ "component": id, "state": a.state.key() })))
    }
}
