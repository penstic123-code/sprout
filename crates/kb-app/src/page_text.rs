//! 编辑页的排版器：建它要注册字体、扫系统字体，一次要一会儿，所以程序起来时就在后台建好，界面线程第一次要用时取走
//! （那时早建完了；万一还没建完就等它，不在界面线程上从头建）。页上正文折行（kb_scene::page::Wrap）和打字的光标、选区（Field）
//! 用它同一个，量的、点的、画的是同一份排版。

use std::{sync::Arc, thread::{self, JoinHandle}};

use kb_render::text::{spans, style};
use kb_scene::{draw::Text, page::Wrap};
use kb_text::{Measure, Measurer, Typesetter};

pub struct PageText {
    ready: Option<Measurer>,
    building: Option<JoinHandle<Measurer>>,
}

impl Default for PageText {
    fn default() -> Self {
        Self { ready: None, building: Some(thread::spawn(Measurer::default)) }
    }
}

impl PageText {
    fn get(&mut self) -> &mut Measurer {
        let building = &mut self.building;
        self.ready.get_or_insert_with(|| building.take().map_or_else(Measurer::default, |h| h.join().expect("建排版器的线程不会出错")))
    }

    /// 打字（Field）用的排版器。
    pub fn ts(&mut self) -> &mut Typesetter {
        self.get().typesetter()
    }
}

impl Wrap for PageText {
    fn wrap(&mut self, t: &Text) -> (f32, Arc<[[f32; 3]]>) {
        let sp = spans(t);
        let l = self.get().lines(&style(t, &sp));
        (l.height, l.rows)
    }

    fn marks(&mut self, t: &Text) -> Arc<[(usize, [f32; 4])]> {
        let sp = spans(t);
        self.get().lines(&style(t, &sp)).marks
    }
}
