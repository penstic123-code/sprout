#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picture_handles_require_selection_and_escape_cancels() {
        let mut state=Pictures::default();
        let h=Hit{index:1,r:[50.,50.,250.,150.],full:200.};
        state.hits.push(h);
        assert_eq!(state.cursor([249.,149.],1.),Some(Cursor::Grab));
        state.selected=Some(1);
        assert_eq!(state.cursor([249.,149.],1.),Some(Cursor::ResizeNwSe));
        assert_eq!(state.cursor([50.,149.],1.),Some(Cursor::ResizeNeSw));
        state.held=Some(Press{h,p:[249.,149.],mode:Mode::Size(1.),moved:true});
        state.scale=Some((1,0.5));
        assert!(state.esc());
        assert!(!state.holding() && state.scale.is_none());
        assert!(state.esc() && !state.selected());
    }
}

// Picture gestures belong to the open card. Only mouse-up creates an edit.
use super::{In, win::win_id};
use crate::{
    image_pick::Pick,
    ops::{PictureEdit as Edit, Request},
    page_typing::Typing,
};
use kb_scene::{
    draw::{Prim, Rect},
    page::{Doc, PageHit, Slot},
};
use kb_ui::{Cursor, Event, Flags, Ui, geom::contains};
use std::{path::PathBuf, sync::Arc};
type Pt = [f32; 2];
#[derive(Clone, Copy)]
struct Hit {
    index: usize,
    r: Rect,
    full: f32,
}
#[derive(Clone, Copy)]
enum Mode {
    Move,
    Size(f32),
    Crop,
}
struct Press {
    h: Hit,
    p: Pt,
    mode: Mode,
    moved: bool,
}
#[derive(Default)]
pub(super) struct Pictures {
    hits: Vec<Hit>,
    doc: Option<Arc<Doc>>,
    selected: Option<usize>,
    held: Option<Press>,
    last: Option<(usize, Pt, f64)>,
    menu: Option<Pt>,
    crop: bool,
    pub zoom: bool,
    pub scale: Option<(usize, f32)>,
    preview: Option<Rect>,
    marker: Option<f32>,
    pub drop: Option<(Pt, String)>,
    pick: Pick<Option<PathBuf>>,
    replacing: Option<(Arc<Doc>, usize)>,
}
const ITEMS: [(&str, &str); 5] = [
    ("pic_copy", "复制"),
    ("pic_change", "替换"),
    ("pic_crop", "裁剪"),
    ("pic_fit", "恢复大小"),
    ("pic_delete", "删除"),
];
fn clamp(r: Rect, p: Pt) -> Pt {
    [p[0].clamp(r[0], r[2]), p[1].clamp(r[1], r[3])]
}
fn request(d: &Doc, block: usize, edit: Edit) -> Request {
    Request::Picture {
        node: d.node,
        body: d.body.clone(),
        block,
        edit,
    }
}
fn target(doc: &Doc, slots: &[Slot], photos: &[(usize, [f32; 2])], y: f32) -> Option<(usize, f32)> {
    let rows = slots.iter().map(|s| (s.block, s.rows)).chain(photos.iter().copied());
    let (i, r) = rows.min_by(|a, b| {
        let dist = |r: [f32; 2]| (r[0] - y).max(y - r[1]).max(0.);
        dist(a.1).total_cmp(&dist(b.1))
    })?;
    let after = y > (r[0] + r[1]) * 0.5;
    let k = i + usize::from(after);
    Some((doc.blocks.get(k).map_or(doc.body.len(), |b| b.src.start), r[usize::from(after)]))
}
impl Pictures {
    pub fn selected(&self) -> bool {
        self.selected.is_some()
    }
    pub fn holding(&self) -> bool {
        self.held.is_some()
    }
    pub fn clear(&mut self) {
        self.selected = None;
        self.last = None;
        self.cancel();
        self.crop = false;
        self.zoom = false;
        self.menu = None;
    }
    pub fn cancel(&mut self) {
        self.held = None;
        self.marker = None;
        self.preview = None;
        self.scale = None;
    }
    pub fn esc(&mut self) -> bool {
        if self.menu.take().is_some() {
            return true;
        }
        if self.zoom || self.crop || self.holding() {
            self.zoom = false;
            self.crop = false;
            self.cancel();
            return true;
        }
        if !self.selected() {
            return false;
        }
        self.clear();
        true
    }
    fn act(&mut self, k: usize, out: &mut Vec<Request>) {
        let Some((d, i)) = self.doc.clone().zip(self.selected) else { return };
        let Some(src) = d.photos.get(&i).and_then(|p| p.src.as_ref()) else {
            return;
        };
        self.menu = None;
        self.last = None;
        match k {
            0 => out.push(Request::CopyPhoto(
                src.to_string(),
                Default::default(),
                crate::paste::ImageIntent::begin(),
            )),
            1 => {
                self.replacing = Some((d, i));
                self.pick
                    .start(|x| x.add_filter("图片", &["png", "jpg", "jpeg", "webp", "gif", "bmp"]).pick_file());
            }
            2 => self.crop = true,
            3 => {
                self.scale = None;
                out.push(request(&d, i, Edit::Width(1.)))
            }
            4 => {
                out.push(request(&d, i, Edit::Delete));
                self.clear()
            }
            _ => {}
        }
    }
    pub fn shortcut(&mut self, delete: bool, out: &mut Vec<Request>) -> bool {
        if !self.selected() {
            return false;
        }
        if !self.holding() {
            self.act(if delete { 4 } else { 0 }, out)
        }
        true
    }
    pub fn poll(&mut self, out: &mut Vec<Request>) {
        if let Some(file) = self.pick.take()
            && let Some((d, i)) = self.replacing.take()
            && let Some(file) = file
        {
            out.push(request(&d, i, Edit::Replace(file)));
        }
    }
    pub fn events(&mut self, events: &[Event], wid: u64, out: &mut Vec<Request>) {
        if self.menu.is_none() {
            return;
        }
        for (i, (name, _)) in ITEMS.iter().enumerate() {
            if events.iter().any(|e| matches!(e,Event::Clicked(id) if *id==win_id(wid,name))) {
                self.act(i, out);
                break;
            }
        }
    }
    fn hit(&self, p: Pt, d: f32) -> Option<(Hit, Mode)> {
        for &h in &self.hits {
            let r = h.r;
            if self.selected == Some(h.index) {
                if self.crop && contains(r, p) {
                    return Some((h, Mode::Crop));
                }
                if (r[3] - p[1]).abs() <= 10. * d {
                    for (x, k) in [(r[0], -1.), (r[2], 1.)] {
                        if (p[0] - x).abs() <= 10. * d {
                            return Some((h, Mode::Size(k)));
                        }
                    }
                }
            }
            if contains(r, p) {
                return Some((h, Mode::Move));
            }
        }
        None
    }
    pub fn cursor(&self, p: Pt, d: f32) -> Option<Cursor> {
        if self.zoom {
            return Some(Cursor::Hand);
        }
        let mode = self.held.as_ref().map(|g| g.mode).or_else(|| self.hit(p, d).map(|h| h.1))?;
        Some(match mode {
            Mode::Move if self.holding() => Cursor::Grabbing,
            Mode::Move => Cursor::Grab,
            Mode::Crop => Cursor::Cross,
            Mode::Size(k) if k < 0. => Cursor::ResizeNeSw,
            Mode::Size(_) => Cursor::ResizeNwSe,
        })
    }
    pub fn input(
        &mut self,
        f: &In,
        doc: &Arc<Doc>,
        canvas: Rect,
        at: Option<Pt>,
        typing: &mut Typing,
        photos: &[(usize, [f32; 2])],
        out: &mut Vec<Request>,
    ) -> bool {
        let input = f.input;
        let d = f.dpr;
        if !self.doc.as_ref().is_some_and(|prev| Arc::ptr_eq(prev, doc)) {
            self.clear();
            self.hits.clear();
            self.doc = Some(doc.clone());
        }
        if self.zoom {
            if input.pressed || input.context {
                self.zoom = false;
                self.last = None
            }
            return true;
        }
        if self.menu.is_some() {
            if input.pressed && !at.is_some_and(|p| contains(self.menu_rect(canvas, d), p)) {
                self.menu = None
            }
            return true;
        }
        if let Some(mut g) = self.held.take() {
            let Some(p) = input.pointer else {
                self.cancel();
                return true;
            };
            if !input.down && !input.released {
                self.cancel();
                return true;
            }
            let dx = p[0] - g.p[0];
            let dy = p[1] - g.p[1];
            let h = g.h;
            let r = h.r;
            g.moved |= dx.hypot(dy) > f.theme.edit.slop as f32 * d;
            if g.moved {
                self.last = None;
                match g.mode {
                    Mode::Size(side) => {
                        let w = r[2] - r[0];
                        let height = r[3] - r[1];
                        let delta = if dx.abs() >= dy.abs() { dx * 2. * side } else { dy * w / height.max(1.) };
                        let v = ((w + delta) / h.full).clamp((68. * d / h.full).clamp(0.05, 1.), 1.);
                        self.scale = Some((h.index, v));
                        if input.released {
                            out.push(request(doc, h.index, Edit::Width(v)))
                        }
                    }
                    Mode::Move => {
                        let to = target(doc, typing.slots(), photos, p[1]);
                        self.marker = to.filter(|_| contains(canvas, p)).map(|x| x.1);
                        if input.released {
                            if let Some((at, _)) = to.filter(|_| contains(canvas, p)) {
                                out.push(request(doc, h.index, Edit::Move(at)));
                            } else if !contains(canvas, p)
                                && contains(f.area, p)
                                && let Some(src) = doc.photos.get(&h.index).and_then(|ph| ph.src.as_ref())
                            {
                                self.drop = Some((p, src.to_string()));
                            }
                        }
                    }
                    Mode::Crop => {
                        let q = clamp(r, p);
                        let a = [q[0].min(g.p[0]), q[1].min(g.p[1]), q[0].max(g.p[0]), q[1].max(g.p[1])];
                        self.preview = Some(a);
                        if input.released && a[2] - a[0] > d * 3. && a[3] - a[1] > d * 3. {
                            let frac = std::array::from_fn(|k| (a[k] - r[k % 2]) / (r[k % 2 + 2] - r[k % 2]));
                            out.push(request(doc, h.index, Edit::Crop(frac)));
                            self.crop = false;
                        }
                    }
                }
            }
            if input.released {
                if !g.moved && matches!(g.mode, Mode::Move) {
                    self.last = Some((h.index, p, f.now))
                }
                self.marker = None;
                self.preview = None;
            } else {
                self.held = Some(g)
            }
            return true;
        }
        if !(input.pressed || input.context) {
            return false;
        }
        let Some(p) = at else {
            self.clear();
            return false;
        };
        let Some((h, mode)) = self.hit(p, d) else {
            self.clear();
            return false;
        };
        if input.shift || (!input.context && !self.crop && typing.photo_button(p)) {
            self.clear();
            return false;
        }
        typing.end();
        self.selected = Some(h.index);
        if input.context {
            self.menu = Some(p);
            self.crop = false;
            return true;
        }
        if matches!(mode, Mode::Move)
            && self.last.take().is_some_and(|(i, q, t)| {
                i == h.index
                    && f.now - t <= f.theme.ui.chat_width.double_secs as f64
                    && (p[0] - q[0]).hypot(p[1] - q[1]) <= f.theme.edit.slop as f32 * d
            })
        {
            self.zoom = true;
            return true;
        }
        if !input.released {
            self.held = Some(Press { h, p, mode, moved: false })
        } else {
            self.last = Some((h.index, p, f.now))
        }
        true
    }

    pub fn paint(&mut self, hits: &[(Rect, PageHit)], out: &mut Vec<Prim>, f: &In, canvas: Rect) {
        self.hits.clear();
        for (r, hit) in hits {
            if let PageHit::Picture(index, full) = hit {
                self.hits.push(Hit {
                    index: *index,
                    r: *r,
                    full: *full,
                })
            }
        }
        let Some(index) = self.selected else {return};
        let d = f.dpr;
        let paper = f.theme.ui_style("page_paper", &[]).fill.0;
        let color = f.theme.ui_style("scroll", &[]).fill.0;
        let line = |rect| Prim::Stroke {
            rect,
            color,
            radius: 3. * d,
            corner: 1.,
            width: 2. * d,
            dash: [0., 0.],
        };
        if self.zoom {
            if let Some(ph) = self.doc.as_ref().and_then(|doc| doc.photos.get(&index))
                && let Some(src) = &ph.src
            {
                let w = (canvas[2] - canvas[0]).min((canvas[3] - canvas[1]) * ph.aspect);
                let hh = w / ph.aspect;
                let x = (canvas[0] + canvas[2] - w) * 0.5;
                let y = (canvas[1] + canvas[3] - hh) * 0.5;
                out.push(Prim::Fill {
                    rect: canvas,
                    radius: 0.,
                    corner: 1.,
                    color: paper,
                });
                out.push(Prim::Image {
                    src: src.clone(),
                    rect: [x, y, x + w, y + hh],
                    alpha: 1.,
                });
            }
            return;
        }
        let Some(h) = self.hits.iter().find(|h| h.index==index) else {return};
        let r=h.r;
        out.push(line(self.preview.unwrap_or(r)));
        if self.crop {
            if let Some([a, b, c, e]) = self.preview {
                for rect in [[r[0], r[1], r[2], b], [r[0], e, r[2], r[3]], [r[0], b, a, e], [c, b, r[2], e]] {
                    if rect[2] > rect[0] && rect[3] > rect[1] {
                        out.push(Prim::Fill {
                            rect,
                            radius: 0.,
                            corner: 1.,
                            color: [paper[0], paper[1], paper[2], 0.7],
                        })
                    }
                }
            }
        } else {
            for x in [r[0], r[2]] {
                let sz = 5. * d;
                let rect = [x - sz, r[3] - sz, x + sz, r[3] + sz];
                out.push(Prim::Fill {
                    rect,
                    radius: sz,
                    corner: 1.,
                    color: paper,
                });
                out.push(line(rect))
            }
        }
        if let Some(y) = self.marker {
            out.push(Prim::Line {
                points: vec![[canvas[0] + 12. * d, y], [canvas[2] - 12. * d, y]],
                color,
                width: 3. * d,
            })
        }
    }
    fn menu_rect(&self, canvas: Rect, d: f32) -> Rect {
        let p = self.menu.unwrap_or_default();
        let w = (116. * d).min(canvas[2] - canvas[0]);
        let h = (180. * d).min(canvas[3] - canvas[1]);
        let x = p[0].min(canvas[2] - w).max(canvas[0]);
        let y = p[1].min(canvas[3] - h).max(canvas[1]);
        [x, y, x + w, y + h]
    }
    pub fn overlay(&self, ui: &mut Ui, f: &In, wid: u64, canvas: Rect) {
        if self.menu.is_some() {
            let r = self.menu_rect(canvas, f.dpr);
            let step = (r[3] - r[1]) / ITEMS.len() as f32;
            ui.surface(win_id(wid, "pic_panel"), r, "page_paper");
            for (i, (name, label)) in ITEMS.iter().enumerate() {
                let y = r[1] + i as f32 * step;
                ui.button_as(win_id(wid, name), [r[0], y, r[2], y + step], None, label, "enter_btn", Flags::default());
            }
        }
        if let Some(g) = &self.held
            && g.moved
            && matches!(g.mode, Mode::Move)
            && let Some(p) = f.input.pointer
            && let Some(src) = self.doc.as_ref().and_then(|doc| doc.photos.get(&g.h.index)).and_then(|ph| ph.src.clone())
        {
            let r = g.h.r;
            let s = (108. * f.dpr / (r[2] - r[0]).max(r[3] - r[1])).min(1.);
            let x = p[0] + 10. * f.dpr;
            let y = p[1] + 10. * f.dpr;
            ui.prims([Prim::Image {
                src,
                rect: [x, y, x + (r[2] - r[0]) * s, y + (r[3] - r[1]) * s],
                alpha: 0.8,
            }]);
            ui.cursor_hold(Cursor::Grabbing);
        }
    }
}
