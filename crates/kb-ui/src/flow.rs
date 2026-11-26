//! 自己断行：一串带记号的文字（普通 / 粗体 / 代码）按宽度排成几行，每行几段同记号的文字。
//! 宽度由调用方的 Measure 量（和画的是同一套排版）。在哪里可以断、哪些标点不放行首，和白板卡片同一份规则
//! （`kb_scene::measure::tokens` / `closing`）；一个词比一整行还宽时逐字断。单位全是排版单位（逻辑像素）。

use kb_scene::measure::{closing, tokens};

use crate::{markdown::Mark, measure::Measure};

/// 一行里的一段：从 x 起，同一种记号。
#[derive(Clone, Debug)]
pub struct Seg {
    pub x: f32,
    pub text: String,
    pub mark: Mark,
    /// 这一段的宽度（链接要按它定点击的范围）。
    pub w: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Lines {
    pub lines: Vec<Vec<Seg>>,
    /// 最宽那行的宽度。
    pub width: f32,
}

/// 每种记号的（字号, 字重, 字距 em）。字距和画的时候同一个值，量的宽才对得上。
pub type Faces<'a> = dyn Fn(Mark) -> (f32, f32, f32) + 'a;

pub fn flow(runs: &[(Mark, String)], max: f32, font: &str, face: &Faces<'_>, m: &mut dyn Measure) -> Lines {
    let mut out = Lines { lines: vec![Vec::new()], width: 0.0 };
    let mut x = 0.0;
    for (mark, text) in runs {
        let (size, weight, tracking) = face(*mark);
        for tok in tokens(text) {
            let mut w = m.width(tok, font, size, weight, tracking);
            // 放不下就换行（句号逗号这类不放行首，宁可这一行略超）；换行后行首的空格不要。
            if x > 0.0 && x + w > max && !tok.starts_with(closing) {
                out.width = out.width.max(x);
                out.lines.push(Vec::new());
                x = 0.0;
                if tok.trim().is_empty() {
                    continue;
                }
            }
            if w > max {
                // 一个词比一行还宽：逐字放。
                for (i, c) in tok.char_indices() {
                    let s = &tok[i..i + c.len_utf8()];
                    let cw = m.width(s, font, size, weight, tracking);
                    if x > 0.0 && x + cw > max {
                        out.width = out.width.max(x);
                        out.lines.push(Vec::new());
                        x = 0.0;
                    }
                    put(&mut out, x, s, cw, *mark);
                    x += cw;
                }
                w = 0.0;
            } else {
                put(&mut out, x, tok, w, *mark);
            }
            x += w;
        }
    }
    out.width = out.width.max(x);
    out
}

/// 接到本行最后一段后面（同记号就并成一段，少出几个文字图元）。
fn put(out: &mut Lines, x: f32, s: &str, w: f32, mark: Mark) {
    let line = out.lines.last_mut().expect("至少一行");
    match line.last_mut() {
        Some(seg) if seg.mark == mark => {
            seg.text.push_str(s);
            seg.w += w;
        }
        _ => line.push(Seg { x, text: s.to_string(), mark, w }),
    }
}
