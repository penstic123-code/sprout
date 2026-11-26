//! 命令 excerpt：摘一段书里的字或一块区域，建成一张草稿卡（design/reading.md 第 3 节）。
//! 一次改动：建卡 + `excerpt_of` 关系指向书卡 + 出处字段 `excerpt_at`，给了 pos 就同时摆上白板（给 board 就摆在那块白板的空位上），都不给进收集盒。
//! 框选的截图由调用方先经 `Store::import_file` 放进 files/（命令只收 files/ 里的文件名，不碰任意路径，也不在规划时写文件），
//! 所以和别的写命令一样能进 batch、能被预览；撤销不删文件（原始材料不删）。

use kb_domain::{excerpt, media::{self, Media}, Change, Excerpt, Node, Note, Relation, RelationKind, Status};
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
    #[serde(default)]
    rects: Vec<[f32; 4]>,
    #[serde(default)]
    quote: String,
    text: Option<String>,
    image: Option<String>,
    pos: Option<[f64; 2]>,
    /// 不给 pos 时放到这块白板（区域名或 id，没有就新建）的空位上：阅读页的"摘"放进这本书的读书白板（reading.md 第 2 节）。
    board: Option<String>,
    #[serde(default = "main")]
    region: String,
    parent: Option<String>,
}

fn main() -> String {
    "main".into()
}

impl Command for ExcerptCmd {
    fn name(&self) -> &'static str {
        "excerpt"
    }

    fn schema(&self) -> Value {
        obj(
            "摘一段书里的字（text）或一块框选区域（image）：建一张草稿卡，指回书卡和原文位置（给 pos 就摆上白板，不给进收集盒）。返回卡的 id。",
            &[
                ("book", id("书卡 id 或标题")),
                ("page", integer("PDF 页码，从 1 数；和 cfi 二选一")),
                ("cfi", string("EPUB 的 CFI；和 page 二选一")),
                ("rects", array("PDF 的矩形 [x, y, w, h]（页面坐标，点）", array("一个矩形", number("数值")))),
                ("quote", string("选中文字和前后一小段，书换版本时用来找回位置")),
                ("text", string("摘下的原文；和 image 二选一")),
                ("image", string("框选截图在 files/ 里的文件名（调用方先放好）；和 text 二选一")),
                ("pos", pair("中心位置 [x, y]；pos 和 board 都不写就只建卡、进收集盒")),
                ("board", id("不写 pos 时放到这块白板（区域名或 id，没有就新建）离已有卡最近的空位上")),
                ("region", id("区域 id 或名字，默认 main")),
                ("parent", id("放进哪个框（框的实例 id），pos 是框里的局部坐标")),
            ],
            &["book"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if a.page.is_some() == a.cfi.is_some() {
            return Err("page 和 cfi 要给一个、且只给一个".into());
        }
        let book = node_id(cx.snap, &a.book)?;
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
        let at = Excerpt { page: a.page, cfi: a.cfi, rects: a.rects, quote: a.quote, at: today() };
        let book_title = &cx.snap.nodes[&book].title;
        let title = match at.page {
            Some(p) => format!("{book_title} p.{p}"),
            None => book_title.clone(),
        };
        let node = Node { id, kind: "note".into(), status: Status::Draft, title, body, aliases: vec![] };
        let relations = vec![Relation::new(id, book, RelationKind::Semantic(excerpt::RELATION.into()))];
        let note = Note { node, relations, props: vec![(excerpt::KEY.into(), at.raw())] };
        let mut changes = vec![Change::Note { before: None, after: Some(note) }];
        let mut out = json!({ "id": id });
        let at = match (a.pos, a.board.as_deref()) {
            (Some(pos), _) => Some((a.region.as_str(), pos)),
            (None, Some(b)) => Some((b, cx.snap.region_named(b).map_or([0.0; 2], |r| super::inbox::spot(cx, r.id)))),
            (None, None) => None,
        };
        if let Some((region, pos)) = at {
            let (placed, inst, region) = put(cx.snap, id, region, pos, None, a.parent.as_deref(), None)?;
            changes.extend(placed);
            out["instance"] = json!(inst);
            out["region"] = json!(region);
        }
        Ok(Plan::write(changes, out))
    }
}
