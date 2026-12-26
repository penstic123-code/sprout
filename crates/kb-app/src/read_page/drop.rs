//! 阅读选区的第二次拖动。和动作条共用摘录、框图裁剪及出处信息，只替换明确指定的落点。
use kb_domain::Snapshot;
use kb_scene::draw::Point;
use serde_json::Value;

use super::ReadPage;
use crate::{cross_drop::{Source, Target}, ops::Request};

fn destination(args: &mut Value, target: Target, at: Option<Value>) {
    if matches!(target, Target::Place | Target::Inbox) && let Some(obj) = args.as_object_mut() {
        for key in ["region", "parent", "board", "pos"] { obj.remove(key); }
        if let Some(Value::Object(pos)) = at { obj.extend(pos); }
    }
}

impl ReadPage {
    pub(crate) fn cancel_carry(&mut self) -> bool {
        self.reading.as_mut().is_some_and(|r| r.cancel_carry())
    }

    pub(crate) fn drag_source(&mut self, input: &kb_ui::Input, theme: &kb_theme::Theme, dpr: f32) -> Option<Source> {
        self.reading.as_mut()?.preflight(input, theme, dpr)
    }

    pub(crate) fn take_drop(&mut self) -> Option<(Source, Point)> {
        self.reading.as_mut()?.take_drop()
    }

    /// 拖文字到对话只引用文字，不落库、不联网。保留书上的选区以便继续摘录。
    pub(crate) fn quote(&self) -> Option<String> {
        let r = self.reading.as_ref()?;
        let text = r.copy_text()?.trim();
        if text.is_empty() { return None; }
        let title = &r.book.title;
        Some(format!("《{title}》\n{text}"))
    }

    pub(crate) fn drop_excerpt(&mut self, snap: &Snapshot, target: Target, at: Option<Value>) {
        if !matches!(target, Target::Inbox | Target::Board | Target::Flash | Target::Place) || (target == Target::Place && at.is_none()) {
            return;
        }
        let Some(r) = self.reading.as_mut() else { return };
        let book = r.book.id;
        let flash = target == Target::Flash;
        let (req, job) = r.trigger_excerpt_with(snap, false, flash);
        if req.is_none() && job.is_none() { return; }
        let tag = self.next_token;
        self.next_token += 1;
        if flash { self.card_tags.insert(tag); }
        if target == Target::Place || flash { self.fixed_tags.insert(tag); }
        if let Some((Request::Act("excerpt", mut args, _), _)) = req {
            destination(&mut args, target, at);
            self.out.push(Request::Act("excerpt", args, tag));
        } else if let Some(mut job) = job {
            destination(&mut job.args, target, at);
            job.tag = tag;
            self.submit_crop(book, job);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn drop_replaces_only_placement_and_keeps_anchors() {
        let original = json!({"book":"book","board":"","region":"old","parent":"old","cfi":"/4/2","quote":"context","rects":[[1,2,3,4]],"color":"lime","page":3});
        let mut args = original.clone();
        destination(&mut args, Target::Place, Some(json!({"parent":"here","pos":[2,4]})));
        assert_eq!(args["parent"], "here");
        assert_eq!(args["pos"], json!([2,4]));
        assert!(args.get("region").is_none() && args.get("board").is_none());
        for k in ["book", "cfi", "quote", "rects", "color", "page"] { assert_eq!(args[k], original[k]); }
        destination(&mut args, Target::Inbox, None);
        assert!(args.get("parent").is_none() && args.get("pos").is_none());
        let mut same = original.clone();
        destination(&mut same, Target::Flash, None);
        assert_eq!(same, original);
    }
}
