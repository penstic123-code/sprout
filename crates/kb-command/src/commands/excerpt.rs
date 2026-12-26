//! 命令 excerpt：摘一段书里的字或一块区域，建成一张草稿卡（design/reading.md 第 3 节）。
//! 导入的对话也是来源：位置是第几轮（`turn`），整理从对话里摘段落成卡就用它（design/inbox.md 5.3）。
//! 一次改动：建卡 + `excerpt_of` 关系指向书卡 + 出处字段 `excerpt_at`，给了 pos 就同时摆上白板（给 board 就摆在那块白板的空位上），都不给进收集盒。
//! 框选的截图由调用方先经 `Store::import_file` 放进 files/（命令只收 files/ 里的文件名，不碰任意路径，也不在规划时写文件），
//! 所以和别的写命令一样能进 batch、能被预览；撤销不删文件（原始材料不删）。

use kb_domain::{board, card, deck, excerpt, media::{self, Media}, shelf, Change, Excerpt, Instance, Node, Note, Relation, RelationKind, Status};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{clock::today, command::*, ids::new_id, notes::node_id};

use super::place::put;

pub struct ExcerptCmd;

#[derive(Deserialize)]
struct Args {
    book: String,
    page: Option<u32>,
    cfi: Option<String>,
    turn: Option<u32>,
    #[serde(default)]
    rects: Vec<[f32; 4]>,
    #[serde(default)]
    quote: String,
    text: Option<String>,
    image: Option<String>,
    pos: Option<[f64; 2]>,
    /// 空字符串或「本书白板」按书卡 id 找读书白板，其他指定目标必须存在。
    board: Option<String>,
    region: Option<String>,
    parent: Option<String>,
    color: Option<String>,
    #[serde(default)]
    flashcard: bool,
}

impl Command for ExcerptCmd {
    fn name(&self) -> &'static str {
        "excerpt"
    }

    fn schema(&self) -> Value {
        obj(
            "摘录书或导入对话的文字或框选区域：建草稿卡并指回原文位置。给 pos 或 board 就摆上白板，否则进收集盒。返回卡 id。",
            &[
                ("book", id("书卡或对话卡的 id 或标题")),
                ("page", integer("PDF 页码（从 1）；page、cfi、turn 三选一")),
                ("cfi", string("EPUB 的 CFI")),
                ("turn", integer("对话轮次：`## 序号 · 说话人` 里的序号")),
                ("rects", array("PDF 矩形 [x, y, w, h]，页面坐标（点）", array("一个矩形", number("数值")))),
                ("quote", string("选中文字加前后文，换版本时找回位置")),
                ("text", string("摘下的原文；和 image 二选一")),
                ("image", string("files/ 里的截图文件名（先放好）；和 text 二选一")),
                ("pos", pair("中心 [x, y]")),
                ("board", id("用「本书白板」自动创建或复用本书的白板，也可指定已有白板的 id 或名称。不指定位置或白板时进收集盒。")),
                ("region", id("白板（区域、子白板或地图的 id 或名字），不写放用户眼前那块")),
                ("parent", id("放进哪个框（框的实例 id），pos 是框里的局部坐标")),
                ("color", string("标注框颜色名，如 sun/green/sky/coral/violet")),
                ("flashcard", boolean("摘录同时标为闪卡（flashcard: true），可省略")),
            ],
            &["book"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if [a.page.is_some(), a.cfi.is_some(), a.turn.is_some()].iter().filter(|&&x| x).count() != 1 {
            return Err("page、cfi、turn 要给一个、且只给一个".into());
        }
        let book = node_id(cx.snap, &a.book)?;
        // 轮的序号是模型写的：对话里真有这一轮才收，回跳才找得到。
        if let Some(t) = a.turn
            && !cx.snap.nodes[&book].body.lines().any(|l| l.strip_prefix("## ").and_then(excerpt::turn_of) == Some(t))
        {
            return Err(format!("这张卡里没有第 {t} 轮"));
        }
        let id = new_id();
        let body = match (&a.text, &a.image) {
            (Some(t), None) if !t.trim().is_empty() => t.trim().lines().map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n") + "\n",
            (None, Some(name)) => {
                if name.contains(['/', '\\']) || Media::of(name) != Some(Media::Image) {
                    return Err("image 是 files/ 里的图片文件名".into());
                }
                media::line(name, "") + "\n"
            }
            _ => return Err("text 和 image 要给一个、且只给一个".into()),
        };
        let at = Excerpt { page: a.page, cfi: a.cfi, turn: a.turn, rects: a.rects, quote: a.quote, at: today(), color: a.color };
        let book_title = &cx.snap.nodes[&book].title;
        // PDF / 书本摘录卡默认不带标题，来源（书名与页码）由 excerpt_of + excerpt_at 记录并在卡片背面展示；
        // 一键制卡时（且未写 ==...== 挖空）补上「书名 p.页码」或「书名」，保证复习队列问题和答案都非空。
        let mut title = match (at.page, at.turn) {
            (Some(_), _) => String::new(),
            (_, Some(t)) => format!("{book_title} #{t}"),
            _ => String::new(),
        };
        let mut props = vec![(excerpt::KEY.into(), at.raw())];
        if a.flashcard {
            props.push((deck::MARK.into(), deck::Mark::Card.raw()));
            let has_cloze = card::cards("", &body).iter().any(|c| c.kind == card::Type::Cloze);
            if title.is_empty() && !has_cloze {
                title = match at.page {
                    Some(p) => format!("{book_title} p.{p}"),
                    None => book_title.clone(),
                };
            }
        }
        let node = Node { id, kind: kb_domain::node::NOTE.into(), status: Status::Draft, title, body, aliases: vec![] };
        let relations = vec![Relation::new(id, book, RelationKind::Semantic(excerpt::RELATION.into()))];
        let note = Note { node, relations, props };
        let mut changes = vec![Change::Note { before: None, after: Some(note) }];
        let mut out = json!({ "id": id });
        match (a.pos, a.region.as_deref(), a.parent.as_deref(), a.board.as_deref()) {
            (Some(pos), _, _, _) => {
                let (space, made) = crate::target::space(cx, a.region.as_deref(), a.parent.as_deref())?;
                let (placed, inst) = put(cx, id, space, pos, None, None)?;
                changes.extend(made.into_iter().chain(placed));
                out["instance"] = json!(inst);
                out["region"] = json!(space.region());
            }
            (None, Some(_), _, _) | (None, _, Some(_), _) => {
                let (space, made) = crate::target::space(cx, a.region.as_deref(), a.parent.as_deref())?;
                let near = crate::target::near(cx, space);
                let got = crate::spot::room_in(cx.snap, cx.geo(), space.region(), space.parent(), near, cx.settings.space.slot, &cx.busy());
                let moves = crate::spot::moved(cx.snap, &got.moves);
                let (placed, inst) = put(cx, id, space, got.pos, None, None)?;
                changes.extend(made.into_iter().chain(moves).chain(placed));
                out["instance"] = json!(inst);
                if let Some(frame_id) = space.parent() {
                    out["frame"] = json!(frame_id);
                }
                out["region"] = json!(space.region());
            }
            (None, None, None, Some(b)) => {
                let bt = b.trim();
                let is_book_board = bt.is_empty() || bt == book_title.trim() || bt == "本书白板";
                if is_book_board {
                    let (space, pos) = match board::reading_space(cx.snap, book, book_title) {
                        Some(space @ board::Space::Root(region)) => (space, super::inbox::spot(cx, region)),
                        Some(space @ board::Space::Frame { region, frame }) => {
                            let got = crate::spot::room_in(cx.snap, cx.geo(), region, Some(frame), None, cx.settings.space.slot, &cx.busy());
                            changes.extend(crate::spot::moved(cx.snap, &got.moves));
                            (space, got.pos)
                        }
                        None => {
                            if !cx.snap.regions.contains_key(&shelf::ID) {
                                changes.push(Change::Region { before: None, after: Some(shelf::region()) });
                            }
                            let hub_id = new_id();
                            let frame = new_id();
                            let hub = Node { id: hub_id, kind: board::KIND.into(), status: Status::Draft, title: book_title.clone(), body: String::new(), aliases: vec![] };
                            let props = vec![(board::READING_BOOK.into(), kb_domain::prop::text_raw(&book.to_string()))];
                            changes.push(Change::Note { before: None, after: Some(Note { node: hub, relations: vec![], props }) });
                            changes.push(Change::Instance {
                                before: None,
                                after: Some(Instance { id: frame, node: hub_id, region: shelf::ID, parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None }),
                            });
                            (board::Space::Frame { region: shelf::ID, frame }, [0.0; 2])
                        }
                    };
                    let (placed, inst) = put(cx, id, space, pos, None, None)?;
                    changes.extend(placed);
                    out["instance"] = json!(inst);
                    out["region"] = json!(space.region());
                    if let Some(frame_id) = space.parent() { out["frame"] = json!(frame_id); }
                } else {
                    let (space, made) = crate::target::space(cx, Some(bt), None)?;
                    let near = crate::target::near(cx, space);
                    let got = crate::spot::room_in(cx.snap, cx.geo(), space.region(), space.parent(), near, cx.settings.space.slot, &cx.busy());
                    let moves = crate::spot::moved(cx.snap, &got.moves);
                    let (placed, inst) = put(cx, id, space, got.pos, None, None)?;
                    changes.extend(made.into_iter().chain(moves).chain(placed));
                    out["instance"] = json!(inst);
                    if let Some(frame_id) = space.parent() {
                        out["frame"] = json!(frame_id);
                    }
                    out["region"] = json!(space.region());
                }
            }
            (None, None, None, None) => {}
        }
        Ok(Plan::write(changes, out))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kb_domain::{card, deck::{self, Mark}, Actor, Id, Store};
    use serde_json::json;

    use crate::{commands::tests::MemStore, Ctx, Engine, Settings};

    #[test]
    fn excerpt_with_flashcard_sets_mark_prompt_and_undoes_in_one_step() {
        let store = Arc::new(MemStore::default());
        let engine = Engine::new(store.clone(), Settings::load(None).unwrap());
        let ctx = Ctx::new(Actor::User);
        let book: Id = engine.exec("create", json!({ "title": "卡片笔记写作法", "kind": "source" }), &ctx).unwrap()["id"].as_str().unwrap().parse().unwrap();

        // 1. PDF 摘录一键制卡：标为闪卡，标题为「书名 p.页码」，问答均非空，且在 review_queue 中可见。
        let pdf_res = engine
            .exec(
                "excerpt",
                json!({
                    "book": book.to_string(),
                    "page": 12,
                    "rects": [[10.0, 20.0, 100.0, 14.0]],
                    "text": "只有把想法写下来，思考才算真正开始。",
                    "flashcard": true
                }),
                &ctx,
            )
            .unwrap();
        let pdf_card_id: Id = pdf_res["id"].as_str().unwrap().parse().unwrap();
        let snap = store.snapshot();
        let pdf_node = &snap.nodes[&pdf_card_id];
        assert_eq!(deck::mark(&snap, pdf_node), Some(Mark::Card));
        assert_eq!(pdf_node.title, "卡片笔记写作法 p.12");
        let pdf_cards = card::cards(&pdf_node.title, &pdf_node.body);
        assert_eq!(pdf_cards.len(), 1);
        assert_eq!(pdf_cards[0].question, "卡片笔记写作法 p.12");
        assert_eq!(pdf_cards[0].answer, "> 只有把想法写下来，思考才算真正开始。");

        let queue = engine.exec("review_queue", json!({}), &ctx).unwrap();
        assert_eq!(queue["new"].as_array().unwrap().len(), 1);
        assert_eq!(queue["new"][0]["question"], "卡片笔记写作法 p.12");

        // 2. EPUB CFI 摘录一键制卡：标题为书名，问答均非空。
        let epub_res = engine
            .exec(
                "excerpt",
                json!({
                    "book": book.to_string(),
                    "cfi": "epubcfi(/6/4!/4/2)",
                    "text": "好笔记是能互相对话的网。",
                    "flashcard": true
                }),
                &ctx,
            )
            .unwrap();
        let epub_card_id: Id = epub_res["id"].as_str().unwrap().parse().unwrap();
        let snap = store.snapshot();
        let epub_node = &snap.nodes[&epub_card_id];
        assert_eq!(deck::mark(&snap, epub_node), Some(Mark::Card));
        assert_eq!(epub_node.title, "卡片笔记写作法");
        let epub_cards = card::cards(&epub_node.title, &epub_node.body);
        assert_eq!(epub_cards.len(), 1);
        assert_eq!(epub_cards[0].question, "卡片笔记写作法");
        assert_eq!(epub_cards[0].answer, "> 好笔记是能互相对话的网。");

        // 3. 含 ==...== 挖空时保留空标题并生成挖空卡；不传 flashcard 时保持普通摘录。
        let cloze_res = engine
            .exec(
                "excerpt",
                json!({
                    "book": book.to_string(),
                    "cfi": "epubcfi(/6/4!/4/4)",
                    "text": "FSRS 用 ==稳定度== 刻画记忆强度。",
                    "flashcard": true
                }),
                &ctx,
            )
            .unwrap();
        let cloze_id: Id = cloze_res["id"].as_str().unwrap().parse().unwrap();
        let plain_res = engine
            .exec(
                "excerpt",
                json!({
                    "book": book.to_string(),
                    "page": 5,
                    "text": "普通摘录不标闪卡。"
                }),
                &ctx,
            )
            .unwrap();
        let plain_id: Id = plain_res["id"].as_str().unwrap().parse().unwrap();
        let snap = store.snapshot();
        assert_eq!(snap.nodes[&cloze_id].title, "");
        assert_eq!(card::cards(&snap.nodes[&cloze_id].title, &snap.nodes[&cloze_id].body)[0].kind, card::Type::Cloze);
        assert_eq!(deck::mark(&snap, &snap.nodes[&plain_id]), None);
        assert_eq!(snap.nodes[&plain_id].title, "");

        // 4. 一步撤销：卡片、关系与属性一并清除。
        engine.exec("undo", json!({ "ops": [pdf_res["op"]] }), &ctx).unwrap();
        engine.exec("undo", json!({ "ops": [epub_res["op"]] }), &ctx).unwrap();
        let snap = store.snapshot();
        assert!(!snap.nodes.contains_key(&pdf_card_id));
        assert!(!snap.nodes.contains_key(&epub_card_id));
        assert!(snap.relations.iter().filter(|r| r.live()).all(|r| r.from != pdf_card_id && r.from != epub_card_id));
    }

    #[test]
    fn excerpt_respects_main_board_and_subframe_after_book_frame_exists() {
        use kb_domain::{board, shelf};

        let store = Arc::new(MemStore::default());
        let settings = Settings::load(None).unwrap();
        let engine = Engine::new(store.clone(), settings.clone());
        let ctx = Ctx::new(Actor::User);

        let book: Id = engine.exec("create", json!({ "title": "系统之美", "kind": "source" }), &ctx).unwrap()["id"].as_str().unwrap().parse().unwrap();

        // 先在读书白板做一条摘录，建立 book_frame。
        let first = engine
            .exec("excerpt", json!({ "book": book.to_string(), "page": 1, "text": "第一条进入读书白板", "board": "" }), &ctx)
            .unwrap();
        let book_frame: Id = first["frame"].as_str().unwrap().parse().unwrap();
        assert_eq!(first["region"], json!(shelf::ID));

        // 切到主白板：即使 book_frame 已存在，也应落入主白板根空间而非塞回 book_frame。
        let on_main = engine
            .exec("excerpt", json!({ "book": book.to_string(), "page": 2, "text": "第二条去主白板", "region": settings.space.default_board }), &ctx)
            .unwrap();
        let main_inst: Id = on_main["instance"].as_str().unwrap().parse().unwrap();
        let snap = store.snapshot();
        let main_reg = snap.region_named(&settings.space.default_board).unwrap().id;
        assert_eq!(snap.instance(main_inst).unwrap().region, main_reg);
        assert_eq!(snap.instance(main_inst).unwrap().parent, None);
        assert!(on_main.get("frame").is_none());

        // 建一个独立地图与子框（位于 shelf::ID 内），摘录传入 region=shelf::ID, parent=map_frame/sub_frame 时应直接落进该框，绝不建出 ULID 幽灵框。
        let map_res = engine.exec("map", json!({ "new": true, "title": "专题地图" }), &ctx).unwrap();
        let map_frame: Id = map_res["frame"].as_str().unwrap().parse().unwrap();
        let sub_res = engine.exec("new_frame", json!({ "into": map_frame.to_string(), "at": [0.0, 0.0] }), &ctx).unwrap();
        let sub_frame: Id = sub_res["results"][1]["instance"].as_str().unwrap().parse().unwrap();

        let frames_before = store.snapshot().instances.iter().filter(|i| store.snapshot().nodes.get(&i.node).is_some_and(|n| n.kind == board::KIND)).count();
        let in_sub = engine
            .exec(
                "excerpt",
                json!({ "book": book.to_string(), "page": 3, "text": "第三条去子框", "region": shelf::ID.to_string(), "parent": sub_frame.to_string() }),
                &ctx,
            )
            .unwrap();
        let sub_inst: Id = in_sub["instance"].as_str().unwrap().parse().unwrap();
        let snap = store.snapshot();
        assert_eq!(snap.instance(sub_inst).unwrap().region, shelf::ID);
        assert_eq!(snap.instance(sub_inst).unwrap().parent, Some(sub_frame));
        assert_ne!(snap.instance(sub_inst).unwrap().parent, Some(book_frame));
        let frames_after = snap.instances.iter().filter(|i| snap.nodes.get(&i.node).is_some_and(|n| n.kind == board::KIND)).count();
        assert_eq!(frames_before, frames_after, "不应新建任何幽灵框");
    }
}
