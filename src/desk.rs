//! The frame of the window, laid out like the original's: shelf tabs, tool bar, the buttons above
//! each view, the item tree, channels, groups, images and the command line. Sizes and colours were
//! measured in a picture of the original window.
use crate::anim::CHANS;
use crate::app::*;
use crate::cmds::Ext;
use crate::mesh::Mode;
use crate::scene::*;
use crate::shelf::{LeftTab, Shelf};
use crate::tools::*;
use crate::ui::*;
use crate::view::{Look, Snap, Style};
use crate::viewport::Nav;
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Key, Layout, Painter, Popup, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, vec2};
use std::collections::{HashMap, HashSet};

pub const DARK: Color32 = hex(0x282828);
pub const LIGHT: Color32 = hex(0x686868);
pub const RIM: Color32 = hex(0x303030);
const LINE: Color32 = hex(0x4e4e4e);
pub const FAINT: Color32 = hex(0x8a8a8a);
const LIT: Color32 = hex(0xf49c1c);
const TEAL: Color32 = hex(0x4fd0d8);
const STAR: Color32 = hex(0xe2de62);
const ROOT: u32 = u32::MAX;

/// An arrangement of the window kept under its own tab.
#[derive(Clone)]
pub struct Own {
    shelf: Shelf,
    kit: Shelf,
    left: LeftTab,
    show: [bool; 5],
}
/// What the frame of the window remembers.
pub struct Desk {
    fav: [bool; 11],
    only: bool,
    own: Vec<Own>,
    /// The tool bar is folded away.
    bare: bool,
    /// The view takes the whole window.
    pub wide: bool,
    /// 1: the upper right part takes the whole height, 2: the lower one.
    tall: u8,
    /// What happens to a file dropped on the window: 0 by its kind, 1 open, 2 add to the scene.
    pub on_drop: u8,
    line: String,
    said: Vec<String>,
    back: usize,
    filter: Option<String>,
    /// The item list without steps, and only one kind of item: 0 is every kind.
    flat: bool,
    kind: usize,
    shut: HashSet<u32>,
    thumbs: HashMap<usize, egui::TextureHandle>,
    /// A new fusion is selected right away.
    pub auto_select: bool,
    pub names: crate::kitdo::Names,
    /// The commands on the person's own toolbox.
    pub bench: Vec<Cmd>,
    pub bench_open: bool,
    pub bench_find: String,
    pub deck: crate::deck::Deck,
    pub parts: crate::lay::Parts,
}
impl Default for Desk {
    fn default() -> Self {
        Desk {
            fav: [true; 11],
            only: false,
            own: vec![],
            bare: false,
            wide: false,
            tall: 0,
            on_drop: 0,
            line: String::new(),
            said: vec![],
            back: 0,
            filter: None,
            flat: false,
            kind: 0,
            shut: HashSet::new(),
            thumbs: HashMap::new(),
            auto_select: true,
            names: Default::default(),
            bench: vec![],
            bench_open: false,
            bench_find: String::new(),
            deck: Default::default(),
            parts: Default::default(),
        }
    }
}

// ---------------------------------------------------------------- small drawings

/// Line pictures on a 16 by 16 grid.
pub fn glyph(p: &Painter, c: Pos2, name: &str, col: Color32, k: f32) {
    let at = |x: f32, y: f32| c + vec2(x - 8.0, y - 8.0) * k;
    let s = Stroke::new((1.25 * k).max(1.0), col);
    let line = |l: &[(f32, f32)]| {
        p.add(Shape::line(l.iter().map(|q| at(q.0, q.1)).collect(), s));
    };
    let fill = |l: &[(f32, f32)], c: Color32| {
        p.add(Shape::convex_polygon(l.iter().map(|q| at(q.0, q.1)).collect(), c, Stroke::NONE));
    };
    let ring = |x: f32, y: f32, r: f32| {
        p.circle_stroke(at(x, y), r * k, s);
    };
    let dot = |x: f32, y: f32, r: f32, c: Color32| {
        p.circle_filled(at(x, y), r * k, c);
    };
    let boxed = |x: f32, y: f32, w: f32, h: f32| {
        p.rect_stroke(Rect::from_min_max(at(x, y), at(x + w, y + h)), 1.0, s, StrokeKind::Middle);
    };
    let full = |x: f32, y: f32, w: f32, h: f32, c: Color32| {
        p.rect_filled(Rect::from_min_max(at(x, y), at(x + w, y + h)), 0.0, c);
    };
    let arc = |x: f32, y: f32, r: f32, a: f32, b: f32| -> [(f32, f32); 2] {
        let l: Vec<(f32, f32)> = (0..=14).map(|i| a + (b - a) * i as f32 / 14.0).map(|t| (x + r * t.cos(), y + r * t.sin())).collect();
        line(&l);
        [l[13], l[14]]
    };
    let gear = |x: f32, y: f32, r: f32| {
        ring(x, y, r * 0.62);
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::FRAC_PI_4;
            line(&[(x + r * 0.7 * a.cos(), y + r * 0.7 * a.sin()), (x + r * a.cos(), y + r * a.sin())]);
        }
    };
    match name {
        "flow" => {
            boxed(3.0, 2.5, 8.0, 3.0);
            boxed(5.0, 10.5, 8.0, 3.0);
            line(&[(11.0, 4.0), (14.0, 4.0), (14.0, 8.0), (2.0, 8.0), (2.0, 12.0), (5.0, 12.0)]);
        }
        "uv" => {
            for (x, y) in [(1.5, 6.0), (5.5, 6.0), (9.5, 6.0), (5.5, 2.0), (5.5, 10.0)] {
                boxed(x, y, 4.0, 4.0);
            }
        }
        "frame" => {
            for (x, y, a, b) in [(2.0, 2.0, 3.0, 3.0), (14.0, 2.0, -3.0, 3.0), (2.0, 14.0, 3.0, -3.0), (14.0, 14.0, -3.0, -3.0)] {
                line(&[(x + a, y), (x, y), (x, y + b)]);
            }
            fill(&[(6.5, 5.0), (11.0, 8.0), (6.5, 11.0)], col);
        }
        "four" => [(4.5, 4.5), (11.5, 4.5), (4.5, 11.5), (11.5, 11.5)].iter().for_each(|q| ring(q.0, q.1, 2.4)),
        "man" => {
            dot(8.0, 2.4, 1.7, col);
            line(&[(1.5, 4.8), (6.5, 5.6), (9.5, 5.6), (14.5, 4.8)]);
            line(&[(7.0, 5.6), (6.7, 10.0), (4.4, 15.0)]);
            line(&[(9.0, 5.6), (9.3, 10.0), (11.6, 15.0)]);
            fill(&[(6.3, 5.4), (9.7, 5.4), (9.4, 10.5), (6.6, 10.5)], col);
        }
        "pick" => {
            line(&[(4.0, 1.5), (1.5, 1.5), (1.5, 14.5), (4.0, 14.5)]);
            line(&[(12.0, 14.5), (14.5, 14.5), (14.5, 11.0)]);
            p.line_segment([at(4.0, 3.0), at(12.0, 3.0)], Stroke::new(1.6, TEAL));
            fill(&[(5.0, 4.5), (13.0, 9.0), (5.5, 13.0)], col);
            line(&[(9.0, 9.0), (12.5, 14.0)]);
        }
        "joined" => {
            for (x, y) in [(5.5, 1.0), (1.0, 9.0), (10.0, 9.0)] {
                full(x, y, 5.0, 5.0, col);
            }
            line(&[(8.0, 6.0), (4.0, 9.0)]);
            line(&[(8.0, 6.0), (12.0, 9.0)]);
        }
        "lasso" => {
            p.add(Shape::ellipse_stroke(at(9.0, 6.5), vec2(5.8, 4.4) * k, s));
            line(&[(5.0, 9.8), (2.6, 11.0), (3.0, 13.5), (6.0, 14.0)]);
        }
        "center" => {
            ring(8.0, 8.0, 5.0);
            line(&[(0.5, 8.0), (15.5, 8.0)]);
            line(&[(8.0, 0.5), (8.0, 15.5)]);
        }
        "falloff" => {
            ring(8.0, 8.0, 6.8);
            ring(8.0, 8.0, 4.2);
            dot(8.0, 8.0, 2.2, col);
        }
        "constraint" => {
            dot(5.5, 10.5, 4.0, hex(0x2d6fa8));
            fill(&[(5.0, 1.5), (9.0, 1.0), (15.0, 13.0), (11.0, 14.5)], hex(0x9fd4ea));
            line(&[(7.0, 4.0), (10.6, 3.6)]);
            line(&[(9.0, 8.5), (13.0, 7.6)]);
        }
        "mirror" => {
            full(0.5, 3.5, 6.0, 9.0, RIM);
            full(9.5, 3.5, 6.0, 9.0, RIM);
            line(&[(8.0, 1.0), (8.0, 15.0)]);
        }
        "snap" => {
            dot(8.0, 8.0, 5.0, RIM);
            line(&[(0.5, 8.0), (15.5, 8.0)]);
            line(&[(8.0, 0.5), (8.0, 15.5)]);
        }
        "plane" => {
            full(1.5, 1.5, 13.0, 13.0, RIM);
            line(&[(8.0, 2.5), (8.0, 9.0), (14.0, 9.0)]);
        }
        "render" | "preview" => {
            let sky = if name == "render" { hex(0x9aa2aa) } else { hex(0x8fbce8) };
            full(0.5, 2.5, 15.0, 11.0, sky);
            if name == "preview" {
                full(0.5, 9.5, 15.0, 4.0, hex(0x6f8a5a));
            }
            dot(8.0, 8.0, 4.2, hex(0x1c2c50));
            dot(8.0, 8.0, 3.6, if name == "render" { hex(0x3a5fb0) } else { hex(0xb8c4e0) });
            dot(6.7, 6.5, 1.2, Color32::WHITE);
        }
        "wrench" => {
            boxed(1.5, 1.5, 11.0, 11.0);
            arc(6.6, 6.6, 2.4, -0.3, 4.6);
            p.line_segment([at(8.4, 8.4), at(14.5, 14.5)], Stroke::new(2.4 * k, col));
        }
        "gears" => {
            gear(5.5, 5.5, 4.8);
            gear(11.5, 11.5, 4.0);
        }
        "gear" => {
            for i in 0..8 {
                let (b, c) = ((i as f32 * 45.0).to_radians(), 0.24);
                let q = |a: f32, r: f32| (8.0 + r * a.cos(), 8.0 + r * a.sin());
                fill(&[q(b - c * 1.5, 4.5), q(b - c, 7.4), q(b + c, 7.4), q(b + c * 1.5, 4.5)], col);
            }
            p.circle_stroke(at(8.0, 8.0), 3.9 * k, Stroke::new(3.0 * k, col));
        }
        "gear0" => gear(8.0, 8.0, 6.6),
        "box" => {
            line(&[(8.0, 1.5), (14.0, 4.7), (14.0, 11.3), (8.0, 14.5), (2.0, 11.3), (2.0, 4.7), (8.0, 1.5)]);
            line(&[(2.0, 4.7), (8.0, 8.0), (14.0, 4.7)]);
            line(&[(8.0, 8.0), (8.0, 14.5)]);
        }
        "topo" => {
            for (x, y) in [(2.0, 2.0), (6.0, 2.0), (10.0, 2.0), (14.0, 2.0), (14.0, 6.0), (14.0, 10.0), (14.0, 14.0), (10.0, 14.0), (6.0, 14.0), (2.0, 14.0), (2.0, 10.0), (2.0, 6.0)] {
                full(x - 0.8, y - 0.8, 1.6, 1.6, col);
            }
            fill(&[(3.5, 4.0), (12.5, 12.5), (3.5, 12.5)], col);
        }
        "brush" => {
            arc(6.8, 9.0, 5.2, -0.2, 5.2);
            line(&[(14.5, 1.5), (8.0, 8.0)]);
            dot(6.8, 9.0, 1.8, col);
        }
        "joints" => {
            line(&[(11.0, 2.5), (4.0, 8.0), (11.0, 13.5)]);
            line(&[(11.0, 2.5), (8.5, 8.0), (11.0, 13.5)]);
            [(11.0, 2.5), (4.0, 8.0), (11.0, 13.5)].iter().for_each(|q| dot(q.0, q.1, 1.6, col));
        }
        "clock" => {
            ring(8.0, 8.0, 6.5);
            line(&[(4.5, 5.0), (8.0, 9.0), (11.5, 5.0)]);
        }
        "stamp" => {
            crate::kits::art(p, c, "stamp", k, false);
        }
        "camera" => {
            boxed(1.5, 5.0, 9.0, 7.0);
            fill(&[(10.5, 8.5), (14.8, 5.5), (14.8, 11.5)], col);
            ring(4.0, 3.0, 1.6);
            ring(8.0, 3.0, 1.6);
        }
        "cycle" => {
            for a in [0.35, 3.49] {
                let [q, e] = arc(8.0, 8.0, 5.8, a, a + 2.35);
                let d = vec2(e.0 - q.0, e.1 - q.1).normalized() * 4.0;
                let n = vec2(-d.y, d.x) * 0.7;
                fill(&[(e.0 + d.x, e.1 + d.y), (e.0 + n.x, e.1 + n.y), (e.0 - n.x, e.1 - n.y)], col);
            }
        }
        "pan" => {
            line(&[(8.0, 1.5), (8.0, 14.5)]);
            line(&[(1.5, 8.0), (14.5, 8.0)]);
            for (x, y) in [(0.0f32, -1.0f32), (0.0, 1.0), (1.0, 0.0), (-1.0, 0.0)] {
                let (a, b) = (8.0 + x * 7.5, 8.0 + y * 7.5);
                fill(&[(a, b), (a - x * 3.4 + y * 2.6, b - y * 3.4 + x * 2.6), (a - x * 3.4 - y * 2.6, b - y * 3.4 - x * 2.6)], col);
            }
        }
        "orbit" => {
            let [_, e] = arc(8.0, 8.5, 5.4, -1.0, 4.4);
            fill(&[(e.0 + 5.4, e.1 - 0.4), (e.0 + 0.2, e.1 - 3.4), (e.0 + 0.4, e.1 + 2.8)], col);
        }
        "zoom" => {
            ring(6.5, 6.5, 4.6);
            p.line_segment([at(10.0, 10.0), at(14.5, 14.5)], Stroke::new(2.2 * k, col));
        }
        "grow" => {
            line(&[(4.0, 12.0), (12.0, 4.0)]);
            fill(&[(14.5, 1.5), (14.5, 7.5), (8.5, 1.5)], col);
            fill(&[(1.5, 14.5), (7.5, 14.5), (1.5, 8.5)], col);
        }
        "next" => fill(&[(5.0, 2.5), (11.0, 8.0), (5.0, 13.5)], col),
        "back" => fill(&[(11.0, 2.5), (5.0, 8.0), (11.0, 13.5)], col),
        "down" => fill(&[(3.0, 5.5), (13.0, 5.5), (8.0, 11.0)], col),
        "checker" => {
            for i in 0..5 {
                for j in 0..5 {
                    if (i + j) % 2 == 0 {
                        full(1.75 + i as f32 * 2.5, 1.75 + j as f32 * 2.5, 2.5, 2.5, col);
                    }
                }
            }
        }
        "wires" => [(1.5, 0.0), (5.5, 0.0), (9.5, 0.0)].iter().for_each(|q| line(&[(q.0 + 3.0, 2.0), (q.0 + 1.0, 5.0), (q.0 + 3.0, 9.0), (q.0, 14.0)])),
        "helpers" => {
            full(3.0, 3.0, 10.0, 10.0, FAINT);
            line(&[(2.0, 2.0), (14.0, 14.0)]);
            line(&[(14.0, 2.0), (2.0, 14.0)]);
        }
        "dims" => {
            boxed(5.0, 2.0, 9.0, 8.0);
            line(&[(2.0, 5.0), (2.0, 14.0), (11.0, 14.0), (11.0, 11.5)]);
        }
        "axes" => {
            line(&[(8.0, 8.5), (8.0, 1.5)]);
            line(&[(8.0, 8.5), (2.0, 13.0)]);
            line(&[(8.0, 8.5), (14.0, 13.0)]);
        }
        "text" => {
            line(&[(3.0, 13.0), (5.0, 3.0), (11.0, 3.0), (13.0, 13.0), (3.0, 13.0)]);
            line(&[(5.5, 6.5), (10.5, 6.5)]);
            line(&[(5.0, 9.5), (11.0, 9.5)]);
        }
        "half" => {
            full(2.0, 2.0, 12.0, 12.0, col);
            p.line_segment([at(2.0, 2.0), at(14.0, 14.0)], Stroke::new(1.8, RIM));
        }
        "star" => {
            let l: Vec<(f32, f32)> = (0..10).map(|i| (i as f32 * std::f32::consts::PI / 5.0 - std::f32::consts::FRAC_PI_2, if i % 2 == 0 { 7.0 } else { 2.8 })).map(|(a, r)| (8.0 + r * a.cos(), 8.4 + r * a.sin())).collect();
            for i in 0..5 {
                fill(&[(8.0, 8.4), l[(i * 2 + 9) % 10], l[i * 2], l[i * 2 + 1]], col);
            }
        }
        "tick" => line(&[(3.0, 8.5), (6.5, 12.0), (13.0, 4.0)]),
        "lock" | "unlock" => {
            fill(&[(3.0, 7.5), (13.0, 7.5), (13.0, 14.5), (3.0, 14.5)], col);
            let x = if name == "lock" { 0.0 } else { 3.5 };
            line(&[(5.0 + x, 7.5), (5.0 + x, 4.0), (6.5 + x, 1.8), (9.5 + x, 1.8), (11.0 + x, 4.0), (11.0 + x, if name == "lock" { 7.5 } else { 5.0 })]);
        }
        "disk" => {
            fill(&[(2.0, 2.0), (12.0, 2.0), (14.0, 4.0), (14.0, 14.0), (2.0, 14.0)], col);
            full(4.5, 2.5, 6.0, 4.0, hex(0x4a4a4a));
            full(4.0, 8.5, 8.0, 5.5, hex(0x4a4a4a));
        }
        "trash" => {
            full(2.5, 3.0, 11.0, 1.8, col);
            full(6.0, 1.2, 4.0, 1.8, col);
            fill(&[(3.5, 6.0), (12.5, 6.0), (11.6, 14.8), (4.4, 14.8)], col);
            for x in [6.3, 8.0, 9.7] {
                p.line_segment([at(x, 7.5), at(x, 13.4)], Stroke::new(0.9 * k, hex(0x4a4a4a)));
            }
        }
        "plus" => {
            p.line_segment([at(8.0, 2.0), at(8.0, 14.0)], Stroke::new(2.0 * k, col));
            p.line_segment([at(2.0, 8.0), at(14.0, 8.0)], Stroke::new(2.0 * k, col));
        }
        "folds" => {
            fill(&[(8.0, 1.5), (13.0, 7.0), (3.0, 7.0)], col);
            fill(&[(8.0, 7.5), (13.0, 13.0), (3.0, 13.0)], col);
        }
        "funnel" => {
            fill(&[(1.5, 2.5), (14.5, 2.5), (9.5, 8.5), (6.5, 8.5)], col);
            full(6.5, 8.0, 3.0, 6.0, col);
        }
        "branch" => {
            line(&[(3.0, 3.0), (3.0, 12.5), (6.0, 12.5)]);
            line(&[(3.0, 7.0), (6.0, 7.0)]);
            full(7.0, 5.5, 7.0, 3.0, col);
            full(7.0, 11.0, 7.0, 3.0, col);
            full(1.5, 1.0, 7.0, 3.0, col);
        }
        "rows" => [3.5, 6.5, 9.5, 12.5].iter().for_each(|y| line(&[(3.0, *y), (13.0, *y)])),
        "scene" => {
            full(1.5, 6.5, 13.0, 8.0, col);
            for i in 0..4 {
                fill(&[(1.5 + i as f32 * 3.4, 5.5), (3.4 + i as f32 * 3.4, 1.8), (5.2 + i as f32 * 3.4, 1.8), (3.3 + i as f32 * 3.4, 5.5)], if i % 2 == 0 { col } else { Color32::WHITE });
            }
        }
        "eye" => {
            p.add(Shape::ellipse_filled(at(8.0, 8.0), vec2(6.6, 4.2) * k, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 60)));
            arc(8.0, 13.0, 8.0, 3.9, 5.5);
            arc(8.0, 3.2, 8.0, 0.8, 2.35);
            dot(8.0, 8.0, 3.0, col);
            dot(7.0, 7.0, 1.0, FIELD);
        }
        _ => {}
    }
}
/// A small lit cube; the orange parts tell what kind of thing is worked on.
fn cube(p: &Painter, c: Pos2, r: f32, tone: [u32; 3], mark: u8) {
    let q = |x: f32, y: f32| c + vec2(x, y) * r;
    let (t, l, m, rr, b, bl, br) = (q(0.0, -1.0), q(-0.92, -0.55), q(0.0, -0.12), q(0.92, -0.55), q(0.0, 1.0), q(-0.8, 0.5), q(0.8, 0.5));
    let edge = Stroke::new(0.8, hex(0x34506c));
    for (f, k) in [(vec![t, rr, m, l], 0), (vec![l, m, b, bl], 1), (vec![m, rr, br, b], 2)] {
        p.add(Shape::convex_polygon(f, hex(tone[k]), edge));
    }
    let o = Stroke::new(1.5, hex(0xf7a440));
    match mark {
        1 => [t, l, m, rr, b, bl, br].iter().for_each(|v| {
            p.circle_filled(*v, 1.7, hex(0xffb860));
        }),
        2 => [[t, l], [t, rr], [l, m], [rr, m], [m, b], [l, bl], [rr, br], [bl, b], [br, b]].iter().for_each(|e| {
            p.line_segment(*e, o);
        }),
        3 => {
            p.add(Shape::convex_polygon(vec![m, rr, br, b], hex(0xf7b469), o));
        }
        4 => {
            p.add(Shape::closed_line(vec![t, rr, br, b, bl, l], o));
        }
        5 => {
            for (e, col) in [(q(0.0, -0.95), 0x8fe060), (q(-0.8, 0.62), 0x9aa8ff), (q(0.8, 0.62), 0xf06060)] {
                p.line_segment([m, e], Stroke::new(1.8, hex(col)));
            }
            p.circle_filled(m, 2.0, Color32::WHITE);
        }
        _ => {}
    }
}
const SKY: [u32; 3] = [0xc4def6, 0x82b0dc, 0x5c8cc0];
const DULL: [u32; 3] = [0xb8b8b8, 0x9a9a9a, 0x848484];
const VIOLET: [u32; 3] = [0xc8ccf4, 0x9aa0e0, 0x7880c8];

pub fn bold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("bold".into()))
}
pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}
/// The light line along the top and left of a part of the window.
pub fn rim(ui: &Ui, r: Rect) {
    let p = ui.ctx().layer_painter(ui.layer_id());
    p.hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0, LIGHT));
    p.vline(r.left() + 0.5, r.y_range(), Stroke::new(1.0, LIGHT));
}

// ---------------------------------------------------------------- joined buttons with their natural width

#[derive(Clone, Copy)]
pub enum Art {
    Line(&'static str, Color32),
    Cube([u32; 3], u8),
    No,
}
pub struct Cell {
    pub id: String,
    pub art: Art,
    pub text: String,
    /// Fainter text at the end, a shortcut.
    pub key: &'static str,
    pub on: bool,
    /// A triangle that opens a list.
    pub drop: bool,
    pub corner: bool,
    pub w: f32,
}
pub fn cell(id: &str, art: Art, text: &str) -> Cell {
    Cell { id: id.into(), art, text: text.into(), key: "", on: false, drop: false, corner: false, w: 0.0 }
}
impl Cell {
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    fn width(&self, ui: &Ui) -> f32 {
        if self.w > 0.0 {
            return self.w;
        }
        let len = |t: &str| if t.is_empty() { 0.0 } else { ui.painter().layout_no_wrap(t.into(), font(11.5), TEXT).size().x + 6.0 };
        let icon = if matches!(self.art, Art::No) { 6.0 } else { 23.0 };
        icon + len(&self.text) + len(self.key) + if self.text.is_empty() { 0.0 } else { 6.0 } + if self.drop && !matches!(self.art, Art::No) { 14.0 } else { 0.0 }
    }
}
fn paint_art(p: &Painter, c: Pos2, art: Art, on: bool, k: f32) {
    match art {
        Art::Line(n, col) => glyph(p, c, n, if on && col == TEXT { Color32::WHITE } else { col }, k),
        Art::Cube(t, m) => cube(p, c, 8.2 * k, t, m),
        Art::No => {}
    }
}
pub fn group(ui: &mut Ui, h: f32, l: &[Cell]) -> Vec<Response> {
    let w: Vec<f32> = l.iter().map(|c| c.width(ui)).collect();
    let (all, _) = ui.allocate_exact_size(vec2(w.iter().sum(), h), Sense::hover());
    let id = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    let p = ui.painter().clone();
    p.rect_filled(all, 5.0, BUTTON);
    let mut x = all.left();
    let mut out = vec![];
    for (i, c) in l.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(x, all.top()), vec2(w[i], h));
        x += w[i];
        let resp = ui.interact(r, id.with((i, &c.id)), Sense::click());
        let (a, b) = (if i == 0 { 5 } else { 0 }, if i + 1 == l.len() { 5 } else { 0 });
        let round = CornerRadius { nw: a, sw: a, ne: b, se: b };
        let lit = c.on || resp.is_pointer_button_down_on();
        if lit || resp.hovered() {
            p.rect_filled(r, round, if lit { PRESS } else { HOVER });
        }
        if i > 0 {
            p.vline(r.left(), r.y_range().shrink(1.0), Stroke::new(1.0, LINE));
        }
        let col = if lit { Color32::BLACK } else if resp.hovered() { Color32::WHITE } else { TEXT };
        let mid = r.center().y;
        let mut at = r.left() + 6.0;
        if !matches!(c.art, Art::No) {
            let cx = if c.text.is_empty() && !c.drop { r.center().x } else { r.left() + 11.5 };
            paint_art(&p, Pos2::new(cx, mid), c.art, lit, 1.05);
            at = cx + 12.0;
        }
        if !c.text.is_empty() {
            let g = p.layout_no_wrap(c.text.clone(), font(11.5), col);
            let from = if matches!(c.art, Art::No) { r.center().x - g.size().x * 0.5 - if c.drop { 6.0 } else { 0.0 } } else { at };
            let next = from + g.size().x + 6.0;
            p.galley(Pos2::new(from, mid - g.size().y * 0.5), g, col);
            if !c.key.is_empty() {
                p.text(Pos2::new(next, mid), Align2::LEFT_CENTER, c.key, font(11.5), if lit { col } else { FAINT });
            }
        }
        if c.drop {
            glyph(&p, Pos2::new(r.right() - 10.0, mid), "down", col, 0.75);
        }
        if c.corner {
            corner(&p, r);
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &c.id));
        out.push(resp);
    }
    p.rect_stroke(all, 5.0, Stroke::new(1.0, RIM), StrokeKind::Inside);
    out
}
/// The little triangle of buttons that hold more than one thing.
pub fn corner(p: &Painter, r: Rect) {
    let c = r.right_bottom() - vec2(3.0, 3.0);
    p.add(Shape::convex_polygon(vec![c, c - vec2(6.0, 0.0), c - vec2(0.0, 6.0)], RIM, Stroke::NONE));
}

/// Tabs on a dark band. Gives back the pressed one, the button that makes the part larger, and the one with the options.
pub fn tabs(ui: &mut Ui, l: &[(&str, bool)], big: bool) -> (Option<usize>, bool, Response) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, DARK);
    p.circle_filled(Pos2::new(r.left() + 8.0, r.top() + 12.0), 3.0, hex(0x101010));
    p.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, LIGHT));
    let mut x = r.left() + 17.0;
    let mut hit = None;
    for (i, (n, on)) in l.iter().enumerate() {
        let g = p.layout_no_wrap(n.to_string(), font(11.5), if *on { hex(0xf8a030) } else { FAINT });
        let w = g.size().x + 23.0;
        let b = Rect::from_min_max(Pos2::new(x, r.top() + 3.0), Pos2::new(x + w, r.bottom() + if *on { 1.0 } else { -2.0 }));
        let resp = ui.interact(b, ui.scope_id().with(("tab", i, *n)), Sense::click());
        let round = CornerRadius { nw: 7, ne: 7, sw: 0, se: 0 };
        if *on {
            p.rect(b, round, WINDOW, Stroke::new(1.0, hex(0x6f6f6f)), StrokeKind::Inside);
            p.rect_filled(Rect::from_min_max(Pos2::new(b.left() + 1.0, r.bottom() - 3.0), Pos2::new(b.right() - 1.0, r.bottom())), 0.0, WINDOW);
        } else {
            p.rect_filled(b, round, if resp.hovered() { hex(0x444444) } else { hex(0x383838) });
        }
        p.galley(Pos2::new(b.center().x - g.size().x * 0.5, r.top() + 13.0 - g.size().y * 0.5), g, TEXT);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, *n));
        if resp.clicked() {
            hit = Some(i);
        }
        x += w + 5.0;
    }
    let b = Rect::from_center_size(Pos2::new(x + 6.0, r.top() + 13.0), vec2(16.0, 16.0));
    if b.right() < r.right() - 42.0 {
        let resp = ui.interact(b, ui.scope_id().with(("more tabs", l[0].0)), Sense::click());
        glyph(&p, b.center(), "plus", if resp.hovered() { Color32::WHITE } else { FAINT }, 0.55);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("More Lists ({})", l[0].0)));
        Popup::menu(&resp).show(|ui| {
            for (k, n) in crate::deck::PALETTES.into_iter().enumerate() {
                if ui.button(n).clicked() {
                    ui.data_mut(|d| d.insert_temp(egui::Id::unique("new palette"), k));
                    ui.close();
                }
            }
        });
        resp.on_hover_text("Open a list in a window of its own");
    }
    let mark = |ui: &mut Ui, x: f32, name: &'static str, tip: &str, on: bool| {
        let b = Rect::from_center_size(Pos2::new(x, r.top() + 12.0), vec2(16.0, 18.0));
        let resp = ui.interact(b, ui.scope_id().with(("mark", name, l[0].0)), Sense::click());
        glyph(&p, b.center(), name, if on { LIT } else if resp.hovered() { Color32::WHITE } else { FAINT }, 0.72);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{tip} ({})", l[0].0)));
        resp.on_hover_text(tip)
    };
    let grow = mark(ui, r.right() - 30.0, "grow", "Use the whole height", big).clicked();
    let more = mark(ui, r.right() - 12.0, "gear", "Options", false);
    (hit, grow, more)
}

/// What kind of item it is, as a small picture.
fn item_mark(p: &Painter, c: Pos2, i: &Item, main: bool) -> f32 {
    match &i.what {
        What::Mesh(_) => cube(p, c, 6.6, [0xa4c4e2, 0x7aa0c6, 0x5a80a8], 0),
        What::Replica(..) => {
            cube(p, c + vec2(-3.0, 1.6), 4.2, [0xd4e4f0, 0xb4c8da, 0x9cb0c4], 0);
            cube(p, c + vec2(3.4, 1.6), 4.2, [0xd4e4f0, 0xb4c8da, 0x9cb0c4], 0);
            cube(p, c + vec2(0.2, -2.6), 4.2, [0xd4e4f0, 0xb4c8da, 0x9cb0c4], 0)
        }
        What::Instance(_) => cube(p, c, 6.6, [0xd4e4f0, 0xb4c8da, 0x9cb0c4], 0),
        What::Camera(_) => {
            p.circle_filled(c + vec2(-3.4, -0.6), 3.0, hex(0x303438));
            p.circle_filled(c + vec2(2.0, 0.8), 4.4, hex(0x303438));
            p.circle_filled(c + vec2(2.4, 1.0), 2.6, hex(0xe8ecf0));
            if main {
                p.circle_filled(c + vec2(15.0, 0.0), 6.2, hex(0x34347c));
                p.circle_filled(c + vec2(14.4, -0.8), 4.6, hex(0x6c6cc4));
                p.circle_filled(c + vec2(13.0, -2.4), 1.6, hex(0xd8d8f8));
                return 27.0;
            }
        }
        What::Light(_) => {
            p.add(Shape::convex_polygon(vec![c + vec2(-5.0, -3.0), c + vec2(-2.0, -5.5), c + vec2(3.6, 0.0), c + vec2(0.0, 3.4)], hex(0x383c40), Stroke::NONE));
            p.circle_filled(c + vec2(2.6, 2.4), 3.6, hex(0xf6efa0));
        }
        What::Group => {
            p.rect_filled(Rect::from_min_max(c + vec2(-6.0, -4.0), c + vec2(6.0, 5.0)), 1.5, hex(0x5a646e));
            p.rect_filled(Rect::from_min_max(c + vec2(-6.0, -5.5), c + vec2(-0.5, -3.0)), 1.0, hex(0x5a646e));
        }
        What::Grains(g) => crate::sand::mark(p, c, g.sort),
        What::Joint => {
            p.add(Shape::convex_polygon(vec![c + vec2(0.0, -6.0), c + vec2(3.4, -2.0), c + vec2(0.0, 6.0), c + vec2(-3.4, -2.0)], hex(0xe8dfa0), Stroke::new(0.8, hex(0x404040))));
        }
    }
    10.0
}

impl App {
    // ------------------------------------------------------------ shelves
    fn own_now(&self) -> Own {
        Own { shelf: self.shelf, kit: self.kit, left: self.left, show: [self.show_uv, self.show_time, self.preview, self.quad, self.desk.wide] }
    }
    fn go_own(&mut self, o: &Own) {
        self.go_shelf(o.shelf);
        (self.kit, self.left) = (o.kit, o.left);
        [self.show_uv, self.show_time, self.preview, self.quad, self.desk.wide] = o.show;
    }
    pub fn shelf_bar(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let p = ui.painter().clone();
        let mid = r.center().y;
        let word = |ui: &mut Ui, x: f32, name: &str, col: Color32| {
            let g = p.layout_no_wrap(name.into(), font(11.5), col);
            let b = Rect::from_min_size(Pos2::new(x, r.top()), vec2(g.size().x + 12.0, r.height()));
            p.galley(Pos2::new(x + 6.0, mid - g.size().y * 0.5), g, col);
            let resp = ui.interact(b, ui.scope_id().with(name), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            resp
        };
        let spot = |ui: &mut Ui, x: f32, name: &str, tip: &str, col: Color32| {
            let b = Rect::from_center_size(Pos2::new(x, mid), vec2(18.0, r.height()));
            let resp = ui.interact(b, ui.scope_id().with(name), Sense::click());
            glyph(&p, b.center(), name, if resp.hovered() { Color32::WHITE } else { col }, 0.8);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
            resp.on_hover_text(tip)
        };
        if spot(ui, r.left() + 14.0, "folds", "Show or hide the tool bar", TEXT).clicked() {
            self.desk.bare = !self.desk.bare;
        }
        let layouts = word(ui, r.left() + 33.0, "Default Layouts", TEXT);
        Popup::menu(&layouts).show(|ui| self.layout_menu(ui));

        // The tabs stand in the middle; with little room their stars go first.
        let list: Vec<Shelf> = Shelf::ALL.iter().enumerate().filter(|(i, s)| !self.desk.only || self.desk.fav[*i] || self.shelf == **s).map(|k| *k.1).collect();
        let own = self.desk.own.clone();
        let names: Vec<String> = list.iter().map(|s| s.label().to_string()).chain((1..=own.len()).map(|i| format!("Own {i}"))).collect();
        let len: Vec<f32> = names.iter().map(|n| p.layout_no_wrap(n.clone(), font(11.5), TEXT).size().x).collect();
        let room = r.width() - 280.0;
        let sum: f32 = len.iter().sum();
        let pad = ((room - 30.0 - sum) / len.len() as f32 - 2.0).clamp(6.0, 45.0);
        let stars = pad > 30.0;
        let total = sum + (pad + 2.0) * len.len() as f32;
        let mut x = (r.center().x - total * 0.5).max(r.left() + 140.0).min((r.right() - 130.0 - total).max(r.left() + 140.0));
        for (k, n) in names.iter().enumerate() {
            let b = Rect::from_min_size(Pos2::new(x, r.top() + 1.0), vec2(len[k] + pad, r.height() - 1.0));
            x += len[k] + pad + 2.0;
            let resp = ui.interact(b, ui.scope_id().with(("shelf", n)), Sense::click());
            let on = list.get(k).is_some_and(|s| *s == self.shelf);
            p.rect_filled(b, 0.0, if resp.hovered() { hex(0x505050) } else { hex(0x414141) });
            if on {
                p.rect_filled(Rect::from_min_max(Pos2::new(b.left(), b.bottom() - 2.0), b.max), 0.0, LIT);
            }
            let left = if stars { b.left() + 28.0 } else { b.center().x - len[k] * 0.5 };
            p.text(Pos2::new(left, b.center().y - 0.5), Align2::LEFT_CENTER, n, font(11.5), if on { Color32::WHITE } else { TEXT });
            let star = Rect::from_center_size(Pos2::new(b.left() + 14.0, b.center().y), vec2(16.0, 16.0));
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, n));
            let press = resp.interact_pointer_pos();
            if let Some(s) = list.get(k).copied() {
                let f = Shelf::ALL.iter().position(|t| *t == s).unwrap();
                if stars {
                    glyph(&p, star.center(), "star", if self.desk.fav[f] { STAR } else { hex(0x5c5c5c) }, 0.72);
                }
                if resp.clicked() {
                    if stars && press.is_some_and(|q| star.contains(q)) {
                        self.desk.fav[f] = !self.desk.fav[f];
                    } else {
                        self.go_shelf(s);
                    }
                }
                resp.on_hover_text(if stars { "The star keeps a tab when \"Only\" is on" } else { s.label() });
            } else {
                let i = k - list.len();
                if resp.clicked() {
                    self.go_own(&own[i]);
                } else if resp.secondary_clicked() {
                    self.desk.own.remove(i);
                }
                resp.on_hover_text("Your own arrangement; right-click removes it");
            }
        }
        if spot(ui, x + 12.0, "plus", "Keep this arrangement of the window as a tab of its own, until the program closes", TEXT).clicked() && self.desk.own.len() < 4 {
            let o = self.own_now();
            self.desk.own.push(o);
        }
        let b = Rect::from_min_max(Pos2::new(r.right() - 94.0, r.top() + 1.0), Pos2::new(r.right() - 26.0, r.bottom()));
        p.rect_filled(b, 0.0, hex(0x414141));
        if self.desk.only {
            p.rect_filled(Rect::from_min_max(Pos2::new(b.left(), b.bottom() - 2.0), b.max), 0.0, LIT);
        }
        glyph(&p, Pos2::new(b.left() + 20.0, b.center().y), "star", STAR, 0.72);
        p.text(Pos2::new(b.left() + 34.0, b.center().y - 0.5), Align2::LEFT_CENTER, "Only", font(11.5), TEXT);
        let resp = ui.interact(b, ui.scope_id().with("only"), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Only"));
        if resp.on_hover_text("Show only the tabs with a star").clicked() {
            self.desk.only = !self.desk.only;
        }
        let opt = spot(ui, r.right() - 11.0, "gear", "Window options", TEXT);
        Popup::menu(&opt).show(|ui| self.window_menu(ui));
        ui.allocate_rect(r, Sense::hover());
    }
    pub fn layout_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(170.0);
        for s in Shelf::ALL {
            if ui.selectable_label(self.shelf == s, s.label()).clicked() {
                self.go_shelf(s);
                ui.close();
            }
        }
        ui.separator();
        self.window_menu(ui);
    }
    pub fn window_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(170.0);
        crate::props::tickbox(ui, &mut self.names, "Names on Tool Buttons");
        let mut bar = !self.desk.bare;
        if crate::props::tickbox(ui, &mut bar, "Tool Bar").changed() {
            self.desk.bare = !bar;
        }
        crate::props::tickbox(ui, &mut self.desk.wide, "Only the View");
        crate::props::tickbox(ui, &mut self.quad, "Four Views at Once");
        crate::props::tickbox(ui, &mut self.show_uv, "Texture Map View");
        crate::props::tickbox(ui, &mut self.preview, "Preview");
        crate::props::tickbox(ui, &mut self.show_time, "Timeline");
    }

    // ------------------------------------------------------------ the tool bar
    pub fn bare(&self) -> bool {
        self.desk.bare
    }
    pub fn flip_bar(&mut self) {
        self.desk.bare = !self.desk.bare;
    }
    pub fn tool_bar(&mut self, ui: &mut Ui) {
        const H: f32 = 25.0;
        let short = |f: Fall| f.label().to_string();
        let build = |app: &App, full: bool| -> Vec<Vec<Cell>> {
            let t = |s: &str| if full { s.to_string() } else { String::new() };
            let line = |n, c| Art::Line(n, c);
            let named = |id: &str, art, text: String, on| Cell { text, ..cell(id, art, "").on(on) };
            let mode = |m: Mode, k: u8| named(&Cmd::Mode(m).label(), Art::Cube(SKY, k), t(&Cmd::Mode(m).label()), app.mode == m);
            let picking = app.sess.is_none() && !app.painting() && !app.lasso;
            let act = if app.act == Act::Auto { "Action Center".into() } else { app.act.label().to_string() };
            let fall = if app.falloff.kind == Fall::None { "Falloff".into() } else { short(app.falloff.kind) };
            let sym = app.sym.map(|a| format!("Symmetry {}", ["X", "Y", "Z"][a])).unwrap_or("Symmetry".into());
            let plane = app.views[1].plane.map(|a| format!("Plane {}", ["X", "Y", "Z"][a])).unwrap_or("Work Plane".into());
            vec![
                vec![cell("Deformers", line("man", hex(0x9cc4f0)), "").on(!app.deform)],
                vec![
                    cell("Pick", line("pick", TEXT), "").on(picking),
                    cell("Pick Connected", line("joined", hex(0xa8a8a8)), ""),
                    cell("Lasso", line("lasso", hex(0xb8b8b8)), "").on(app.lasso),
                    cell("Pick All", Art::Cube(VIOLET, 4), ""),
                    cell("Pick Nothing", Art::Cube(DULL, 0), ""),
                ],
                vec![mode(Mode::Vert, 1), mode(Mode::Edge, 2), mode(Mode::Poly, 3)],
                vec![cell("Item Mode", Art::Cube(SKY, 4), "").on(app.item_mode()), Cell { drop: true, w: 22.0, ..cell("More Modes", Art::No, "").on(app.mode == Mode::Mat) }],
                vec![Cell { corner: true, ..cell("Centers", Art::Cube(SKY, 5), "") }],
                vec![
                    named("Action Center", line("center", TEAL), t(&act), app.act != Act::Auto),
                    named("Falloff", line("falloff", TEAL), t(&fall), app.falloff.kind != Fall::None),
                    named("Mesh Constraint", line("constraint", hex(0x305878)), t("Mesh Constraint"), app.constrain),
                ],
                vec![
                    named("Symmetry", line("mirror", TEAL), t(&sym), app.sym.is_some()),
                    named("Snapping", line("snap", TEAL), t("Snapping"), app.snap),
                    named("Work Plane", line("plane", TEAL), t(&plane), app.views[1].plane.is_some()),
                ],
                vec![Cell { drop: true, w: if full { 164.0 } else { 130.0 }, ..cell("Drop Action", Art::No, &format!("Drop Action: {}", ["(none)", "Open", "Add"][app.desk.on_drop.min(2) as usize])) }],
                vec![Cell { key: if full { "F9" } else { "" }, ..named("Render", line("render", TEXT), t("Render"), app.show_render) }, named("Preview", line("preview", TEXT), t("Preview"), app.preview)],
            ]
        };
        let room = ui.available_width();
        let gap = 4.0;
        let measure = |ui: &Ui, l: &Vec<Vec<Cell>>| l.iter().flatten().map(|c| c.width(ui)).sum::<f32>() + gap * (l.len() - 1) as f32;
        let mut l = build(self, true);
        let (left, right) = (if self.shelf == Shelf::Render { 176.0 } else { 106.0 }, 104.0);
        if measure(ui, &l) > room - left - right {
            l = build(self, false);
        }
        let wide = measure(ui, &l);
        let base = ui.max_rect().left();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            if self.shelf == Shelf::Render {
                // No toolbox stands beside this view, so its kinds are up here and open a window.
                const L: [(Shelf, &str); 7] = [(Shelf::Model, "box"), (Shelf::Uv, "uv"), (Shelf::Topology, "topo"), (Shelf::Paint, "brush"), (Shelf::Setup, "joints"), (Shelf::Game, "stamp"), (Shelf::Workbench, "wrench")];
                let open = self.desk.deck.open[5];
                let cells: Vec<Cell> = L.iter().map(|(s, n)| cell(&format!("{} Tools", s.label()), Art::Line(n, TEXT), "").on(open && self.kit == *s)).collect();
                for (r, (s, _)) in group(ui, H, &cells).into_iter().zip(L) {
                    if r.on_hover_text(format!("{} tools in a window of their own", s.label())).clicked() {
                        self.open_kit(s);
                    }
                }
            } else {
            let r = group(ui, H, &[
                cell("Timeline", Art::Line("flow", TEXT), "").on(self.show_time),
                cell("Texture Map View", Art::Line("uv", TEXT), "").on(self.show_uv),
                cell("Preview Panel", Art::Line("frame", TEXT), "").on(self.preview),
                cell("Four Views", Art::Line("four", TEXT), "").on(self.quad),
            ]);
            for (i, tip) in ["Show the timeline", "Show the texture map beside the model", "Show a finished picture that follows every change", "One or four views (Num 0)"].iter().enumerate() {
                if r[i].clone().on_hover_text(*tip).clicked() {
                    match i {
                        0 => self.show_time = !self.show_time,
                        1 => self.show_uv = !self.show_uv,
                        2 => self.preview = !self.preview,
                        _ => self.quad = !self.quad,
                    }
                }
            }
            }
            let x = (base + (room - wide) * 0.5).min(base + room - right - wide).max(base + left);
            ui.add_space((x - ui.cursor().left()).max(0.0));
            let r: Vec<Vec<Response>> = l.iter().map(|g| group(ui, H, g)).collect();
            self.bar_presses(ui, &r);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let kits = group(ui, H, &[Cell { corner: true, ..cell("Kits", Art::Line("gears", TEXT), "Kits") }]).remove(0);
                Popup::menu(&kits.on_hover_text("Ready-made scripts")).show(|ui| {
                    ui.set_min_width(170.0);
                    for (n, t) in crate::script::SAMPLES {
                        if ui.button(n).clicked() {
                            self.play_script(t);
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("Write Your Own...").clicked() {
                        self.go_shelf(Shelf::Scripting);
                        ui.close();
                    }
                });
                let opt = group(ui, H, &[cell("Window Setup", Art::Line("wrench", TEXT), "")]).remove(0);
                Popup::menu(&opt.on_hover_text("What the window shows")).show(|ui| self.window_menu(ui));
            });
        });
    }
    fn bar_presses(&mut self, ui: &mut Ui, r: &[Vec<Response>]) {
        let hit = |r: &Response, tip: &str| r.clone().on_hover_text(tip).clicked();
        if hit(&r[0][0], "Deformers: joints bend their meshes, or everything shows its rest shape") {
            self.deform = !self.deform;
        }
        if hit(&r[1][0], "Put the tool away and pick by clicking (Q)") {
            self.lasso = false;
            self.paint.brush = None;
            self.run(Cmd::Drop);
        }
        if hit(&r[1][1], "Everything that hangs together with the picked parts (])") {
            self.run(Cmd::Connected);
        }
        if hit(&r[1][2], "The left button draws a lasso") {
            self.lasso = !self.lasso;
            if self.lasso {
                self.run(Cmd::Drop);
            }
        }
        if hit(&r[1][3], "Pick everything") {
            self.run(Cmd::SelAll);
        }
        if hit(&r[1][4], "Pick nothing (Esc)") {
            self.run(Cmd::SelNone);
        }
        for (k, m) in [Mode::Vert, Mode::Edge, Mode::Poly].into_iter().enumerate() {
            if hit(&r[2][k], &format!("Work with {} ({})", Cmd::Mode(m).label().to_lowercase(), Cmd::Mode(m).key())) {
                self.run(Cmd::Mode(m));
            }
        }
        if hit(&r[3][0], "Work with whole items (5)") {
            self.run(Cmd::Mode(Mode::Item));
        }
        Popup::menu(&r[3][1]).show(|ui| {
            ui.set_min_width(120.0);
            for m in [Mode::Item, Mode::Mat] {
                if ui.selectable_label(self.mode == m, Cmd::Mode(m).label()).clicked() {
                    self.run(Cmd::Mode(m));
                    ui.close();
                }
            }
        });
        Popup::menu(&r[4][0].clone().on_hover_text("Centers of meshes and items")).show(|ui| {
            for c in [Cmd::X(Ext::PivotCenter), Cmd::X(Ext::CenterItem), Cmd::X(Ext::FreezeXform), Cmd::CenterAll, Cmd::Drop0] {
                if ui.button(c.label()).clicked() {
                    self.run(c);
                    ui.close();
                }
            }
        });
        let old = (self.act, self.falloff.kind);
        Popup::menu(&r[5][0].clone().on_hover_text(format!("The point tools work around: {}", self.act.label()))).show(|ui| {
            ui.set_min_width(170.0);
            for (a, n) in Act::ALL {
                if ui.selectable_label(self.act == a, n).clicked() {
                    self.act = a;
                    ui.close();
                }
            }
        });
        Popup::menu(&r[5][1].clone().on_hover_text("Where a tool works at full strength and where it fades")).show(|ui| {
            ui.set_min_width(130.0);
            for (a, n) in Fall::ALL {
                if ui.selectable_label(self.falloff.kind == a, n).clicked() {
                    self.falloff.kind = a;
                    ui.close();
                }
            }
        });
        if self.act != old.0 && self.sess.as_ref().is_some_and(|s| s.kind.is_deform()) {
            self.rebase();
        }
        if self.falloff.kind != old.1 && self.falloff.kind != Fall::None {
            self.fall_fit(self.falloff.axis);
        }
        if hit(&r[5][2], "Moved points stay on the surface of the other meshes") {
            self.run(Cmd::X(Ext::Constrain));
        }
        Popup::menu(&r[6][0].clone().on_hover_text("Work on both sides at once")).show(|ui| {
            for (v, n) in [(None, "Off"), (Some(0), "X"), (Some(1), "Y"), (Some(2), "Z")] {
                if ui.selectable_label(self.sym == v, n).clicked() {
                    self.sym = v;
                    ui.close();
                }
            }
        });
        if hit(&r[6][1], "Snap to the grid (X)") {
            self.snap = !self.snap;
        }
        Popup::menu(&r[6][2].clone().on_hover_text("The plane new shapes stand on")).show(|ui| {
            for (v, n) in [(None, "Automatic"), (Some(1), "Ground (Y)"), (Some(2), "Front (Z)"), (Some(0), "Side (X)")] {
                if ui.selectable_label(self.views[1].plane == v, n).clicked() {
                    self.views.iter_mut().for_each(|w| w.plane = v);
                    ui.close();
                }
            }
        });
        Popup::menu(&r[7][0].clone().on_hover_text("What happens to a file dropped on the window")).show(|ui| {
            for (v, n) in [(0, "(none): add models, open scenes"), (1, "Open"), (2, "Add to the scene")] {
                if ui.selectable_label(self.desk.on_drop == v, n).clicked() {
                    self.desk.on_drop = v;
                    ui.close();
                }
            }
        });
        if hit(&r[8][0], "Make a finished picture (F9)") {
            self.run(Cmd::Render);
        }
        if hit(&r[8][1], "A finished picture beside the view that follows every change") {
            self.preview = !self.preview;
        }
        let _ = ui;
    }

    // ------------------------------------------------------------ the row above the toolbox
    pub fn kits(&mut self, ui: &mut Ui) {
        const L: [(Shelf, &str); 8] = [
            (Shelf::Model, "box"), (Shelf::Uv, "uv"), (Shelf::Topology, "topo"), (Shelf::Paint, "brush"), (Shelf::Setup, "joints"), (Shelf::Animate, "clock"), (Shelf::Game, "stamp"), (Shelf::Workbench, "wrench"),
        ];
        let w = ((ui.available_width() - 27.0) / 8.0).min(30.0);
        let now = if self.kit.tabs() == Shelf::Model.tabs() { Shelf::Model } else { self.kit };
        let cells: Vec<Cell> = L.iter().map(|(s, n)| Cell { w, ..cell(&format!("{} Tools", s.label()), Art::Line(n, TEXT), "").on(now == *s) }).collect();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (r, (s, _)) in group(ui, 25.0, &cells).into_iter().zip(L) {
                if r.on_hover_text(format!("{} tools", s.label())).clicked() {
                    self.open_kit(s);
                }
            }
            if group(ui, 25.0, &[Cell { w: 24.0, ..cell("Previous Tools", Art::Line("cycle", TEXT), "") }]).remove(0).on_hover_text("Back to the tools shown before").clicked() {
                self.open_kit(self.old_kit);
            }
        });
    }
    // ------------------------------------------------------------ the buttons above a view
    pub fn view_bar(&mut self, ui: &mut Ui, rect: Rect, vi: usize, s: &Snap) {
        const PILL: Color32 = hex(0x515151);
        let p = ui.painter_at(rect);
        let mid = rect.top() + 13.0;
        let end = rect.right() - 128.0;
        let id = ui.scope_id().with(("bar", vi));
        let pill = |ui: &mut Ui, x: f32, w: f32, name: &str, on: bool| {
            let r = Rect::from_min_max(Pos2::new(x, mid - 7.5), Pos2::new(x + w, mid + 7.5));
            let resp = ui.interact(r, id.with(name), Sense::click());
            let fill = if on { hex(0xf89a2b) } else if resp.hovered() { hex(0x646464) } else { PILL };
            p.rect(r, 6.0, fill, Stroke::new(1.0, hex(0x343434)), StrokeKind::Inside);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            (resp, r.center())
        };
        p.circle_filled(Pos2::new(rect.left() + 10.0, mid), 2.6, if self.focus_view == vi { hex(0xb07830) } else { hex(0x303030) });
        let mut x = rect.left() + 18.0;
        let label = self.views[vi].look.label();
        let (r, c) = pill(ui, x, 78.0, &format!("{label} View"), false);
        p.text(c, Align2::CENTER_CENTER, label, font(11.0), hex(0xc8c8c8));
        Popup::menu(&r.on_hover_text("Where to look from")).show(|ui| {
            ui.set_min_width(120.0);
            for (l, n) in Look::ALL {
                if ui.selectable_label(self.views[vi].look == l, n).clicked() {
                    self.views[vi].look = l;
                    ui.close();
                }
            }
        });
        x += 80.0;
        // Painting and the checker pattern need shading, so the plain look gives way to the usual one.
        let forced = self.painting() || self.checker || self.shelf == Shelf::Paint;
        let label = match self.views[vi].style {
            Style::Solid if forced => Style::Default.label(),
            s => s.label(),
        };
        let (r, c) = pill(ui, x, 104.0, &format!("{label} Style"), false);
        p.text(c, Align2::CENTER_CENTER, label, font(11.0), hex(0xc8c8c8));
        Popup::menu(&r.on_hover_text("How surfaces are drawn")).show(|ui| {
            ui.set_min_width(120.0);
            for (l, n) in Style::ALL {
                if ui.selectable_label(self.views[vi].style == l, n).clicked() {
                    self.views[vi].style = l;
                    ui.close();
                }
            }
        });
        x += 112.0;
        if !self.views[vi].fold {
            let v = &self.views[vi];
            let l = [
                ("checker", "Checker Pattern", "Shows a checker pattern to judge the texture map", self.checker),
                ("four", "Four Views Here", "One or four views (Num 0)", self.quad),
                ("helpers", "Hide Helpers", "Hides cameras, lights and joints", !v.helpers),
                ("wires", "Hide Wires", "Hides the wires on items that are not being edited", !v.wire),
                ("dims", "Show Dimensions", "Writes the size of the selection into the view", self.dims),
                ("axes", "Grid", "Shows the grid and the axes", v.grid),
                ("text", "Hide Text", "Hides the text in the corner", !v.info),
                ("half", "Wireframe Only", "Switches between surfaces and wires", v.style == Style::Wire),
            ];
            for (i, (g, name, tip, on)) in l.into_iter().enumerate() {
                if x + 21.0 > end {
                    break;
                }
                let (r, c) = pill(ui, x, 21.0, name, on);
                glyph(&p, c, g, if on { hex(0x202020) } else { hex(0xd0d0d0) }, 0.72);
                x += 23.0;
                if r.on_hover_text(tip).clicked() {
                    let v = &mut self.views[vi];
                    match i {
                        0 => self.checker = !self.checker,
                        1 => {
                            self.quad = !self.quad;
                            self.focus_view = vi;
                        }
                        2 => v.helpers = !v.helpers,
                        3 => v.wire = !v.wire,
                        4 => self.dims = !self.dims,
                        5 => v.grid = !v.grid,
                        6 => v.info = !v.info,
                        _ => v.style = if v.style == Style::Wire { Style::Solid } else { Style::Wire },
                    }
                }
            }
        }
        if rect.width() < 330.0 {
            return;
        }
        let tool = |ui: &mut Ui, off: f32, g: &str, name: &str, tip: &str, col: Color32| {
            let r = Rect::from_center_size(Pos2::new(rect.right() - off, mid), vec2(18.0, 18.0));
            let resp = ui.interact(r, id.with(name), Sense::click_and_drag());
            // A dark edge keeps them readable on any model.
            glyph(&p, r.center() + vec2(1.0, 1.0), g, Color32::from_black_alpha(120), 0.85);
            glyph(&p, r.center(), g, if resp.hovered() || resp.dragged() { Color32::WHITE } else { col }, 0.85);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            resp.on_hover_text(tip)
        };
        let pale = hex(0xd8d8d8);
        for (off, g, n, tip) in [(113.0, "pan", Nav::Pan, "Drag to move the view"), (93.0, "orbit", Nav::Orbit, "Drag to turn the view"), (73.0, "zoom", Nav::Zoom, "Drag to zoom")] {
            let r = tool(ui, off, g, tip, tip, pale);
            if r.dragged() && self.views[vi].look != Look::Camera && !(s.flat && n == Nav::Orbit) {
                self.steer(vi, n, r.drag_delta(), s);
            }
        }
        if tool(ui, 54.0, "grow", "Whole Window", "Give the view the whole window, or bring the panels back", hex(0xf0c030)).clicked() {
            self.desk.wide = !self.desk.wide;
        }
        let r = tool(ui, 36.0, "gear", "View Options", "Options of this view", pale);
        Popup::menu(&r).show(|ui| {
            ui.set_min_width(180.0);
            let v = &mut self.views[vi];
            crate::props::tickbox(ui, &mut v.grid, "Grid and Axes");
            crate::props::tickbox(ui, &mut v.wire, "Wires on All Items");
            crate::props::tickbox(ui, &mut v.helpers, "Cameras, Lights and Joints");
            crate::props::tickbox(ui, &mut v.info, "Text in the Corner");
            ui.separator();
            for c in [Cmd::Fit, Cmd::FitSel, Cmd::Quad] {
                if ui.button(c.label()).clicked() {
                    self.run(c);
                    ui.close();
                }
            }
        });
        let fold = self.views[vi].fold;
        if tool(ui, 19.0, if fold { "back" } else { "next" }, "Fold Buttons", "Show or hide the small buttons", pale).clicked() {
            self.views[vi].fold = !fold;
        }
    }

    /// The compass and the text in the corner of a view.
    pub fn hud(&self, paint: &Painter, rect: Rect, vi: usize, s: &Snap, step: f32) {
        use glam::Vec3;
        const AXIS: [Color32; 3] = [hex(0xe04038), hex(0x3cc03c), hex(0x4868f0)];
        let o = Pos2::new(rect.left() + 38.0, rect.bottom() - 24.0);
        let to = |v: Vec3| egui::vec2(v.dot(s.x), -v.dot(s.y)) * 30.0;
        // The two directions that lie flattest in the picture span a small sheet.
        let mut k = [0, 1, 2];
        k.sort_by(|a, b| Vec3::AXES[*a].dot(s.dir).abs().total_cmp(&Vec3::AXES[*b].dot(s.dir).abs()));
        let (a, b) = (to(Vec3::AXES[k[0]]), to(Vec3::AXES[k[1]]));
        // It stays inside the view however it is turned.
        let low = [a.y, b.y, a.y + b.y, to(Vec3::AXES[k[2]]).y].into_iter().fold(0.0, f32::max);
        let o = o - vec2(0.0, (low - 12.0).max(0.0));
        paint.add(Shape::convex_polygon(vec![o, o + a, o + a + b, o + b], hex(0x6a6a6a), Stroke::new(1.0, hex(0xa0a0a0))));
        for i in [k[2], k[1], k[0]] {
            let d = to(Vec3::AXES[i]);
            paint.line_segment([o, o + d], Stroke::new(1.4, AXIS[i]));
            if d.length() > 5.0 {
                paint.text(o + d + d.normalized() * 6.0, Align2::CENTER_CENTER, ["X", "Y", "Z"][i], font(10.0), AXIS[i]);
            }
        }
        // The names of the axes stand at their far ends.
        if self.views[vi].grid && !s.flat {
            let up = crate::viewport::work_axis(s);
            for (i, m) in (0..3).filter(|i| *i != up).flat_map(|i| [(i, 1.0), (i, -1.0)]) {
                let (q, w) = s.info(glam::Mat4::IDENTITY).project(Vec3::AXES[i] * step * 14.1 * m);
                let q = Pos2::new(rect.left() + q.x, rect.top() + q.y);
                if w > 0.0 && rect.shrink(30.0).contains(q) {
                    paint.text(q, Align2::CENTER_CENTER, format!("{}{}", if m > 0.0 { "+" } else { "-" }, ["X", "Y", "Z"][i]), font(11.0), hex(0x2f2f2f));
                }
            }
        }
        // What the camera sees is framed, and the rest is darker.
        if vi == crate::lay::CAMERA {
            let pic = self.scene.render.w as f32 / self.scene.render.h.max(1) as f32;
            let size = if rect.width() / rect.height() > pic { vec2(rect.height() * pic, rect.height()) } else { vec2(rect.width(), rect.width() / pic) };
            let r = Rect::from_center_size(rect.center(), size);
            for x in [r.left(), r.right()] {
                if x > rect.left() + 1.0 && x < rect.right() - 1.0 {
                    paint.vline(x, rect.y_range(), Stroke::new(1.0, Color32::BLACK));
                }
            }
            for y in [r.top(), r.bottom()] {
                if y > rect.top() + 1.0 && y < rect.bottom() - 1.0 {
                    paint.hline(rect.x_range(), y, Stroke::new(1.0, Color32::BLACK));
                }
            }
            let name = if self.scene.main_cam().is_some() { "Render Camera" } else { "No camera: the view of the model" };
            paint.text(rect.center_bottom() - vec2(0.0, 7.0), Align2::CENTER_BOTTOM, name, font(11.0), hex(0xc8c8c8));
        }
        if !self.views[vi].info {
            return;
        }
        let mut lines: Vec<(String, Color32)> = vec![];
        let pale = hex(0xc8ccd0);
        let names: Vec<&str> = self.scene.sel.iter().filter_map(|i| self.scene.get(*i)).map(|i| i.name.as_str()).collect();
        lines.push((match names[..] {
            [] => "No Items".into(),
            [n] => n.into(),
            _ => format!("{} Items", names.len()),
        }, hex(0xffcc4c)));
        if let Some(m) = self.scene.mesh() {
            let what = |n: usize, t: usize, none: &str| if n == 0 { none.to_string() } else { format!("{n} of {t}") };
            lines.push((match self.mode {
                Mode::Vert => format!("Vertices : {}", what(m.sel_v.len(), m.pos.len(), "All")),
                Mode::Edge => format!("Edges : {}", if m.sel_e.is_empty() { "All".into() } else { m.sel_e.len().to_string() }),
                Mode::Item => "Items".into(),
                _ => format!("Polygons : {}", what(m.sel_p.len(), m.polys.len(), if m.has_subd() { "Subdivision" } else { "Face" })),
            }, pale));
        }
        let keyed: usize = self.scene.sel.iter().filter_map(|i| self.scene.get(*i)).map(|i| i.keys.len()).sum();
        lines.push((format!("Channels: {keyed}"), pale));
        lines.push((format!("Deformers: {}", if self.deform { "ON" } else { "OFF" }), pale));
        lines.push((format!("GL: {}", self.tris), pale));
        lines.push((length(step), pale));
        for (i, (l, c)) in lines.iter().rev().enumerate() {
            let p = Pos2::new(rect.right() - 13.0, rect.bottom() - 7.0 - i as f32 * 15.0);
            paint.text(p + vec2(1.0, 1.0), Align2::RIGHT_BOTTOM, l, font(11.0), Color32::from_black_alpha(120));
            paint.text(p, Align2::RIGHT_BOTTOM, l, font(11.0), *c);
        }
    }

    // ------------------------------------------------------------ the right side
    pub fn right_side(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let h = ui.available_height();
        egui::Panel::bottom("line").exact_size(36.0).show_separator_line(false).frame(egui::Frame::NONE).show(ui, |ui| self.command_line(ui));
        let h2 = h - 36.0;
        if self.desk.tall != 2 {
            let up = egui::Panel::top(if self.desk.tall == 1 { "upper full" } else { "upper" }).frame(egui::Frame::NONE);
            let up = if self.desk.tall == 1 { up.exact_size((h2 - 25.0).max(60.0)) } else { up.resizable(true).default_size(h2 * 0.50).size_range(80.0..=(h2 - 80.0).max(81.0)) };
            up.show(ui, |ui| self.upper(ui));
        }
        let l: &[(&str, LowTab)] = if self.shelf == Shelf::Odo {
            &[("Properties", LowTab::Properties), ("Channels", LowTab::Channels), ("Vertex Maps", LowTab::Maps), ("Stats", LowTab::Stats)]
        } else {
            &[("Properties", LowTab::Properties), ("Channels", LowTab::Channels), ("Lists", LowTab::Lists)]
        };
        if !l.iter().any(|t| t.1 == self.low) {
            self.low = if self.low == LowTab::Lists { LowTab::Maps } else { LowTab::Lists };
        }
        let names: Vec<(&str, bool)> = l.iter().map(|t| (t.0, t.1 == self.low)).collect();
        let (t, grow, more) = tabs(ui, &names, self.desk.tall == 2);
        if let Some(t) = t {
            self.low = l[t].1;
        }
        if grow {
            self.desk.tall = if self.desk.tall == 2 { 0 } else { 2 };
        }
        Popup::menu(&more).show(|ui| {
            for c in [Cmd::X(Ext::CenterItem), Cmd::X(Ext::PivotCenter), Cmd::X(Ext::FreezeXform), Cmd::X(Ext::Key(0))] {
                if ui.button(c.label()).clicked() {
                    self.run(c);
                    ui.close();
                }
            }
        });
        if self.desk.tall == 1 {
            return;
        }
        egui::Frame::new().inner_margin(5).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            self.pane(ui, match self.low {
                LowTab::Properties => Pane::Properties,
                LowTab::Maps => Pane::Maps,
                LowTab::Stats => Pane::Stats,
                LowTab::Channels => Pane::Channels,
                LowTab::Lists => Pane::Lists,
            })
        });
    }
    fn upper(&mut self, ui: &mut Ui) {
        const T: [(RightTab, &str); 4] = [(RightTab::Items, "Items"), (RightTab::Shading, "Shading"), (RightTab::Groups, "Groups"), (RightTab::Images, "Images")];
        let l = T.map(|(t, n)| (n, self.right == t));
        let (t, grow, more) = tabs(ui, &l, self.desk.tall == 1);
        if let Some(t) = t {
            self.right = T[t].0;
        }
        if grow {
            self.desk.tall = if self.desk.tall == 1 { 0 } else { 1 };
        }
        Popup::menu(&more).show(|ui| {
            for c in [Cmd::NewMesh, Cmd::NewGroup, Cmd::NewSun, Cmd::NewLamp, Cmd::X(Ext::Instance), Cmd::Parent, Cmd::Unparent] {
                if ui.button(c.label()).clicked() {
                    self.as_items(c);
                    ui.close();
                }
            }
        });
        egui::Frame::new().inner_margin(egui::Margin { left: 5, right: 5, top: 2, bottom: 5 }).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.spacing_mut().interact_size.y = 16.0;
            self.pane(ui, match self.right {
                RightTab::Items => Pane::Items,
                RightTab::Shading => Pane::Shading,
                RightTab::Groups => Pane::Groups,
                RightTab::Images => Pane::Images,
            })
        });
    }
    /// Runs a command on whole items, whatever is being worked on.
    pub fn as_items(&mut self, c: Cmd) {
        let m = self.mode;
        self.mode = Mode::Item;
        self.run(c);
        self.mode = m;
    }

    pub fn item_list(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let w = (ui.available_width() * 0.44).max(110.0);
            let r = group(ui, 16.0, &[Cell { w: w - 20.0, ..cell("Add Item", Art::No, "Add Item") }, Cell { w: 20.0, drop: true, ..cell("Kinds of Items", Art::No, "") }]);
            let both = r[0].union(r[1].clone());
            Popup::menu(&both).show(|ui| {
                ui.set_min_width(170.0);
                for c in [Cmd::NewMesh, Cmd::NewGroup, Cmd::NewSun, Cmd::NewLamp, Cmd::X(Ext::Instance)] {
                    if ui.button(c.label()).clicked() {
                        self.run(c);
                        ui.close();
                    }
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (shut, flat, kind) = (!self.desk.shut.is_empty(), self.desk.flat, self.desk.kind);
                let b = group(ui, 16.0, &[
                    Cell { w: 18.0, ..cell("Fold or Unfold All Items", Art::Line("branch", TEXT), "").on(shut) },
                    Cell { w: 18.0, ..cell("Plain List", Art::Line("rows", TEXT), "").on(flat) },
                    Cell { w: 18.0, ..cell("Kinds to Show", Art::Line("funnel", TEXT), "").on(kind > 0) },
                ]);
                if b[0].clicked() {
                    self.desk.shut = if shut { HashSet::new() } else { self.scene.items.iter().filter_map(|i| i.parent).collect() };
                }
                if b[1].clicked() {
                    self.desk.flat = !flat;
                }
                Popup::menu(&b[2]).show(|ui| {
                    ui.set_min_width(120.0);
                    for (k, n) in ["All", "Meshes", "Lights", "Cameras", "Groups and Joints"].into_iter().enumerate() {
                        if ui.selectable_label(k == kind, n).clicked() {
                            self.desk.kind = k;
                            ui.close();
                        }
                    }
                });
                let on = self.desk.filter.is_some();
                let f = group(ui, 16.0, &[Cell { w: 44.0, ..cell("Filter Items", Art::No, "Filter").on(on) }]).remove(0);
                if f.on_hover_text("Show only items whose name contains some letters").clicked() {
                    self.desk.filter = if on { None } else { Some(String::new()) };
                }
                let s = group(ui, 16.0, &[Cell { w: 44.0, ..cell("Select Items", Art::No, "Select") }]).remove(0);
                Popup::menu(&s).show(|ui| {
                    ui.set_min_width(120.0);
                    type Test = fn(&What) -> bool;
                    let l: [(&str, Test); 7] = [
                        ("All", |_| true), ("None", |_| false), ("Meshes", |w| matches!(w, What::Mesh(_) | What::Instance(_) | What::Replica(..))), ("Lights", |w| matches!(w, What::Light(_))), ("Cameras", |w| matches!(w, What::Camera(_))),
                        ("Joints", |w| matches!(w, What::Joint)),
                        ("Particle Items", |w| matches!(w, What::Grains(_))),
                    ];
                    for (n, t) in l {
                        if ui.button(n).clicked() {
                            let l: Vec<u32> = self.scene.items.iter().filter(|i| t(&i.what)).map(|i| i.id).collect();
                            self.choose(l);
                            ui.close();
                        }
                    }
                });
            });
        });
        if let Some(f) = &mut self.desk.filter {
            let w = ui.available_width();
            field(ui, w, |ui| ui.add_sized([w, 19.0], egui::TextEdit::singleline(f).hint_text("Part of a name")));
        }

        // ---- the table: three narrow columns and the tree
        let all = ui.available_rect_before_wrap();
        let line = hex(0x707c88);
        let head = Rect::from_min_size(all.min, vec2(all.width(), 18.0));
        let p = ui.painter_at(all);
        p.rect_filled(all, 0.0, hex(0x9098a0));
        for i in 0..(all.height() / 18.0) as usize + 1 {
            if i % 2 == 1 {
                p.rect_filled(Rect::from_min_size(all.min + vec2(0.0, i as f32 * 18.0), vec2(all.width(), 18.0)), 0.0, hex(0x949ca4));
            }
        }
        p.rect_filled(head, 0.0, hex(0x64707c));
        glyph(&p, head.left_center() + vec2(12.0, 0.0), "eye", Color32::BLACK, 0.85);
        glyph(&p, head.left_center() + vec2(37.0, 0.0), "plus", hex(0xe8e8e8), 0.6);
        axes_mark(&p, head.left_center() + vec2(62.0, 0.0));
        p.text(head.left_center() + vec2(89.0, 0.0), Align2::LEFT_CENTER, "Name", font(11.5), hex(0xc4ccd4));
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.advance_cursor_after_rect(head);

        // Children follow their parent; every row knows where lines go on below it.
        struct Row {
            id: u32,
            trail: Vec<bool>,
            kids: bool,
        }
        fn walk(s: &Scene, up: Option<u32>, trail: &[bool], shut: &HashSet<u32>, out: &mut Vec<Row>) {
            let l: Vec<u32> = s.items.iter().filter(|i| i.parent == up).map(|i| i.id).collect();
            for (n, id) in l.iter().enumerate() {
                let mut t = trail.to_vec();
                t.push(n + 1 < l.len());
                out.push(Row { id: *id, trail: t.clone(), kids: s.items.iter().any(|i| i.parent == Some(*id)) });
                if trail.len() < 32 && !shut.contains(id) {
                    walk(s, Some(*id), &t, shut, out);
                }
            }
        }
        let mut rows = vec![];
        let want = self.desk.filter.as_ref().map(|f| f.trim().to_lowercase()).filter(|f| !f.is_empty());
        let kind = self.desk.kind;
        let fits = |i: &&Item| match (kind, &i.what) {
            (0, _) => true,
            (1, w) => matches!(w, What::Mesh(_) | What::Instance(_) | What::Replica(..)),
            (2, w) => matches!(w, What::Light(_)),
            (3, w) => matches!(w, What::Camera(_)),
            (_, w) => matches!(w, What::Group | What::Joint | What::Grains(_)),
        };
        if want.is_some() || kind > 0 || self.desk.flat {
            let f = want.clone().unwrap_or_default();
            rows.extend(self.scene.items.iter().filter(fits).filter(|i| i.name.to_lowercase().contains(&f)).map(|i| Row { id: i.id, trail: vec![false], kids: false }));
        } else if !self.desk.shut.contains(&ROOT) {
            walk(&self.scene, None, &[], &self.desk.shut, &mut rows);
        }
        let active = self.active();
        let main = self.scene.main_cam();
        let (mut click, mut eye, mut fold, mut toggle, mut hang) = (None, None, None, None, None);
        let title = self.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().to_string()).unwrap_or("Untitled".into());
        let faint = hex(0x4a5662);
        let base = ui.scope_id().with("items");
        egui::ScrollArea::vertical().auto_shrink([false; 2]).id_salt("items").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            // ---- the scene itself
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::click());
            let p = ui.painter_at(r);
            let mid = r.center().y;
            glyph(&p, Pos2::new(r.left() + 12.0, mid), "eye", Color32::BLACK, 0.85);
            let open = !self.desk.shut.contains(&ROOT);
            glyph(&p, Pos2::new(r.left() + 83.0, mid), if open { "down" } else { "next" }, faint, 0.7);
            glyph(&p, Pos2::new(r.left() + 105.0, mid), "scene", hex(0x202428), 0.8);
            p.text(Pos2::new(r.left() + 115.0, mid), Align2::LEFT_CENTER, format!("{title}{}", if self.dirty { "*" } else { "" }), bold(11.5), Color32::BLACK);
            if resp.dnd_release_payload::<u32>().is_some_and(|d| {
                hang = Some((*d, None));
                true
            }) {
            } else if resp.clicked() {
                fold = Some(ROOT);
            }
            // ---- its items
            for row in &rows {
                let id = row.id;
                let i = self.scene.get(id).unwrap().clone();
                let on = self.scene.sel.contains(&id);
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
                let resp = ui.interact(r, base.with(id), Sense::click_and_drag());
                let mid = r.center().y;
                let p = ui.painter_at(r);
                if on {
                    p.rect_filled(r, 0.0, hex(0x505860));
                } else if resp.hovered() {
                    p.rect_filled(r, 0.0, hex(0xa0a8b0));
                }
                resp.dnd_set_drag_payload(id);
                if let Some(d) = resp.dnd_release_payload::<u32>()
                    && *d != id
                {
                    hang = Some((*d, Some(id)));
                }
                let col = if on { ACCENT } else { Color32::BLACK };
                let spot = |ui: &mut Ui, x: f32, n: &str, tip: &str| ui.interact(Rect::from_center_size(Pos2::new(r.left() + x, mid), vec2(23.0, 18.0)), base.with((n, id)), Sense::click()).on_hover_text(tip).clicked();
                if spot(ui, 12.0, "eye", "Show or hide") {
                    eye = Some(id);
                }
                if spot(ui, 37.0, "plus", "Select this item too, or leave it out") {
                    toggle = Some(id);
                }
                glyph(&p, Pos2::new(r.left() + 12.0, mid), "eye", if i.visible { col } else { col.gamma_multiply(0.2) }, 0.85);
                if on {
                    glyph(&p, Pos2::new(r.left() + 37.0, mid), "plus", hex(0xe8e8e8), 0.5);
                }
                if !i.keys.is_empty() || !i.cons.is_empty() {
                    axes_mark(&p, Pos2::new(r.left() + 62.0, mid));
                }
                // ---- dotted lines of the tree
                let x = |k: usize| r.left() + 83.0 + 18.0 * k as f32;
                let dots = Stroke::new(1.0, faint);
                let d = row.trail.len() - 1;
                for (k, more) in row.trail.iter().enumerate() {
                    if *more || k == d {
                        let low = if *more { r.bottom() } else { mid };
                        p.extend(Shape::dotted_line(&[Pos2::new(x(k), r.top()), Pos2::new(x(k), low)], dots.color, 2.0, 0.5));
                    }
                }
                p.extend(Shape::dotted_line(&[Pos2::new(x(d), mid), Pos2::new(x(d) + 7.0, mid)], dots.color, 2.0, 0.5));
                if row.kids {
                    glyph(&p, Pos2::new(x(d) + 10.0, mid), if self.desk.shut.contains(&id) { "next" } else { "down" }, faint, 0.6);
                    if ui.interact(Rect::from_center_size(Pos2::new(x(d) + 10.0, mid), vec2(14.0, 18.0)), base.with(("fold", id)), Sense::click()).clicked() {
                        fold = Some(id);
                    }
                } else {
                    p.rect_filled(Rect::from_center_size(Pos2::new(x(d) + 9.0, mid), vec2(3.0, 3.0)), 0.0, faint);
                }
                let icon = Pos2::new(x(d) + 34.0, mid);
                let after = item_mark(&p, icon, &i, main == Some(id));
                let left = icon.x + after;
                if let Some((_, name)) = self.rename.as_mut().filter(|n| n.0 == id) {
                    let t = ui.put(Rect::from_min_max(Pos2::new(left - 3.0, r.top()), r.max), egui::TextEdit::singleline(name).text_color(Color32::BLACK));
                    t.request_focus();
                    if t.lost_focus() || ui.input(|i| i.key_pressed(Key::Enter)) {
                        let (_, name) = self.rename.take().unwrap();
                        if !name.trim().is_empty() && name != i.name {
                            self.remember("Rename Item");
                            self.scene.get_mut(id).unwrap().name = name.trim().into();
                        }
                    }
                    continue;
                }
                let empty = i.mesh().is_some_and(|m| m.pos.is_empty());
                let col = if !on && (empty || !i.visible) { hex(0x66707a) } else { col };
                let own = main == Some(id) || Some(id) == active && self.scene.items.iter().filter(|i| i.mesh().is_some()).count() > 1;
                p.text(Pos2::new(left, mid), Align2::LEFT_CENTER, &i.name, if own { bold(11.5) } else { font(11.5) }, col);
                if resp.double_clicked() {
                    self.rename = Some((id, i.name.clone()));
                } else if resp.clicked() {
                    click = Some(id);
                }
                resp.context_menu(|ui| {
                    if !self.scene.sel.contains(&id) {
                        self.scene.sel = vec![id];
                    }
                    if ui.button("Rename").clicked() {
                        self.rename = Some((id, i.name.clone()));
                        ui.close();
                    }
                    for c in [Cmd::Duplicate, Cmd::X(Ext::Instance), Cmd::Parent, Cmd::Unparent, Cmd::X(Ext::MergeMeshes), Cmd::Delete] {
                        if ui.button(c.label()).clicked() {
                            self.as_items(c);
                            ui.close();
                        }
                    }
                });
            }
        });
        let p = ui.painter_at(all);
        for x in [24.5, 49.5, 74.5] {
            p.vline(all.left() + x, all.y_range(), Stroke::new(1.0, line));
        }
        p.rect_stroke(all, 0.0, Stroke::new(1.0, RIM), StrokeKind::Inside);
        if let Some((d, up)) = hang
            && self.scene.get(d).is_some_and(|i| i.parent != up)
            && !up.is_some_and(|u| self.scene.is_under(u, d))
        {
            self.remember("Parent");
            self.drop_tool();
            self.reparent(d, up);
        }
        if let Some(f) = fold
            && !self.desk.shut.remove(&f)
        {
            self.desk.shut.insert(f);
        }
        let add = click.is_some() && ui.input(|i| i.modifiers.shift || i.modifiers.ctrl);
        if let Some(id) = toggle.or(click.filter(|_| add)) {
            let mut l = self.scene.sel.clone();
            if l.contains(&id) { l.retain(|x| *x != id) } else { l.push(id) }
            self.choose(l);
        } else if let Some(id) = click {
            self.choose(vec![id]);
        }
        if let Some(id) = eye {
            self.remember("Visibility");
            let i = self.scene.get_mut(id).unwrap();
            i.visible = !i.visible;
        }
    }
    /// Selects items from one of the lists.
    pub fn choose(&mut self, l: Vec<u32>) {
        if l != self.scene.sel {
            self.remember("Select Item");
            self.drop_tool_if_other(&l);
            self.select_items(l);
        }
        self.focus = Focus::Items;
    }

    /// Groups with what they hold, and the stored selections of the mesh.
    pub fn group_list(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.button("New Group").on_hover_text("An empty group; drag items onto it in the Items list").clicked() {
                self.run(Cmd::NewGroup);
                self.right = RightTab::Groups;
            }
            if ui.button("Group Selected").on_hover_text("Puts the selected items into a new group").clicked() && !self.scene.sel.is_empty() {
                let l = self.scene.sel.clone();
                self.remember("Group Selected");
                self.drop_tool();
                let g = self.scene.add("Group", What::Group);
                for i in l {
                    self.reparent(i, Some(g));
                }
                self.scene.sel = vec![g];
            }
        });
        egui::ScrollArea::vertical().auto_shrink([false; 2]).id_salt("groups").show(ui, |ui| {
            heading(ui, "Groups");
            let l: Vec<(u32, String)> = self.scene.items.iter().filter(|i| matches!(i.what, What::Group)).map(|i| (i.id, i.name.clone())).collect();
            if l.is_empty() {
                crate::paint::note(ui, "No groups yet");
            }
            for (n, (id, name)) in l.into_iter().enumerate() {
                let inside: Vec<u32> = self.scene.items.iter().filter(|i| i.id != id && self.scene.is_under(i.id, id)).map(|i| i.id).collect();
                let on = self.scene.sel.contains(&id);
                let (r, resp) = list_row(ui, n, on);
                let c = if on { ACCENT } else { Color32::BLACK };
                ui.painter().text(r.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, name, font(11.5), c);
                ui.painter().text(r.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, inside.len(), font(11.5), c);
                if resp.on_hover_text("Click to select the group with everything in it").clicked() {
                    self.choose([inside, vec![id]].concat());
                }
            }
            let l: Vec<String> = self.scene.mesh().map(|m| m.sets.iter().map(|s| format!("{} ({})", s.name, ["Vertices", "Edges", "Polygons"][s.mode.min(2) as usize])).collect()).unwrap_or_default();
            heading(ui, "Stored Selections");
            if l.is_empty() {
                crate::paint::note(ui, "Select something and press Assign Selection Set in the Select tab");
            }
            for (k, n) in l.iter().enumerate() {
                let (r, resp) = list_row(ui, k, false);
                ui.painter().text(r.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, n, font(11.5), Color32::BLACK);
                if resp.clicked() {
                    self.recall(k);
                }
            }
        });
    }

    pub fn image_list(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (n, c) in [("Load Image...", Ext::TexLoad), ("New Image", Ext::TexNew), ("Save Image...", Ext::TexSave)] {
                if ui.button(n).clicked() {
                    self.run(Cmd::X(c));
                }
            }
        });
        let k = self.tex_mat();
        let now = self.scene.tex_of(k);
        let l = self.scene.images.clone();
        self.desk.thumbs.retain(|p, _| l.iter().any(|i| std::sync::Arc::as_ptr(&i.px) as usize == *p));
        let mut put = None;
        egui::ScrollArea::vertical().auto_shrink([false; 2]).id_salt("images").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if l.is_empty() {
                crate::paint::note(ui, "No images yet. Load one, or paint on the model.");
            }
            for (n, i) in l.iter().enumerate() {
                let on = now == Some(n);
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                let p = ui.painter_at(r);
                p.rect_filled(r, 0.0, if on { hex(0x505860) } else if n % 2 == 0 { hex(0x9098a0) } else { hex(0x949ca4) });
                let t = self.desk.thumbs.entry(std::sync::Arc::as_ptr(&i.px) as usize).or_insert_with(|| {
                    let px: Vec<Color32> = (0..40 * 40u32)
                        .map(|k| {
                            let (x, y) = ((k % 40) * i.w / 40, (k / 40) * i.h / 40);
                            let q = ((y * i.w + x) * 4) as usize;
                            i.px.get(q..q + 3).map(|c| Color32::from_rgb(c[0], c[1], c[2])).unwrap_or(Color32::GRAY)
                        })
                        .collect();
                    ui.ctx().load_texture("thumb", egui::ColorImage::new([40, 40], px), Default::default())
                });
                let b = Rect::from_min_size(r.min + vec2(4.0, 2.0), vec2(40.0, 40.0));
                p.image(t.id(), b, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                let c = if on { ACCENT } else { Color32::BLACK };
                p.text(r.left_center() + vec2(52.0, -7.0), Align2::LEFT_CENTER, &i.name, font(11.5), c);
                p.text(r.left_center() + vec2(52.0, 8.0), Align2::LEFT_CENTER, format!("{} x {}", i.w, i.h), font(10.5), c.gamma_multiply(0.75));
                if resp.on_hover_text(format!("Double-click to put it on the material {}", self.scene.materials[k].name)).double_clicked() {
                    put = Some(n);
                }
            }
        });
        if let Some(n) = put {
            self.remember("Set Texture");
            self.show_colors();
            self.need_uv();
            self.scene.set_tex(k, Some(n));
        }
    }

    /// Every number of an item that can move over time, with a mark that sets and removes its key.
    pub fn channels(&mut self, ui: &mut Ui) {
        let Some(id) = self.scene.sel.last().copied() else {
            return crate::paint::note(ui, "Select an item to see its channels");
        };
        let Some(i) = self.scene.get(id).cloned() else { return };
        heading(ui, &i.name);
        let now = self.scene.time.now.round();
        egui::ScrollArea::vertical().auto_shrink([false; 2]).id_salt("channels").show(ui, |ui| {
            for (c, name) in CHANS.iter().enumerate() {
                let unit = match c {
                    0..=2 => Unit::Dist,
                    3..=5 => Unit::Angle,
                    6..=9 => Unit::Pct,
                    _ => match i.what {
                        What::Light(_) => Unit::Num,
                        What::Camera(_) => Unit::Dist,
                        What::Grains(ref g) if g.p.has("rate") => Unit::Num,
                        _ => continue,
                    },
                };
                if c == 9 && !i.cons.iter().any(|k| k.kind == crate::anim::LinkKind::Path) {
                    continue;
                }
                let c = c as u8;
                let track = i.keys.iter().find(|k| k.chan == c);
                let here = track.is_some_and(|k| k.keys.iter().any(|k| (k.t - now).abs() < 0.5));
                let mut v = i.chan(c);
                ui.horizontal(|ui| {
                    let (r, resp) = ui.allocate_exact_size(vec2(18.0, 19.0), Sense::click());
                    let m = r.center();
                    let l = vec![m - vec2(0.0, 5.0), m + vec2(4.5, 0.0), m + vec2(0.0, 5.0), m - vec2(4.5, 0.0)];
                    ui.painter().add(Shape::convex_polygon(l, if here { LIT } else if track.is_some() { hex(0x7c6a48) } else { hex(0x3a3a3a) }, Stroke::new(1.0, if resp.hovered() { TEXT } else { hex(0x808080) })));
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Key {name}")));
                    if resp.on_hover_text("Sets a key at this frame, or removes it").clicked() {
                        self.flip_key(&[id], c);
                    }
                    if num_row(ui, name, &mut v, unit, -1e6, 1e6) {
                        self.put_chan(&[id], c, v, here);
                    }
                });
            }
        });
    }

    // ------------------------------------------------------------ the command line
    pub fn command_line(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let p = ui.painter().clone();
        p.hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0, DARK));
        p.hline(r.x_range(), r.top() + 1.5, Stroke::new(1.0, LIGHT));
        let mid = r.center().y + 1.0;
        p.text(Pos2::new(r.left() + 7.0, mid), Align2::LEFT_CENTER, ">", font(12.0), TEXT);
        let b = Rect::from_min_max(Pos2::new(r.left() + 21.0, mid - 10.0), Pos2::new(r.right() - 27.0, mid + 10.0));
        let resp = field(ui, 0.0, |ui| ui.put(b, egui::TextEdit::singleline(&mut self.desk.line).hint_text(RichText::new("Command").color(Color32::BLACK)).id_salt("command").margin(vec2(7.0, 2.0))));
        let resp = resp.on_hover_text("Type the name of any button or menu entry, or a line of a script, and press Enter");
        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            let t = std::mem::take(&mut self.desk.line);
            self.run_line(&t);
        }
        if resp.has_focus() && ui.input(|i| i.key_pressed(Key::ArrowUp)) && !self.desk.said.is_empty() {
            self.desk.back = (self.desk.back + 1).min(self.desk.said.len());
            self.desk.line = self.desk.said[self.desk.said.len() - self.desk.back].clone();
        }
        let typed = self.desk.line.trim().to_lowercase();
        if resp.has_focus() && !typed.is_empty() {
            let mut l: Vec<Cmd> = Cmd::all().into_iter().filter(|c| c.label().to_lowercase().contains(&typed)).collect();
            l.sort_by_key(|c| !c.label().to_lowercase().starts_with(&typed));
            l.truncate(10);
            let mut go = None;
            Popup::from_response(&resp).open(!l.is_empty()).align(egui::RectAlign::TOP_START).show(|ui| {
                ui.set_min_width(200.0);
                for c in &l {
                    if ui.add(egui::Button::new(c.label()).shortcut_text(c.key()).min_size(vec2(200.0, 18.0))).is_pointer_button_down_on() {
                        go = Some(*c);
                    }
                }
            });
            if let Some(c) = go {
                self.desk.line.clear();
                self.say_line(&c.label());
                resp.surrender_focus();
                self.act(c);
            }
        }
        let b = Rect::from_min_max(Pos2::new(r.right() - 24.0, mid - 11.0), Pos2::new(r.right() - 3.0, mid + 11.0));
        let h = ui.interact(b, ui.scope_id().with("history"), Sense::click());
        p.rect(b, 5.0, if h.hovered() { HOVER } else { BUTTON }, Stroke::new(1.0, RIM), StrokeKind::Inside);
        p.circle_stroke(b.center(), 5.6, Stroke::new(1.6, hex(0xc06060)));
        h.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Command History"));
        Popup::menu(&h.on_hover_text("What was done so far")).show(|ui| {
            ui.set_min_width(200.0);
            ui.label(RichText::new("Command History").color(FAINT));
            let l: Vec<String> = self.log.iter().rev().take(25).cloned().collect();
            for t in l {
                let c = Cmd::all().into_iter().find(|c| c.label() == t);
                if ui.add_enabled(c.is_some(), egui::Button::new(&t)).clicked() {
                    self.act(c.unwrap());
                    ui.close();
                }
            }
        });
        ui.allocate_rect(r, Sense::hover());
    }
    fn say_line(&mut self, t: &str) {
        self.desk.said.push(t.into());
        self.desk.back = 0;
    }
    /// Runs one typed line: a command by its name, a few of the original's own words, or a script.
    pub fn run_line(&mut self, t: &str) {
        let t = t.trim();
        if t.is_empty() {
            return;
        }
        self.say_line(t);
        self.note = Default::default();
        let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        // Dots at the end mean the window that asks first, when there is also a command that does not.
        let named = |s: &str| {
            let l: Vec<Cmd> = Cmd::all().into_iter().filter(|c| plain(&c.label()) == plain(s)).collect();
            l.iter().copied().find(|c| c.label().ends_with("...") == s.trim().ends_with("...")).or(l.first().copied())
        };
        let words: Vec<&str> = t.split_whitespace().map(|w| w.trim_matches('"')).collect();
        // Words the original's key maps and tool lists use.
        let tool = |n: &str| {
            named(match n {
                "TransformMove" | "xfrm.move" => "Move",
                "TransformRotate" | "xfrm.rotate" => "Rotate",
                "TransformScale" | "xfrm.scale" => "Scale",
                "prim.torus" => "Toroid",
                "prim.sphere" => "Sphere",
                "edge.bevel" => "Edge Bevel",
                "poly.bevel" => "Polygon Bevel",
                "vert.bevel" => "Vertex Bevel",
                "poly.loopSlice" => "Loop Slice",
                "edge.extend" => "Edge Extend",
                "edge.extrude" => "Edge Extrude",
                n => n.rsplit('.').next().unwrap_or(n),
            })
        };
        let known = match words[..] {
            ["tool.set", _, "off", ..] | ["tool.drop"] => Some(Cmd::Drop),
            ["tool.set", n, ..] => tool(n),
            ["select.typeFrom", m, ..] => match m.split(';').next().unwrap_or(m) {
                "vertex" => Some(Cmd::Mode(Mode::Vert)),
                "edge" => Some(Cmd::Mode(Mode::Edge)),
                "polygon" => Some(Cmd::Mode(Mode::Poly)),
                "item" => Some(Cmd::Mode(Mode::Item)),
                "material" => Some(Cmd::Mode(Mode::Mat)),
                _ => None,
            },
            ["select.drop", ..] => Some(Cmd::SelNone),
            ["select.connect"] => Some(Cmd::Connected),
            ["select.loop"] => Some(Cmd::Loop),
            ["select.ring"] => Some(Cmd::Ring),
            ["select.expand"] => Some(Cmd::Grow),
            ["select.contract"] => Some(Cmd::Shrink),
            ["select.invert"] => Some(Cmd::Invert),
            ["app.undo"] => Some(Cmd::Undo),
            ["app.redo"] => Some(Cmd::Redo),
            ["scene.new"] => Some(Cmd::New),
            ["scene.open"] => Some(Cmd::Open),
            ["scene.save"] => Some(Cmd::Save),
            ["poly.triple"] => Some(Cmd::Triple),
            ["poly.flip"] => Some(Cmd::Flip),
            ["viewport.fit"] => Some(Cmd::Fit),
            ["viewport.fitSelected"] => Some(Cmd::FitSel),
            [n] if n.contains('.') => tool(n),
            _ => None,
        };
        if let Some(c) = named(t).or(known) {
            self.act(c);
            if self.note.0.is_empty() {
                self.say(c.label());
            }
        } else if t.contains('(') {
            self.play_script(t);
        } else {
            self.warn(format!("There is no command called \"{t}\""));
        }
    }
    /// Runs a script without touching the one in the editor, and tells how it went.
    fn play_script(&mut self, t: &str) {
        let keep = std::mem::replace(&mut self.script.text, t.into());
        self.run_script();
        self.script.text = keep;
        if let Some((t, _)) = self.script.out.iter().rev().find(|o| o.1).cloned() {
            self.warn(t);
        } else if let [.., (t, _), _] = &self.script.out[..] {
            self.say(t.clone());
        }
    }

    /// The line below the view.
    pub fn status(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let p = ui.painter();
        p.hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0, LIGHT));
        let help = if self.painting() {
            "Left Drag: Paint \u{2022} [Shift]: Smooth \u{2022} [Alt]-[Left Button] Drag: Turn the View"
        } else {
            "Click: Select \u{2022} Right Drag: Lasso \u{2022} [Alt]-[Left Button] Drag: Turn the View \u{2022} Wheel: Zoom"
        };
        let (t, c) = if self.note.0.is_empty() { (help, TEXT) } else { (self.note.0.as_str(), if self.note.1 { hex(0xffb060) } else { TEXT }) };
        let p = ui.painter_at(r);
        let q = self.desk.deck.at;
        p.text(r.left_center() + vec2(7.0, 0.0), Align2::LEFT_CENTER, format!("Position X, Y, Z:   {}, {}, {}", length(q.x), length(q.y), length(q.z)), font(11.5), TEXT);
        let x = r.left() + 260.0;
        p.vline(x, r.y_range(), Stroke::new(1.0, DARK));
        p.vline(x + 1.0, r.y_range(), Stroke::new(1.0, LIGHT));
        let x = x + 7.0;
        p.text(Pos2::new(x, r.center().y), Align2::LEFT_CENTER, t, font(11.5), c);
        ui.allocate_rect(r, Sense::hover());
    }
}
/// Three small coloured axes.
fn axes_mark(p: &Painter, c: Pos2) {
    for (d, col) in [(vec2(0.0, -6.0), 0x62d058), (vec2(-4.5, 4.5), 0x5a86f0), (vec2(5.5, 2.5), 0xf05858)] {
        p.line_segment([c, c + d], Stroke::new(2.2, hex(col)));
    }
}
