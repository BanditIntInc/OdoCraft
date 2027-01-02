//! The toolboxes besides the modelling one. `kits.txt` lists what stands on every side tab; this
//! file reads and draws it, `kitdo.rs` runs it.
//!
//! `@ Tab`, `= Group` (`=~` starts folded), `-` a groove, `#` a row of pictures (`#-` a low one),
//! `!` high buttons, `+` low buttons side by side, `*` a button that stays lit, `?` a box to tick,
//! `%` a number, `$` a list, `&` a part written in this program; any other line is a low row.
//! Names work as in `menus.txt`; `^Name` is the picture, and `>` adds rows behind the corner.
use crate::app::*;
use crate::kitdo::about;
use crate::menu::{To, by_name};
use crate::paint::Brush;
use crate::shelf::LeftTab;
use crate::tools::Unit;
use crate::ui::*;
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Painter, Popup, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, vec2};
use std::sync::OnceLock;

pub struct Bit {
    pub name: &'static str,
    pub to: To,
    /// A picture of `icons.rs`, or with a star one of this file or of the tool bar.
    pub pic: &'static str,
    pub key: &'static str,
    pub more: Vec<(&'static str, To)>,
}
pub enum Line {
    Head(&'static str, bool),
    Groove,
    Pics(Vec<Bit>, bool),
    High(Vec<Bit>),
    Pair(Vec<Bit>),
    Low(Bit),
    Lit(Bit),
    Tick(Bit),
    Num(&'static str, &'static str),
    List(&'static str, &'static str),
    Own(&'static str),
}

const MOVES: &str = "# Transform = | Move = > Element Move = > Soft Drag = | Rotate = | Scale = > Uniform Scale =";
const TRANSFORM: &str = "+ Mesh Cleanup... = | New Mesh =";
const HEAD: &str = "+ World : act Origin ^*world | Local : act Local ^*local
# New Group = ^*cross3 | New Camera = ^*camera | New Directional Light = > New Point Light = | New Mesh = ^Cube > Cube : new Cube > Sphere : new Sphere > Cylinder : new Cylinder > Cone : new Cone > Capsule : new Capsule > Toroid : new Toroid
+ Duplicate = ^Cube | Instance =";
const GAME: &str = "+ Export = Export OBJ... ^Save Texture... | Export As... = Export STL (3D print)... ^Save Texture...
-
Game Navigation
-";

fn to(s: &'static str) -> (&'static str, To) {
    // A test sees to it that every name is known.
    let find = |n: &str| by_name(n).map_or(To::Nothing, To::Cmd);
    if let Some(n) = s.strip_suffix(" =") {
        (n, find(n))
    } else if let Some((n, c)) = s.split_once(" = ") {
        (n, find(c))
    } else if let Some((n, w)) = s.split_once(" : ") {
        (n, To::Word(w))
    } else {
        (s, To::Nothing)
    }
}
fn bit(s: &'static str) -> Bit {
    let mut l = s.split(" > ");
    let first = l.next().unwrap().trim();
    let (first, key) = first.split_once(" | ").unwrap_or((first, ""));
    let (body, pic) = first.split_once(" ^").unwrap_or((first, ""));
    let (name, go) = to(body);
    Bit { name, to: go, pic, key, more: l.map(|x| to(x.trim())).collect() }
}
/// Every tab with its lines.
pub fn all() -> &'static [(&'static str, Vec<Line>)] {
    static ALL: OnceLock<Vec<(&'static str, Vec<Line>)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut out: Vec<(&str, Vec<Line>)> = vec![];
        for l in include_str!("kits.txt").lines().map(str::trim).filter(|l| !l.is_empty()) {
            if let Some(n) = l.strip_prefix("@ ") {
                out.push((n, vec![]));
                continue;
            }
            let on = &mut out.last_mut().unwrap().1;
            match l {
                "& transform" => on.extend([line(MOVES), line(TRANSFORM)]),
                "& moves" => on.push(line(MOVES)),
                "& head" => on.extend([MOVES].into_iter().chain(HEAD.lines()).map(line)),
                "& game" => on.extend(GAME.lines().map(line)),
                _ => on.push(line(l)),
            }
        }
        out
    })
}
fn line(l: &'static str) -> Line {
    let cells = |s: &'static str| s.split(" | ").map(bit).collect::<Vec<_>>();
    if l == "-" {
        return Line::Groove;
    }
    let (k, s) = l.split_once(' ').unwrap_or(("", l));
    let two = |s: &'static str| s.split_once(';').map_or((s, ""), |(a, b)| (a.trim(), b.trim()));
    match k {
        "=" => Line::Head(s, false),
        "=~" => Line::Head(s, true),
        "#" => Line::Pics(cells(s), false),
        "#-" => Line::Pics(cells(s), true),
        "!" => Line::High(cells(s)),
        "+" => Line::Pair(cells(s)),
        "*" => Line::Lit(bit(s)),
        "?" => Line::Tick(bit(s)),
        "%" => Line::Num(two(s).0, two(s).1),
        "$" => Line::List(two(s).0, two(s).1),
        "&" => Line::Own(s),
        _ => Line::Low(bit(l)),
    }
}
pub fn lines(t: LeftTab) -> Option<&'static [Line]> {
    let n = t.label();
    all().iter().find(|x| x.0 == n).map(|x| &x.1[..])
}
pub fn bits(l: &Line) -> &[Bit] {
    match l {
        Line::Pics(l, _) | Line::High(l) | Line::Pair(l) => l,
        Line::Low(b) | Line::Lit(b) | Line::Tick(b) => std::slice::from_ref(b),
        _ => &[],
    }
}
/// All commands of a tab, for the tests and for looking up keys.
pub fn commands(t: LeftTab) -> Vec<Cmd> {
    let mut out = vec![];
    for b in lines(t).unwrap_or_default().iter().flat_map(bits) {
        for t in [&b.to].into_iter().chain(b.more.iter().map(|m| &m.1)) {
            if let To::Cmd(c) = t {
                out.push(*c);
            }
        }
    }
    out
}

// ---------------------------------------------------------------- pictures

const PALE: Color32 = hex(0xd6d6d6);
const ORANGE: Color32 = hex(0xe8962c);
const GREEN: Color32 = hex(0x38b070);
/// Small drawings that only these toolboxes and the time bar need. False when there is none of this name.
pub fn art(p: &Painter, c: Pos2, name: &str, k: f32, dim: bool) -> bool {
    let tone = |c: Color32| if dim { crate::desk::FAINT.gamma_multiply(if c == PALE { 0.9 } else { 1.0 }) } else { c };
    let at = |x: f32, y: f32| c + vec2(x, y) * k;
    let pen = |w: f32, col: Color32| Stroke::new(w * k, tone(col));
    let line = |l: &[(f32, f32)], w: f32, col: Color32| {
        p.add(Shape::line(l.iter().map(|q| at(q.0, q.1)).collect(), pen(w, col)));
    };
    let fill = |l: &[(f32, f32)], col: Color32| {
        p.add(Shape::convex_polygon(l.iter().map(|q| at(q.0, q.1)).collect(), tone(col), Stroke::NONE));
    };
    let boxed = |x: f32, y: f32, w: f32, h: f32, col: Color32| {
        p.rect_stroke(Rect::from_center_size(at(x, y), vec2(w, h) * k), 0.0, pen(1.2, col), StrokeKind::Middle);
    };
    match name {
        "up" | "dn" | "lf" | "rt" => {
            let turn = |x: f32, y: f32| match name {
                "up" => (x, y),
                "dn" => (x, -y),
                "lf" => (y, x),
                _ => (-y, x),
            };
            let t = |l: &[(f32, f32)]| l.iter().map(|q| turn(q.0, q.1)).collect::<Vec<_>>();
            line(&t(&[(-9.0, -9.0), (9.0, -9.0)]), 1.6, ORANGE);
            fill(&t(&[(0.0, -5.0), (6.0, 2.0), (-6.0, 2.0)]), GREEN);
            fill(&t(&[(-2.4, 1.0), (2.4, 1.0), (2.4, 9.0), (-2.4, 9.0)]), GREEN);
        }
        "door0" | "door1" | "door2" | "door3" | "door4" | "door5" | "door6" => {
            let n = name.as_bytes()[4] - b'0';
            boxed(-4.5, 0.0, 7.0, 17.0, if n < 4 { ORANGE } else { PALE });
            boxed(4.5, 0.0, 7.0, 17.0, PALE);
            if n != 6 {
                fill(&[(-6.5, -3.0), (-2.5, 0.0), (-6.5, 3.0)], GREEN);
            }
            if !matches!(n, 1 | 4) {
                fill(&[(6.5, -3.0), (2.5, 0.0), (6.5, 3.0)], GREEN);
            }
        }
        "cross" | "cross2" => {
            let one = |x: f32, y: f32, s: f32, col| {
                for (a, b) in [(0.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (2.0, 0.0)] {
                    boxed(x + a * s, y + b * s, s, s, col);
                }
            };
            if name == "cross" {
                one(-1.5, 0.0, 4.5, ORANGE);
            } else {
                one(-4.0, 4.0, 3.2, PALE);
                one(3.0, -4.0, 3.2, hex(0x58b8e8));
            }
        }
        "sheet" => {
            p.rect_filled(Rect::from_center_size(c, vec2(15.0, 15.0) * k), 0.0, tone(hex(0xb89a78)));
            boxed(0.0, 0.0, 15.0, 15.0, PALE);
        }
        "frame" => {
            boxed(0.0, 0.0, 14.0, 14.0, ORANGE);
            for (x, y) in [(-7.0, -7.0), (7.0, -7.0), (-7.0, 7.0), (7.0, 7.0)] {
                fill(&[(x - 2.0, y - 2.0), (x + 2.0, y - 2.0), (x + 2.0, y + 2.0), (x - 2.0, y + 2.0)], ORANGE);
            }
        }
        "half2" => {
            p.rect_filled(Rect::from_center_size(at(-4.0, 0.0), vec2(8.0, 12.0) * k), 0.0, tone(hex(0xb0b0b0)));
            boxed(0.0, 0.0, 16.0, 12.0, PALE);
        }
        "net0" | "net1" | "net2" => {
            let col = hex(0xb89a78);
            let (w, h) = if name == "net0" { (9.0, 9.0) } else { (11.0, 6.0) };
            let oval = |rx: f32, ry: f32, y: f32| {
                p.add(Shape::ellipse_stroke(at(0.0, y), vec2(rx, ry) * k, pen(1.2, col)));
            };
            oval(w, h, 0.0);
            if name == "net0" {
                oval(4.0, h, 0.0);
                line(&[(-9.0, 0.0), (9.0, 0.0)], 1.2, col);
                line(&[(-7.6, -5.0), (7.6, -5.0)], 1.2, col);
                line(&[(-7.6, 5.0), (7.6, 5.0)], 1.2, col);
            } else {
                oval(w, h * 0.45, if name == "net1" { -1.0 } else { -3.0 });
                line(&[(-4.0, -5.0), (-4.0, 5.0)], 1.2, col);
                line(&[(4.0, -5.0), (4.0, 5.0)], 1.2, col);
            }
        }
        "dot" => {
            p.circle_filled(c, 5.0 * k, tone(hex(0x50c878)));
            p.circle_stroke(c, 7.5 * k, pen(1.4, PALE));
        }
        "ball" | "blue" => {
            let col = if name == "ball" { hex(0xb8b8a0) } else { hex(0x2030d8) };
            p.circle_filled(c, 8.0 * k, tone(col));
            p.circle_filled(at(-2.5, -3.0), 2.4 * k, Color32::from_white_alpha(if dim { 20 } else { 90 }));
        }
        "burst" => {
            for i in 0..8 {
                let d = egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([c + d * 2.0 * k, c + d * 8.0 * k], pen(1.4, GREEN));
                p.circle_filled(c + d * 11.0 * k, 1.2 * k, tone(PALE));
            }
        }
        "grass" | "fur" | "longhair" | "feather" => {
            let n = if name == "feather" { 3 } else { 7 };
            for i in 0..n {
                let x = -9.0 + 18.0 * i as f32 / (n - 1) as f32;
                let (h, d) = match name {
                    "grass" => ([12.0, 16.0, 11.0, 17.0, 13.0, 15.0, 10.0][i], [-3.0, 1.0, -1.0, 2.0, 4.0, -2.0, 3.0][i]),
                    "fur" => (7.0, 3.5),
                    "longhair" => (17.0, 2.0),
                    _ => (16.0, 3.0),
                };
                let col = if name == "grass" { hex(0x58b848) } else if name == "feather" { PALE } else { hex(0xc89a68) };
                line(&[(x, 9.0), (x + d * 0.3, 9.0 - h * 0.6), (x + d, 9.0 - h)], if name == "feather" { 4.0 } else { 1.6 }, col);
                if name == "feather" {
                    line(&[(x, 9.0), (x + d * 0.3, 9.0 - h * 0.6), (x + d, 9.0 - h)], 0.9, hex(0x404040));
                }
            }
            line(&[(-11.0, 10.0), (11.0, 10.0)], 1.6, hex(0xa0a8b0));
        }
        "noise" => {
            for i in 0..18 {
                let a = i as f32 * 2.4;
                p.circle_filled(c + egui::Vec2::angled(a) * (i as f32).sqrt() * 2.4 * k, 1.1 * k, tone(PALE));
            }
        }
        "soft" => {
            for i in 0..6 {
                p.circle_filled(c, (8.0 - i as f32 * 1.3) * k, Color32::from_white_alpha(if dim { 12 } else { 36 }));
            }
        }
        "hard" => {
            p.circle_filled(c, 6.5 * k, if dim { tone(PALE) } else { Color32::WHITE });
        }
        "stamp" => {
            p.circle_filled(at(0.0, -5.0), 3.5 * k, tone(PALE));
            fill(&[(-1.5, -4.0), (1.5, -4.0), (3.0, 3.0), (-3.0, 3.0)], PALE);
            fill(&[(-8.0, 3.0), (8.0, 3.0), (8.0, 7.0), (-8.0, 7.0)], PALE);
        }
        "world" | "local" | "cross3" => {
            let l: [(f32, f32, Color32); 3] = match name {
                "world" => [(0.0, -7.0, hex(0x62d058)), (-5.5, 4.5, hex(0x5a86f0)), (6.5, 3.0, hex(0xf05858))],
                "local" => [(3.0, -7.0, hex(0x62d058)), (-7.0, 0.0, hex(0x5a86f0)), (4.5, 6.0, hex(0xf05858))],
                _ => [(0.0, -11.0, hex(0xb8f0b0)), (-10.0, 6.0, hex(0xb0c0f0)), (10.0, 6.0, hex(0xf0a0a0))],
            };
            for (x, y, col) in l {
                line(&[(0.0, 0.0), (x, y)], 2.0, col);
                if name == "cross3" {
                    line(&[(0.0, 0.0), (-x, -y)], 2.0, col);
                }
            }
        }
        // ---- the time bar
        "first" | "prev" | "next1" | "last" | "play" | "stop" => {
            let col = hex(0xc4d8ea);
            let back = matches!(name, "first" | "prev");
            let s = if back { -1.0 } else { 1.0 };
            if name == "stop" {
                fill(&[(-5.0, -5.0), (5.0, -5.0), (5.0, 5.0), (-5.0, 5.0)], col);
                return true;
            }
            let x = if name == "play" { 0.0 } else { -1.5 * s };
            fill(&[(x - 5.0 * s, -6.5), (x + 6.0 * s, 0.0), (x - 5.0 * s, 6.5)], col);
            match name {
                "first" | "last" => line(&[(6.5 * s, -7.0), (6.5 * s, 7.0)], 1.8, PALE),
                "prev" | "next1" => line(&[(-8.5 * s, -7.0), (-8.5 * s, 7.0)], 1.8, PALE),
                _ => {}
            }
        }
        "kfirst" | "kprev" | "knext" | "klast" => {
            let s = if name.ends_with('t') && !name.contains("fir") { -1.0 } else { 1.0 };
            line(&[(-7.0 * s, -6.0), (-7.0 * s, 6.0), (7.0 * s, 6.0), (1.0 * s, 0.0), (7.0 * s, -6.0), (-7.0 * s, -6.0)], 1.4, PALE);
            fill(&[(-5.0 * s, -4.0), (1.0 * s, 0.0), (-5.0 * s, 4.0)], hex(0x9ab09a));
            if matches!(name, "kfirst" | "klast") {
                line(&[(9.5 * s, -7.0), (9.5 * s, 7.0)], 1.4, PALE);
            }
        }
        "rec" => {
            p.circle_filled(c, 5.5 * k, tone(hex(0xdca8a4)));
        }
        "curvekey" | "setkey" => {
            line(&[(-8.0, 2.0), (-5.0, -5.0), (-1.0, 3.0), (3.0, -3.0), (7.0, -5.0)], 1.6, hex(0xc8c078));
            p.circle_filled(at(4.5, 4.0), 3.6 * k, tone(hex(0xdca8a4)));
            if name == "setkey" {
                line(&[(-9.0, -8.0), (-9.0, 8.0)], 1.4, PALE);
                line(&[(9.0, -8.0), (9.0, 1.0)], 1.4, PALE);
            }
        }
        "keyin" | "keyout" => {
            line(&[(-11.0, 2.0), (11.0, 2.0)], 1.4, PALE);
            boxed(-7.0, 2.0, 4.0, 6.0, PALE);
            boxed(7.0, 2.0, 4.0, 6.0, PALE);
            if name == "keyin" {
                line(&[(0.0, -7.0), (0.0, 9.0)], 2.0, GREEN);
                line(&[(-3.5, -4.5), (0.0, -8.0), (3.5, -4.5)], 1.6, PALE);
            } else {
                fill(&[(-2.5, -3.0), (2.5, -3.0), (2.5, 7.0), (-2.5, 7.0)], GREEN);
            }
        }
        "clapper" => {
            fill(&[(-8.0, -1.0), (8.0, -1.0), (8.0, 7.0), (-8.0, 7.0)], PALE);
            line(&[(-8.0, -3.0), (7.0, -7.0)], 3.0, PALE);
            line(&[(-3.0, 1.0), (-3.0, 6.0)], 1.2, hex(0x303030));
            line(&[(3.0, 1.0), (3.0, 6.0)], 1.2, hex(0x303030));
        }
        "note" => {
            line(&[(-4.0, 6.0), (-4.0, -7.0), (6.0, -8.0), (6.0, 4.0)], 2.0, hex(0xa8c4e8));
            p.circle_filled(at(-6.0, 6.0), 3.0 * k, tone(hex(0xa8c4e8)));
            p.circle_filled(at(4.0, 4.0), 3.0 * k, tone(hex(0xa8c4e8)));
        }
        "graph" => {
            boxed(0.0, 0.0, 19.0, 15.0, PALE);
            line(&[(-8.0, 5.0), (-3.0, -4.0), (3.0, 4.0), (8.0, -5.0)], 1.6, hex(0xe06060));
            line(&[(-8.0, -5.0), (0.0, 3.0), (8.0, 4.0)], 1.6, GREEN);
        }
        "film" => {
            p.rect_filled(Rect::from_center_size(c, vec2(18.0, 14.0) * k), 0.0, tone(hex(0x6a9a80)));
            for i in 0..5 {
                let x = -7.0 + 3.5 * i as f32;
                for y in [-5.5, 5.5] {
                    p.rect_filled(Rect::from_center_size(at(x, y), vec2(1.6, 1.6) * k), 0.0, hex(0x303030));
                }
            }
            fill(&[(2.0, 0.0), (9.0, 4.0), (2.0, 8.0)], hex(0xc4d8ea));
        }
        "sheets" => {
            boxed(-3.0, 3.0, 11.0, 8.0, PALE);
            boxed(3.0, -3.0, 11.0, 8.0, PALE);
        }
        "barlow" | "barside" => {
            p.rect_filled(Rect::from_center_size(c, vec2(20.0, 14.0) * k), 0.0, tone(hex(0x6a9a80)));
            boxed(0.0, 0.0, 20.0, 14.0, PALE);
            if name == "barlow" {
                p.rect_filled(Rect::from_center_size(at(0.0, 4.5), vec2(18.0, 4.0) * k), 0.0, tone(hex(0xa0a8b0)));
            } else {
                p.rect_filled(Rect::from_center_size(at(7.0, 0.0), vec2(5.0, 12.0) * k), 0.0, tone(hex(0xa0a8b0)));
            }
        }
        "tree" => {
            for (x, y) in [(0.0, -9.0), (0.0, -4.0), (-7.0, 1.0), (0.0, 1.0), (7.0, 1.0), (-7.0, 6.0), (0.0, 6.0), (7.0, 6.0), (-7.0, 11.0), (0.0, 11.0), (7.0, 11.0)] {
                p.rect_filled(Rect::from_center_size(at(x, y), vec2(3.6, 3.6) * k), 0.0, if (x, y) == (-7.0, 6.0) { tone(hex(0xe8c840)) } else { tone(Color32::WHITE) });
            }
        }
        "bones" => {
            line(&[(-9.0, -8.0), (9.0, -8.0)], 3.0, hex(0xa0a8b0));
            line(&[(0.0, -8.0), (0.0, 7.0)], 3.0, hex(0xa0a8b0));
            for (x, y) in [(-9.0, -8.0), (9.0, -8.0), (0.0, -8.0)] {
                p.circle_filled(at(x, y), 3.2 * k, tone(PALE));
            }
            p.circle_filled(at(0.0, 8.0), 3.2 * k, tone(hex(0xdca8a4)));
        }
        "ex" => {
            line(&[(-5.5, -5.5), (5.5, 5.5)], 4.0, hex(0xe0a8a0));
            line(&[(-5.5, 5.5), (5.5, -5.5)], 4.0, hex(0xe0a8a0));
        }
        "drop" => {
            fill(&[(-3.0, -7.0), (3.0, -7.0), (3.0, 1.0), (-3.0, 1.0)], hex(0xa8c8a8));
            fill(&[(-7.0, 0.0), (7.0, 0.0), (0.0, 7.5)], hex(0xa8c8a8));
        }
        "pair" => {
            p.circle_filled(at(-2.0, -2.0), 6.0 * k, tone(hex(0x8ac89a)));
            p.circle_stroke(at(3.0, 3.0), 5.5 * k, pen(1.3, PALE));
        }
        "set" | "pose" => {
            line(&[(-5.0, -8.0), (-9.0, -8.0), (-9.0, 8.0), (-5.0, 8.0)], 1.4, PALE);
            line(&[(3.0, -8.0), (7.0, -8.0), (7.0, 0.0)], 1.4, PALE);
            if name == "set" {
                line(&[(-5.0, 1.0), (-2.0, -4.0), (1.0, 2.0), (4.0, -3.0)], 1.5, GREEN);
            } else {
                p.circle_filled(at(-1.0, -5.0), 2.2 * k, tone(GREEN));
                line(&[(-1.0, -3.0), (-1.0, 2.0), (-4.0, 7.0)], 1.6, GREEN);
                line(&[(-1.0, 2.0), (2.0, 7.0)], 1.6, GREEN);
                line(&[(-5.0, -1.0), (3.0, -2.0)], 1.6, GREEN);
            }
            for y in [4.0, 7.0, 10.0] {
                line(&[(4.0, y), (10.0, y)], 1.4, PALE);
            }
        }
        "save3" => {
            fill(&[(-8.0, -3.0), (0.0, -8.0), (8.0, -3.0), (8.0, 5.0), (0.0, 10.0), (-8.0, 5.0)], GREEN);
            fill(&[(-8.0, -3.0), (0.0, -8.0), (8.0, -3.0), (0.0, 1.0)], hex(0x80d8a0));
        }
        "clockup" | "clockdown" => {
            p.circle_stroke(c, 8.0 * k, pen(1.6, PALE));
            let s = if name == "clockup" { -1.0 } else { 1.0 };
            line(&[(0.0, -6.0 * s), (0.0, 5.0 * s)], 1.8, if s < 0.0 { hex(0xdca8a4) } else { GREEN });
            line(&[(-3.0, 2.0 * s), (0.0, 6.0 * s), (3.0, 2.0 * s)], 1.8, if s < 0.0 { hex(0xdca8a4) } else { GREEN });
        }
        "movekey" | "turnkey" | "sizekey" => {
            match name {
                "movekey" => line(&[(-9.0, 2.0), (2.0, -5.0), (-2.0, -7.0), (2.0, -5.0), (0.0, -1.0)], 2.0, PALE),
                "turnkey" => {
                    let l: Vec<(f32, f32)> = (0..=10).map(|i| 0.9 + i as f32 * 0.48).map(|a| (a.cos() * 7.0 - 1.0, a.sin() * 7.0 - 1.0)).collect();
                    line(&l, 2.0, PALE);
                }
                _ => {
                    boxed(-3.0, -3.0, 9.0, 9.0, PALE);
                    boxed(-5.0, -5.0, 5.0, 5.0, PALE);
                }
            }
            p.circle_filled(at(5.0, 5.0), 3.8 * k, tone(hex(0xdca8a4)));
        }
        "funnel2" => {
            line(&[(-4.0, -7.0), (-8.0, -7.0), (-8.0, 7.0), (-4.0, 7.0)], 1.4, PALE);
            fill(&[(-3.0, -1.0), (9.0, -1.0), (3.0, 6.0)], GREEN);
            fill(&[(1.5, 4.0), (4.5, 4.0), (4.5, 10.0), (1.5, 10.0)], GREEN);
        }
        "parent" => {
            for (x, y, col) in [(-7.0, -6.0, PALE), (7.0, -4.0, PALE), (0.0, 6.0, hex(0xe8c840))] {
                line(&[(0.0, 0.0), (x, y)], 1.4, hex(0x8ab0d8));
                p.circle_filled(at(x, y), 3.4 * k, tone(col));
            }
        }
        "way" => {
            line(&[(-9.0, 8.0), (-6.0, -2.0), (0.0, -6.0), (6.0, -2.0), (9.0, 8.0)], 1.6, GREEN);
            line(&[(-10.0, -6.0), (10.0, -6.0)], 1.2, hex(0x8ab0d8));
            for x in [-10.0, 0.0, 10.0] {
                p.circle_filled(at(x, -6.0), 2.2 * k, tone(hex(0x8ab0d8)));
            }
        }
        "timetool" => {
            p.circle(at(0.0, -2.0), 9.0 * k, tone(hex(0x8a8a8a)), pen(1.8, hex(0x202020)));
            line(&[(-4.5, -5.5), (0.0, -2.0), (6.0, -7.0)], 1.8, hex(0x202020));
            for s in [-1.0, 1.0] {
                fill(&[(s * 11.0, 8.0), (s * 6.0, 4.0), (s * 6.0, 12.0)], hex(0x202020));
                line(&[(s * 1.5, 8.0), (s * 7.0, 8.0)], 2.4, hex(0x202020));
            }
        }
        "posetool" => {
            p.add(Shape::convex_polygon([(-9.0, -8.0), (9.0, -8.0), (8.0, 4.0), (0.0, 9.0), (-8.0, 4.0)].map(|q| at(q.0, q.1)).to_vec(), tone(hex(0x78a8e0)), Stroke::NONE));
            p.circle_filled(at(0.0, 1.0), 6.0 * k, tone(hex(0xe06070)));
            for s in [-1.0, 1.0] {
                fill(&[(s * 11.0, 1.0), (s * 6.0, -4.0), (s * 6.0, 6.0)], Color32::WHITE);
                line(&[(s * 1.5, 1.0), (s * 7.0, 1.0)], 2.4, Color32::WHITE);
            }
        }
        "keyset" | "keyone" => {
            line(&[(-5.0, -8.0), (-9.0, -8.0), (-9.0, 8.0), (-5.0, 8.0)], 1.4, PALE);
            p.rect_filled(Rect::from_center_size(at(0.0, -2.0), vec2(7.0, 7.0) * k), 0.0, tone(PALE));
            if name == "keyone" {
                p.circle_filled(at(5.0, 5.0), 3.8 * k, tone(hex(0xdca8a4)));
            } else {
                for y in [4.0, 7.0, 10.0] {
                    line(&[(4.0, y), (10.0, y)], 1.4, PALE);
                }
            }
        }
        "run" | "setpose" => {
            p.circle_filled(at(1.0, -8.0), 2.2 * k, tone(GREEN));
            for l in [&[(0.0, -5.0), (-2.0, 1.0), (3.0, 4.0), (1.0, 10.0)][..], &[(-2.0, 1.0), (-4.0, 6.0), (-9.0, 7.0)], &[(-7.0, 0.0), (-5.0, -4.0), (0.0, -5.0), (4.0, -1.0)]] {
                line(l, 1.6, GREEN);
            }
            if name == "run" {
                for y in [4.0, 7.0, 10.0] {
                    line(&[(5.0, y), (11.0, y)], 1.4, PALE);
                }
            } else {
                line(&[(8.0, 0.0), (8.0, 8.0)], 1.8, PALE);
                line(&[(5.0, 5.0), (8.0, 9.0), (11.0, 5.0)], 1.8, PALE);
            }
        }
        "autoadd" => {
            let l: Vec<(f32, f32)> = (0..=14).map(|i| 0.5 + i as f32 * 0.38).map(|a| (a.cos() * 7.5, a.sin() * 7.5)).collect();
            line(&l, 2.0, GREEN);
            line(&[(-3.0, 0.0), (3.0, 0.0)], 2.0, GREEN);
            line(&[(0.0, -3.0), (0.0, 3.0)], 2.0, GREEN);
        }
        "ring" => {
            p.circle_stroke(c, 5.4 * k, pen(1.4, hex(0xb0b0b0)));
        }
        _ => return false,
    }
    true
}
/// Draws the picture of a button into the middle of `r`.
pub fn picture(p: &Painter, r: Rect, size: f32, name: &str, dim: bool) {
    match name.strip_prefix('*') {
        Some(n) => {
            if !art(p, r.center(), n, size / 26.0, dim) {
                crate::desk::glyph(p, r.center(), n, if dim { crate::desk::FAINT } else { TEXT }, size / 18.0);
            }
        }
        None if dim => crate::icons::show_dim(p, r, size, name),
        None => crate::icons::show(p, r, size, name),
    }
}
impl Bit {
    /// The picture that belongs to this button, or nothing.
    pub fn art(&self) -> String {
        if self.pic == "-" {
            return String::new();
        }
        if !self.pic.is_empty() {
            return self.pic.into();
        }
        let n = if let To::Cmd(c) = &self.to { c.label() } else { return String::new() };
        let n = crate::icons::stand_in(&n);
        if crate::icons::has(n) { n.into() } else { String::new() }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Face {
    Picture,
    Both,
    Word,
}

// ---------------------------------------------------------------- drawing a tab

impl App {
    /// Draws one of the tabs that `kits.txt` describes.
    pub fn kit_tab(&mut self, ui: &mut Ui, l: &'static [Line]) {
        let mut shut = false;
        let mut i = 0;
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.add_space(3.0);
        while i < l.len() {
            let n = i;
            i += 1;
            if let Line::Head(t, folded) = &l[n] {
                shut = !section_from(ui, t, *folded);
                continue;
            }
            if shut {
                continue;
            }
            match &l[n] {
                Line::Groove => groove(ui),
                Line::Pics(b, low) => self.strip_of(ui, &[b], if *low { 23.0 } else { 35.0 }, Face::Picture),
                Line::High(b) if b.len() > 1 => self.strip_of(ui, &[b], 34.0, Face::Both),
                Line::High(_) | Line::Low(_) => {
                    // Rows of one kind that follow each other form a block.
                    let high = matches!(l[n], Line::High(_));
                    while l.get(i).is_some_and(|x| matches!(x, Line::High(b) if high && b.len() == 1) || !high && matches!(x, Line::Low(_))) {
                        i += 1;
                    }
                    let rows: Vec<&[Bit]> = l[n..i].iter().map(bits).collect();
                    self.strip_of(ui, &rows, if high { 34.0 } else { 22.0 }, Face::Both);
                }
                Line::Pair(b) => self.strip_of(ui, &[b], 23.0, if b.iter().all(|b| b.art().is_empty()) { Face::Word } else { Face::Both }),
                Line::Lit(b) => self.strip_of(ui, &[std::slice::from_ref(b)], 19.0, Face::Word),
                Line::Tick(b) => {
                    let can = !matches!(b.to, To::Nothing);
                    let mut on = if let To::Word(w) = b.to { self.kit_on(w) } else { false };
                    // Long names start at the left edge, short ones stand in the column of the fields.
                    let long = b.name.len() > 15 || b.name == "Live Deformers";
                    let mut tick = |ui: &mut Ui| ui.add_enabled_ui(can, |ui| crate::props::tickbox(ui, &mut on, b.name)).inner;
                    let r = if long { tick(ui) } else { row(ui, "", |ui, _| tick(ui)) };
                    let r = if can { r } else { r.on_disabled_hover_text(crate::forms::NOT_YET) };
                    if r.changed() {
                        self.kit_go(&b.to);
                    }
                }
                Line::Num(t, v) => dead_field(ui, t, v, false),
                Line::List(t, v) => dead_field(ui, t, v, true),
                Line::Own(w) => self.kit_own(ui, w),
                Line::Head(..) => {}
            }
        }
    }
    /// Rows of buttons that share one frame.
    fn strip_of(&mut self, ui: &mut Ui, rows: &[&'static [Bit]], h: f32, face: Face) {
        let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), h * rows.len() as f32), Sense::hover());
        let id = ui.next_auto_id();
        ui.skip_ahead_auto_ids(1);
        ui.painter().rect_filled(all, 5.0, BUTTON);
        for (y, row) in rows.iter().enumerate() {
            let w = all.width() / row.len() as f32;
            for (x, b) in row.iter().enumerate() {
                let r = Rect::from_min_size(all.min + vec2(x as f32 * w, y as f32 * h), vec2(w, h));
                let (left, right, top, low) = (x == 0, x + 1 == row.len(), y == 0, y + 1 == rows.len());
                let k = |a: bool, b: bool| if a && b { 5 } else { 0 };
                let round = CornerRadius { nw: k(left, top), ne: k(right, top), sw: k(left, low), se: k(right, low) };
                self.kit_button(ui, r, id.with((y, x)), b, face, round, (x > 0, y > 0));
            }
        }
        ui.painter().rect_stroke(all, 5.0, Stroke::new(1.0, hex(0x303030)), StrokeKind::Inside);
    }
    #[allow(clippy::too_many_arguments)]
    fn kit_button(&mut self, ui: &mut Ui, r: Rect, id: egui::Id, b: &'static Bit, face: Face, round: CornerRadius, lines: (bool, bool)) {
        let (can, dim, on) = match &b.to {
            To::Cmd(c) => (true, !self.usable(*c), self.on(*c)),
            To::Word(w) => (true, !self.kit_can(w), self.kit_on(w)),
            _ => (false, true, false),
        };
        let resp = ui.interact(r, id, Sense::click());
        let lit = on || can && resp.is_pointer_button_down_on();
        let p = ui.painter_at(r);
        let fill = if lit { PRESS } else if can && resp.hovered() { HOVER } else { BUTTON };
        if fill != BUTTON {
            p.rect_filled(r, round, fill);
        }
        let seam = Stroke::new(1.0, hex(0x484848));
        if lines.0 {
            p.vline(r.left(), r.y_range().shrink(1.0), seam);
        }
        if lines.1 {
            p.hline(r.x_range(), r.top(), seam);
        }
        let ink = if lit { Color32::BLACK } else if !can { hex(0x7c7c7c) } else if dim { hex(0x8a8a8a) } else if resp.hovered() { Color32::WHITE } else { hex(0xe0e0e0) };
        let name = b.art();
        let h = r.height();
        if face == Face::Picture {
            picture(&p, r, (h - 5.0).min(r.width() - 4.0), &name, dim);
        } else {
            let high = h > 30.0;
            let pic = !name.is_empty() && face == Face::Both;
            let side = if high { 29.0 } else { 18.0 };
            if pic {
                picture(&p, Rect::from_min_size(r.min + vec2(3.0, 0.0), vec2(side, h)), side, &name, dim);
            }
            let left = r.left() + if pic { side + 6.0 } else { 5.0 };
            let mid = !pic && (face == Face::Word || high);
            let mut size = 11.5;
            let mut g = p.layout_no_wrap(b.name.into(), FontId::proportional(size), ink);
            while g.size().x > r.right() - 3.0 - left && size > 8.5 {
                size -= 0.5;
                g = p.layout_no_wrap(b.name.into(), FontId::proportional(size), ink);
            }
            let x = if mid { r.center().x - g.size().x * 0.5 } else if pic { left } else { r.left() + 23.0_f32.min((r.width() - g.size().x).max(6.0) * 0.5) };
            p.galley(Pos2::new(x, r.center().y - g.size().y * 0.5), g, ink);
            let key = if let To::Cmd(c) = &b.to { c.key().replace('+', "-") } else { crate::ui::key_names(b.key) };
            if r.width() > 180.0 {
                p.text(Pos2::new(r.right() - 5.0, r.center().y), Align2::RIGHT_CENTER, key, FontId::proportional(11.5), if lit { Color32::BLACK } else { hex(0x8a8a8a) });
            }
        }
        if !b.more.is_empty() {
            crate::desk::corner(&p, r);
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, can, b.name));
        let mut go: Option<&'static To> = None;
        if !b.more.is_empty() {
            let mut list = |ui: &mut Ui| {
                ui.set_min_width(150.0);
                for (n, t) in &b.more {
                    if ui.button(*n).clicked() {
                        go = Some(t);
                        ui.close();
                    }
                }
            };
            resp.context_menu(&mut list);
            if matches!(b.to, To::Word("nop")) {
                Popup::menu(&resp).show(&mut list);
            }
        }
        let resp = resp.on_hover_ui(|ui| {
            ui.label(RichText::new(b.name).strong());
            let t = match &b.to {
                To::Nothing => crate::forms::NOT_YET.into(),
                To::Cmd(c) => c.about(),
                To::Word(w) => crate::ui::key_names(about(w)),
                _ => String::new(),
            };
            if !t.is_empty() {
                ui.label(t);
            }
            if !b.more.is_empty() {
                ui.label("Right-click for more of this kind");
            }
        });
        if can && resp.clicked() {
            go = Some(&b.to);
        }
        if let Some(t) = go {
            self.kit_go(t);
        }
    }
    fn kit_go(&mut self, t: &To) {
        match t {
            To::Cmd(c) => self.press(*c),
            To::Word(w) => {
                self.kit_do(w);
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ parts with a form of their own
    fn kit_own(&mut self, ui: &mut Ui, w: &str) {
        match w {
            "shading" => {
                let now = self.views[1].style;
                let name = if now == crate::view::Style::Solid { "Default" } else { now.label() };
                egui::ComboBox::from_id_salt("shading").width(ui.available_width()).selected_text(name).show_ui(ui, |ui| {
                    for (s, n) in crate::view::Style::ALL {
                        if ui.selectable_label(now == s, n).clicked() {
                            self.views.iter_mut().for_each(|v| v.style = s);
                        }
                    }
                });
                dead_field(ui, "Polygon Opa...", "0.0 %", false);
            }
            "poses" => self.poses(ui),
            "links" => self.links(ui),
            "kernels" => self.kernels(ui),
            "lift" => {
                let mut on = self.constrain;
                if crate::props::tickbox(ui, &mut on, "Stay on Other Meshes").changed() {
                    self.run(Cmd::X(crate::cmds::Ext::Constrain));
                }
                num_row(ui, "Offset", &mut self.lift, Unit::Dist, -1e3, 1e3);
            }
            "uvcenter" => {
                num_row(ui, "Center", &mut self.flat.middle, Unit::Num, -1e3, 1e3);
                row(ui, "Projection Axis", |ui, _| {
                    for (i, n) in ["X", "Y", "Z"].iter().enumerate() {
                        ui.selectable_value(&mut self.uv_axis, i, *n).on_hover_text("The axis the projections look along");
                    }
                });
            }
            "tips" | "tips2" => self.tips(ui, if w == "tips" { 6 } else { 2 }),
            "maps" => {
                let l: Vec<String> = self.scene.mesh().map(|m| crate::wool::plain_maps(m)).unwrap_or_default();
                let now = if l.contains(&self.paint.map) { self.paint.map.clone() } else { "(none)".into() };
                egui::ComboBox::from_id_salt("maps").width(ui.available_width()).selected_text(now).show_ui(ui, |ui| {
                    for n in l {
                        if ui.selectable_label(self.paint.map == n, &n).clicked() {
                            self.paint.map = n;
                        }
                    }
                });
                let mut on = self.paint.brush == Some(Brush::Weight);
                ui.horizontal(|ui| {
                    if crate::props::tickbox(ui, &mut on, "Show Weights").changed() {
                        self.kit_do("b Weight");
                    }
                    ui.add_enabled(false, egui::Checkbox::new(&mut false, "Show Values")).on_disabled_hover_text(crate::forms::NOT_YET);
                });
            }
            "rename" => self.rename_form(ui),
            "comb" | "lift2" | "guidecolor" => self.comb_form(ui, if w == "lift2" { "lift" } else { w }),
            "bench" => self.bench(ui),
            _ => {}
        }
    }
    /// The shapes of the brush.
    fn tips(&mut self, ui: &mut Ui, n: usize) {
        const L: [(&str, &str); 6] = [("Soft Tip", "*soft"), ("Hard Tip", "*hard"), ("Procedural Tip", "*noise"), ("Image Tip", "*star"), ("Stamp Tip", "*stamp"), ("Text Tip", "*text")];
        let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), 23.0), Sense::hover());
        let id = ui.next_auto_id();
        ui.skip_ahead_auto_ids(1);
        let p = ui.painter().clone();
        p.rect_filled(all, 5.0, BUTTON);
        let wide = all.width() / n as f32;
        for (i, (name, pic)) in L.into_iter().take(n).enumerate() {
            let r = Rect::from_min_size(all.min + vec2(i as f32 * wide, 0.0), vec2(wide, 23.0));
            let resp = ui.interact(r, id.with(i), Sense::click());
            let on = i == 0 && self.paint.hard < 0.5 || i == 1 && self.paint.hard >= 0.5;
            if on && self.painting() {
                p.rect_filled(r.shrink(1.0), 3.0, hex(0x7a7a7a));
            }
            if i > 0 {
                p.vline(r.left(), r.y_range().shrink(1.0), Stroke::new(1.0, hex(0x484848)));
            }
            picture(&p, r, 20.0, pic, i > 1);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, i < 2, name));
            if resp.on_hover_text(if i < 2 { name } else { crate::forms::NOT_YET }).clicked() && i < 2 {
                self.paint.hard = if i == 0 { 0.0 } else { 0.95 };
            }
        }
        p.rect_stroke(all, 5.0, Stroke::new(1.0, hex(0x303030)), StrokeKind::Inside);
    }
    /// Names of many items at once.
    fn rename_form(&mut self, ui: &mut Ui) {
        let mut f = std::mem::take(&mut self.desk.names);
        let can = !self.scene.sel.is_empty();
        use crate::props::{int_row, line, push, text_in};
        let text = |ui: &mut Ui, label: &'static str, id: &str, t: &mut String| {
            let (r, _) = line(ui, label, 18.0, false);
            text_in(ui, r, id, t);
        };
        let button = |ui: &mut Ui, n: &str| push(ui, n, can);
        let mut how = None;
        if section(ui, "Rename Palette") {
            text(ui, "Rename To", "to", &mut f.to);
            if button(ui, "Rename") && !f.to.trim().is_empty() {
                how = Some(0);
            }
            groove(ui);
            text(ui, "Search For", "find", &mut f.find);
            text(ui, "Replace With", "with", &mut f.with);
            row(ui, "", |ui, _| crate::props::tickbox(ui, &mut f.any_case, "Ignore Case"));
            if button(ui, "Replace") && !f.find.is_empty() {
                how = Some(1);
            }
            groove(ui);
            text(ui, "Separator", "sep", &mut f.sep);
            int_row(ui, "Start Number", &mut f.start, 0, 1_000_000);
            int_row(ui, "Number Length", &mut f.digits, 1, 12);
            if button(ui, "Add Numeric Suffix") {
                how = Some(2);
            }
            groove(ui);
            text(ui, "String", "add", &mut f.add);
            text(ui, "Separator", "sep2", &mut f.sep2);
            if button(ui, "Add Prefix") && !f.add.is_empty() {
                how = Some(3);
            }
            if button(ui, "Add Suffix") && !f.add.is_empty() {
                how = Some(4);
            }
            groove(ui);
            int_row(ui, "Count", &mut f.count, 1, 100);
            if button(ui, "Remove from Start") {
                how = Some(5);
            }
            if button(ui, "Remove from End") {
                how = Some(6);
            }
        }
        section_from(ui, "Utilities", true);
        if let Some(h) = how {
            self.rename_all(&f, h);
        }
        self.desk.names = f;
    }
    /// A toolbox the person fills: commands by their name.
    fn bench(&mut self, ui: &mut Ui) {
        let (edit, mut find) = (self.desk.bench_open, std::mem::take(&mut self.desk.bench_find));
        if chip(ui, "Edit Workbench", edit, vec2(ui.available_width(), 23.0)).on_hover_text("Choose which commands stand here").clicked() {
            self.desk.bench_open = !edit;
        }
        let (mut go, mut gone) = (None, None);
        for (k, c) in self.desk.bench.clone().into_iter().enumerate() {
            ui.horizontal(|ui| {
                let w = ui.available_width() - if edit { 26.0 } else { 0.0 };
                if chip(ui, &c.label(), self.on(c), vec2(w, 22.0)).on_hover_text(c.about()).clicked() {
                    go = Some(c);
                }
                if edit && chip(ui, "x", false, vec2(20.0, 22.0)).on_hover_text("Take it away").clicked() {
                    gone = Some(k);
                }
            });
        }
        if let Some(k) = gone {
            self.desk.bench.remove(k);
        }
        if edit {
            row(ui, "Add", |ui, w| field(ui, w, |ui| ui.add_sized([w, 19.0], egui::TextEdit::singleline(&mut find).hint_text("name of a command"))));
            if !find.trim().is_empty() {
                let t = find.trim().to_lowercase();
                for c in Cmd::all().into_iter().filter(|c| c.label().to_lowercase().contains(&t)).take(12) {
                    if !self.desk.bench.contains(&c) && ui.button(c.label()).clicked() {
                        self.desk.bench.push(c);
                    }
                }
            }
        }
        self.desk.bench_find = find;
        if let Some(c) = go {
            self.press(c);
        }
    }
}

pub fn groove(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, hex(0x303030)));
    ui.painter().hline(r.x_range(), r.center().y + 1.0, Stroke::new(1.0, hex(0x6a6a6a)));
}
/// A setting that cannot be changed yet, with its starting value.
pub fn dead_field(ui: &mut Ui, label: &str, value: &str, list: bool) {
    let (r, resp) = if label.is_empty() { ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover()) } else { crate::props::line(ui, label, 18.0, true) };
    let r = crate::props::after_ring(ui, r);
    let p = ui.painter_at(r.intersect(ui.clip_rect()));
    let grey = hex(0x7c7c7c);
    p.rect(r, 4.0, if list { hex(0x585858) } else { hex(0x757c84) }, Stroke::new(1.0, hex(0x303030)), StrokeKind::Inside);
    p.text(r.left_center() + vec2(7.0, 0.0), Align2::LEFT_CENTER, value, FontId::proportional(11.5), if list { hex(0x868686) } else { hex(0x50565c) });
    if list {
        crate::desk::glyph(&p, Pos2::new(r.right() - 10.0, r.center().y), "down", grey, 0.75);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, false, if label.is_empty() { value } else { label }));
    resp.on_hover_text(crate::forms::NOT_YET);
}
