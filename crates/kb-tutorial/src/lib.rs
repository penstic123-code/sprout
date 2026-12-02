//! 教程库生成器（design/tutorial.md），`kb <空文件夹> tutorial` 和程序第一次打开都调它这一份。内容全在 assets/tutorial/tutorial.toml，
//! 这里只把它经命令层（create / place / new_frame / connect / new_portal / new_sheet / draw / map ……）建成真的卡、框、线、门，
//! 所以位置、大小、撤销历史都和用户自己做出来的一样。库不是空的就拒绝：教程库是一份新库，不往别人的库里倒东西。

use std::{collections::HashMap, fs, path::Path};

use kb_command::{Ctx, Engine};
use kb_domain::Actor;
use serde::Deserialize;
use serde_json::{json, Value};

const DATA: &str = include_str!("../../../assets/tutorial/tutorial.toml");
/// 教程都摆在主白板上。
const BOARD: &str = "main";

#[derive(Deserialize)]
struct Data {
    deck: String,
    layout: Layout,
    area: Vec<Area>,
    inbox: Vec<Plain>,
}

#[derive(Deserialize)]
struct Layout {
    cell: [f64; 2],
    card: [f64; 2],
    gap: f64,
}

#[derive(Deserialize)]
struct Area {
    name: String,
    tint: String,
    frame: Option<String>,
    #[serde(default)]
    map: bool,
    #[serde(default)]
    card: Vec<Card>,
    #[serde(default)]
    sub: Vec<Sub>,
    #[serde(default)]
    link: Vec<Link>,
    #[serde(default)]
    sheet: Vec<Spot>,
    #[serde(default)]
    portal: Vec<Portal>,
    #[serde(default)]
    sticker: Vec<Sticker>,
}

#[derive(Deserialize)]
struct Card {
    key: Option<String>,
    at: [f64; 2],
    size: Option<[f64; 2]>,
    title: String,
    body: String,
    face: Option<String>,
    heading: Option<String>,
    tint: Option<String>,
    #[serde(default)]
    lock: bool,
    #[serde(default)]
    flash: bool,
    sub: Option<String>,
}

#[derive(Deserialize)]
struct Sub {
    name: String,
    tint: String,
}

#[derive(Deserialize)]
struct Link {
    from: String,
    to: String,
    note: Option<String>,
}

#[derive(Deserialize)]
struct Spot {
    at: [f64; 2],
}

#[derive(Deserialize)]
struct Portal {
    at: [f64; 2],
    to: String,
    look: String,
}

#[derive(Deserialize)]
struct Sticker {
    on: String,
    name: String,
}

#[derive(Deserialize)]
struct Plain {
    title: String,
    body: String,
}

/// 教程库只往新库里建：文件夹不存在或里面什么都没有才行（`Link::new` 会建库文件，所以必须在它之前问）。
pub fn check_empty(dir: &Path) -> Result<(), String> {
    // 没有这个文件夹 = 空；有但读不了，当作不空（看不见里面有什么，就不往里建）。
    let empty = match fs::read_dir(dir) {
        Ok(mut it) => it.next().is_none(),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    };
    if empty { Ok(()) } else { Err(format!("{} 不是空文件夹，教程库只建在空文件夹里", dir.display())) }
}

/// 一次命令调用，出错带上命令名。
struct Run<'a> {
    engine: &'a Engine,
}

impl Run<'_> {
    fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        self.engine.exec(name, args, &Ctx::new(Actor::Cli)).map_err(|e| format!("{name}：{e}"))
    }

    fn id(&self, name: &str, args: Value) -> Result<String, String> {
        Ok(self.call(name, args)?["id"].as_str().ok_or(format!("{name} 没返回 id"))?.to_string())
    }
}

/// 样式覆盖的 TOML 文本：只写写了的键。
fn style(pairs: &[(&str, Option<&str>)]) -> Option<String> {
    let lines: Vec<String> = pairs.iter().filter_map(|(k, v)| v.map(|v| format!("{k} = \"{v}\""))).collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// 建一块框：ids 收进去，起名，上色；返回（节点 id，实例 id）。
fn frame(run: &Run, ids: &[String], name: &str, tint: &str, skin: Option<&str>) -> Result<(String, String), String> {
    let out = run.call("new_frame", json!({ "ids": ids, "at": [0.0, 0.0] }))?;
    let (node, instance) = (out["results"][0]["id"].as_str().ok_or("new_frame 没返回节点")?.to_string(), out["results"][1]["instance"].as_str().ok_or("new_frame 没返回实例")?.to_string());
    run.call("patch", json!({ "node": node, "title": name }))?;
    run.call("style", json!({ "target": instance, "style": style(&[("tint", Some(tint)), ("frame", skin)]) }))?;
    Ok((node, instance))
}

/// 往一个空库里建教程；成功回一句统计（调用方自己决定打印还是丢掉）。
pub fn run(engine: &Engine) -> Result<String, String> {
    let data: Data = toml::from_str(DATA).map_err(|e| format!("tutorial.toml 读不了：{e}"))?;
    let run = Run { engine };
    let deck = run.id("deck_create", json!({ "title": data.deck }))?;
    let [cw, ch] = data.layout.cell;
    let mut y = 0.0;
    // 区域名 → （框实例，区域第一行的 y）；传送门要等所有区域都建好才有去处。
    let mut areas: HashMap<String, (String, f64)> = HashMap::new();
    let mut frames: Vec<String> = vec![];
    let mut cards = 0;
    for area in &data.area {
        let rows = area.card.iter().map(|c| c.at[1]).chain(area.portal.iter().map(|p| p.at[1])).chain(area.sheet.iter().map(|s| s.at[1])).fold(0.0, f64::max);
        let mut by_key: HashMap<&str, String> = HashMap::new();
        let mut loose: Vec<String> = vec![];
        let mut in_sub: HashMap<&str, Vec<String>> = HashMap::new();
        for c in &area.card {
            let node = run.id("create", json!({ "title": c.title, "body": c.body, "status": "confirmed" }))?;
            let at = [c.at[0] * cw, y + c.at[1] * ch];
            let look = style(&[("face", c.face.as_deref()), ("heading", c.heading.as_deref()), ("tint", c.tint.as_deref())]);
            let placed = run.call("place", json!({ "node": node, "region": BOARD, "pos": at, "size": c.size.unwrap_or(data.layout.card), "style": look }))?;
            let instance = placed["instance"].as_str().ok_or("place 没返回实例")?.to_string();
            if c.lock {
                run.call("lock", json!({ "nodes": [node], "on": true }))?;
            }
            if c.flash {
                run.call("flashcard", json!({ "nodes": [node], "on": true, "deck": deck }))?;
            }
            match &c.sub {
                Some(s) => in_sub.entry(s.as_str()).or_default().push(instance.clone()),
                None => loose.push(instance.clone()),
            }
            if let Some(k) = &c.key {
                by_key.insert(k, node);
            }
            cards += 1;
        }
        // 子白板先建，再和散卡一起收进区域的大框。
        for s in &area.sub {
            let ids = in_sub.get(s.name.as_str()).ok_or(format!("子白板「{}」里没有卡", s.name))?;
            loose.push(frame(&run, ids, &s.name, &s.tint, None)?.1);
        }
        let (_, big) = frame(&run, &loose, &area.name, &area.tint, area.frame.as_deref())?;
        for s in &area.sheet {
            run.call("new_sheet", json!({ "pos": [s.at[0] * cw, y + s.at[1] * ch], "into": big }))?;
        }
        for l in &area.link {
            let (a, b) = (by_key.get(l.from.as_str()).ok_or(format!("没有 key：{}", l.from))?, by_key.get(l.to.as_str()).ok_or(format!("没有 key：{}", l.to))?);
            run.call("connect", json!({ "from": a, "to": b, "note": l.note }))?;
        }
        for s in &area.sticker {
            let t = by_key.get(s.on.as_str()).ok_or(format!("没有 key：{}", s.on))?;
            run.call("draw", json!({ "shape": "sticker", "target": t, "name": s.name }))?;
        }
        if area.map {
            frames.push(big.clone());
        }
        areas.insert(area.name.clone(), (big, y));
        y += rows * ch + data.layout.gap;
    }
    for area in &data.area {
        let (big, y0) = &areas[&area.name];
        for p in &area.portal {
            let to = &areas.get(&p.to).ok_or(format!("没有区域：{}", p.to))?.0;
            // new_portal 把根坐标换成框里的局部坐标；样式再用 update_portal 改一次。
            let made = run.call("new_portal", json!({ "to": to, "pos": [p.at[0] * cw, y0 + p.at[1] * ch], "into": big }))?;
            let component = made["results"][0]["component"].as_str().ok_or("new_portal 没返回组件")?;
            run.call("update_portal", json!({ "component": component, "look": p.look }))?;
        }
    }
    // 移成单独的地图放最后：原位留一枚传送门，已有的传送门仍指向这个框。
    for f in &frames {
        run.call("map", json!({ "frame": f, "out": true }))?;
    }
    for n in &data.inbox {
        run.call("create", json!({ "title": n.title, "body": n.body }))?;
    }
    Ok(format!("教程库建好了：{} 个区域、{cards} 张卡、{} 张在收集盒", data.area.len(), data.inbox.len()))
}
