//! 固定系统页（`SYSTEM_PAGES`，日程）和它的模板对齐：模板是这种页上块的唯一来源（design/views.md「页面」）。
//! 页面只在第一次建时照模板建一次，模板后来加了块，旧库里的页面就缺（日程页本周档的两块曾因此空着）；
//! 所以打开库时对每张固定页跑一遍这里：缺的块补上，已有的块位置、大小回到模板的，id 和块里的数据不动。
//! 按（标题, 画法）认块；对齐后再算一遍什么都不改，重复打开不会多出块。主页用户能改，不在这里。

use kb_domain::{Change, Component, view};

use crate::{command::Cx, page_template};

/// 页面名为 `template` 的那张固定页要做的改动（没有这张页、或已经对齐就是空的）。
pub fn changes(cx: &Cx, template: &str) -> Result<Vec<Change>, String> {
    let Some(region) = cx.snap.page_from(template) else { return Ok(Vec::new()) };
    let cfg = &cx.settings.page;
    let mut have: Vec<&Component> = cx.snap.components.values().filter(|c| c.region == region.id).collect();
    have.sort_by_key(|c| c.id);
    let ident = |kind: &str, data: &str| -> Option<(String, &'static str)> {
        let v: view::View = (kind == view::KIND).then(|| serde_json::from_str(data).ok()).flatten()?;
        Some((v.title, v.show.key()))
    };
    let mut taken = vec![false; have.len()];
    let mut out = Vec::new();
    for b in page_template::template(template)?.blocks {
        let want = page_template::component(&b, b.at.unwrap_or([0.0, 0.0]), region.id, cfg)?;
        let key = ident(&want.kind, &want.data);
        let found = key.is_some().then(|| have.iter().enumerate().find(|(i, c)| !taken[*i] && ident(&c.kind, &c.data) == key).map(|(i, _)| i)).flatten();
        match found {
            Some(i) => {
                taken[i] = true;
                let c = have[i];
                if c.pos != want.pos || c.size != want.size || c.data != want.data {
                    out.push(Change::Component { before: Some(c.clone()), after: Some(Component { pos: want.pos, size: want.size, data: want.data, ..c.clone() }) });
                }
            }
            None => out.push(Change::Component { before: None, after: Some(want) }),
        }
    }
    Ok(out)
}
