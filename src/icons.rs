//! The small pictures on the buttons. Each one is put together here from shaded solids and lines:
//! blue-grey is the shape as it is, green is what the tool makes or changes.
use crate::ui::hex;
use eframe::egui::{self, Color32, Painter, Pos2, Rect, Shape, Stroke, vec2};
use glam::{Vec3, vec3};
use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

mod copies;
mod warp;

type P = (f32, f32);
const GREEN: Color32 = hex(0x3fd486);
const WHITE: Color32 = hex(0xeef2f5);
const GREY: Color32 = hex(0xa3a9ae);
const INK: Color32 = hex(0x26303a);
const RED: Color32 = hex(0xf0626a);
const LIME: Color32 = hex(0x86d94e);
const BLUE: Color32 = hex(0xaab4f4);
const PINK: Color32 = hex(0xd58ad0);
const AXES: [Color32; 3] = [RED, LIME, BLUE];

#[derive(Clone, Copy, PartialEq)]
enum T {
    Steel,
    Green,
    /// Left as an outline.
    Ghost,
    Pale,
    /// Light blue, for the bodies of the deforming tools.
    Sky,
    Gold,
    /// Copies of a pale blue original.
    Violet,
}

/// Buttons that stay words, as words say it better.
pub const WORDS: &[&str] = &["Mesh Cleanup", "New Mesh", "Merge Meshes", "Unmerge Mesh", "Export OBJ...", "Remove Constraints", "Add Ruler - Selected Components",
    "All", "Invert", "Connected", "Invert Connected", "Grow", "Shrink", "Close Loop", "Loop", "Next Loop", "Previous Loop", "Ring", "Conditional Loop", "Conditional Loop Tool", "Select Falloff - Linear", "More",
    "Less", "Convert", "Boundary", "Symmetrical", "Coplanar Polygons Tool", "Coplanar Edges...", "Colinear Vertices...", "Between", "Shortest Path", "Diagonal...", "Sharp...", "Selection Sets",
    "Assign Selection Set...", "Create Selection Set Group...", "Use Selection Set...", "Delete Selection Set...", "Lazy Selection", "Relax Mesh...",
    "Mesh Cleanup...", "Freeze Polygons...", "Automatic Retopology...", "Retopo Edge Lock", "Retopo Edge Flow", "Create New Vertex...", "Show Vertices", "Split Edges...", "Set Vertex Position...",
    "Align Vertices...", "Join Vertices...", "Remove Edges...", "Reorder Index...", "Grow Quads...", "Fill Quads...", "Join Edges...", "Edges To Curves...", "Detriangulate", "Spin Quad",
    "Collapse Selection", "Unify Polygons...", "Polygon Set Part...", "Align Winding", "Curve to B-Spline", "Curve to Bezier", "Bezier to Curve", "Bezier to B-Spline", "B-Spline to Bezier", "B-Spline to Curve",
];

// ---------------------------------------------------------------- solids

#[derive(Clone, Default)]
struct Solid {
    v: Vec<Vec3>,
    f: Vec<(Vec<usize>, T)>,
    lines: bool,
}
impl Solid {
    fn face(&mut self, l: &[Vec3], t: T) {
        let mut ix: Vec<usize> = vec![];
        for p in l {
            let i = self.v.iter().position(|q| q.distance_squared(*p) < 1e-4).unwrap_or_else(|| {
                self.v.push(*p);
                self.v.len() - 1
            });
            if ix.last() != Some(&i) && ix.first() != Some(&i) {
                ix.push(i);
            }
        }
        if ix.len() > 2 {
            self.f.push((ix, t));
        }
    }
    fn map(mut self, f: impl Fn(Vec3) -> Vec3) -> Self {
        self.v.iter_mut().for_each(|p| *p = f(*p));
        self
    }
    fn tint(mut self, t: T, f: impl Fn(Vec3) -> bool) -> Self {
        for i in 0..self.f.len() {
            let c = self.f[i].0.iter().map(|k| self.v[*k]).sum::<Vec3>() / self.f[i].0.len() as f32;
            if f(c) {
                self.f[i].1 = t;
            }
        }
        self
    }
    fn lined(mut self) -> Self {
        self.lines = true;
        self
    }
    fn at(self, x: f32, y: f32, z: f32) -> Self {
        self.map(|p| p + vec3(x, y, z))
    }
}
/// A box of the size `s`, every side cut into `n` parts.
fn boxy(s: Vec3, n: [usize; 3]) -> Solid {
    let mut o = Solid::default();
    for (a, b, c) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)] {
        for side in [1.0f32, -1.0] {
            let (u, v) = if side > 0.0 { (a, b) } else { (b, a) };
            for i in 0..n[u] {
                for j in 0..n[v] {
                    let q = |i: usize, j: usize| {
                        let mut p = Vec3::ZERO;
                        p[u] = (i as f32 / n[u] as f32 - 0.5) * s[u];
                        p[v] = (j as f32 / n[v] as f32 - 0.5) * s[v];
                        p[c] = side * 0.5 * s[c];
                        p
                    };
                    o.face(&[q(i, j), q(i + 1, j), q(i + 1, j + 1), q(i, j + 1)], T::Steel);
                }
            }
        }
    }
    o
}
fn cube(s: f32) -> Solid {
    boxy(Vec3::splat(s), [1; 3])
}
/// Turns an outline (radius, height) from bottom to top round the upright axis.
fn lathe(l: &[P], n: usize) -> Solid {
    let mut o = Solid::default();
    let q = |k: usize, i: usize| {
        let a = i as f32 / n as f32 * TAU;
        vec3(l[k].0 * a.cos(), l[k].1, -l[k].0 * a.sin())
    };
    for k in 0..l.len() - 1 {
        for i in 0..n {
            o.face(&[q(k, i), q(k, i + 1), q(k + 1, i + 1), q(k + 1, i)], T::Steel);
        }
    }
    o
}
fn ball(r: f32) -> Solid {
    oval(r, r)
}
fn oval(r: f32, h: f32) -> Solid {
    let l: Vec<P> = (0..=10).map(|i| (i as f32 / 10.0 - 0.5) * PI).map(|a| (r * a.cos(), h * a.sin())).collect();
    lathe(&l, 20)
}
fn can(r: f32, h: f32) -> Solid {
    lathe(&[(0.0, -h / 2.0), (r, -h / 2.0), (r, h / 2.0), (0.0, h / 2.0)], 24)
}
fn cone(r: f32, h: f32) -> Solid {
    lathe(&[(0.0, -h / 2.0), (r, -h / 2.0), (0.0, h / 2.0)], 24)
}
fn pipe(l: &[Vec3], r: f32) -> Solid {
    let mut o = Solid::default();
    let n = 10;
    let mut side = Vec3::X;
    let rings: Vec<Vec<Vec3>> = (0..l.len())
        .map(|i| {
            let t = (l[(i + 1).min(l.len() - 1)] - l[i.saturating_sub(1)]).normalize_or(Vec3::Y);
            side = (side - t * side.dot(t)).normalize_or(t.any_orthonormal_vector());
            let b = t.cross(side);
            (0..n).map(|k| k as f32 / n as f32 * TAU).map(|a| l[i] + (side * a.cos() + b * a.sin()) * r).collect()
        })
        .collect();
    for w in rings.windows(2) {
        for k in 0..n {
            let j = (k + 1) % n;
            o.face(&[w[0][k], w[0][j], w[1][j], w[1][k]], T::Steel);
        }
    }
    o.face(rings.last().unwrap(), T::Steel);
    o.face(&rings[0].iter().rev().copied().collect::<Vec<_>>(), T::Steel);
    o
}
/// A level sheet of n by n fields.
fn sheet(s: f32, n: usize) -> Solid {
    let mut o = Solid::default();
    let q = |i: usize, j: usize| vec3((i as f32 / n as f32 - 0.5) * s, 0.0, (0.5 - j as f32 / n as f32) * s);
    for i in 0..n {
        for j in 0..n {
            o.face(&[q(i, j), q(i + 1, j), q(i + 1, j + 1), q(i, j + 1)], T::Steel);
        }
    }
    o.lined()
}
fn turn(p: Vec3, a: f32) -> Vec3 {
    vec3(p.x * a.cos() + p.z * a.sin(), p.y, p.z * a.cos() - p.x * a.sin())
}

// ---------------------------------------------------------------- drawing

const YAW: f32 = 0.6;
const TILT: f32 = 0.45;
fn deep(p: Vec3) -> f32 {
    (p.x * YAW.sin() + p.z * YAW.cos()) * TILT.cos() + p.y * TILT.sin()
}
/// Where a place in space lands on the 32 by 32 picture.
fn at(p: Vec3) -> P {
    (16.0 + p.x * YAW.cos() - p.z * YAW.sin(), 16.0 - p.y * TILT.cos() + (p.x * YAW.sin() + p.z * YAW.cos()) * TILT.sin())
}
fn pos(p: P) -> Pos2 {
    Pos2::new(p.0, p.1)
}
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}
fn shade(t: T, n: Vec3) -> Color32 {
    let l = n.dot(vec3(-0.35, 0.78, 0.55).normalize()).max(0.0) * 0.8 + 0.12 + 0.12 * (n.y * 0.5 + 0.5);
    let (a, b, c) = match t {
        T::Green => (hex(0x0e5a35), hex(0x2fb870), hex(0x9af5c4)),
        T::Pale => (hex(0x5d8874), hex(0x7fc4a4), hex(0xc8f5e0)),
        T::Sky => (hex(0x4f6297), hex(0xa6b9e2), hex(0xf1f7ff)),
        T::Violet => (hex(0x33358c), hex(0x7678ee), hex(0xb4b8ff)),
        T::Gold => (hex(0x8a6412), hex(0xf0bd48), hex(0xfff2bd)),
        _ => (hex(0x3f5163), hex(0x91a9bf), hex(0xe4f0fb)),
    };
    if l < 0.5 { mix(a, b, l * 2.0) } else { mix(b, c, l * 2.0 - 1.0) }
}

#[derive(Default)]
struct Pic {
    s: Vec<Shape>,
}
impl Pic {
    fn line(&mut self, l: &[P], c: Color32, w: f32) {
        self.s.push(Shape::line(l.iter().map(|p| pos(*p)).collect(), Stroke::new(w, c)));
    }
    fn dash(&mut self, a: P, b: P, c: Color32) {
        self.s.extend(Shape::dashed_line(&[pos(a), pos(b)], Stroke::new(1.2, c), 2.4, 1.8));
    }
    /// A soft line through the points.
    fn soft(&mut self, l: &[P], c: Color32, w: f32) {
        self.line(&smooth(l), c, w);
    }
    fn arc(&mut self, c: P, r: P, a: f32, b: f32, col: Color32, w: f32) -> P {
        let l: Vec<P> = (0..=20).map(|i| a + (b - a) * i as f32 / 20.0).map(|t| (c.0 + r.0 * t.cos(), c.1 + r.1 * t.sin())).collect();
        self.line(&l, col, w);
        l[20]
    }
    fn dot(&mut self, p: P, c: Color32) {
        let r = Rect::from_center_size(pos(p), vec2(4.0, 4.0));
        self.s.push(Shape::rect_filled(r.expand(0.6), 0.6, INK.gamma_multiply(0.75)));
        self.s.push(Shape::rect_filled(r, 0.6, c));
    }
    fn head(&mut self, a: P, b: P, c: Color32, s: f32) {
        let d = vec2(b.0 - a.0, b.1 - a.1).normalized();
        let n = vec2(-d.y, d.x);
        let tip = pos(b);
        self.s.push(Shape::convex_polygon(vec![tip, tip - d * s + n * s * 0.6, tip - d * s - n * s * 0.6], c, Stroke::NONE));
    }
    fn arrow(&mut self, a: P, b: P, c: Color32) {
        let d = vec2(b.0 - a.0, b.1 - a.1);
        let k = 1.0 - 4.0 / d.length().max(4.0);
        self.line(&[a, (a.0 + d.x * k, a.1 + d.y * k)], c, 2.2);
        self.head(a, b, c, 6.0);
    }
    fn swing(&mut self, c: P, r: P, a: f32, b: f32, col: Color32) {
        let e = self.arc(c, r, a, b, col, 2.0);
        let (x, s) = (b.sin(), (b - a).signum());
        let d = (-r.0 * x * s, r.1 * b.cos() * s);
        let l = (d.0 * d.0 + d.1 * d.1).sqrt().max(1e-3);
        self.head((e.0 - d.0, e.1 - d.1), (e.0 + d.0 / l * 3.0, e.1 + d.1 / l * 3.0), col, 6.0);
    }
    /// A bulging outline filled with one colour.
    fn poly(&mut self, l: &[P], c: Color32) {
        self.s.push(Shape::convex_polygon(l.iter().map(|p| pos(*p)).collect(), c, Stroke::new(0.8, INK)));
    }
    /// The area between two lines with the same number of points.
    fn strip(&mut self, a: &[P], b: &[P], c: Color32) {
        let mut m = egui::Mesh::default();
        for (i, (p, q)) in a.iter().zip(b).enumerate() {
            m.colored_vertex(pos(*p), c);
            m.colored_vertex(pos(*q), c);
            if i > 0 {
                let k = i as u32 * 2;
                m.add_triangle(k - 2, k - 1, k);
                m.add_triangle(k - 1, k, k + 1);
            }
        }
        self.s.push(Shape::mesh(m));
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color32) {
        self.s.push(Shape::rect_filled(Rect::from_min_size(Pos2::new(x, y), vec2(w, h)), 1.0, c));
    }
    fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color32) {
        self.line(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y), (x + 1.0, y)], c, 1.4);
    }
    fn disc(&mut self, c: P, r: f32, col: Color32) {
        self.s.push(Shape::circle_filled(pos(c), r, col));
    }
    fn plus(&mut self, x: f32, y: f32) {
        self.line(&[(x - 4.0, y), (x + 4.0, y)], GREEN, 2.4);
        self.line(&[(x, y - 4.0), (x, y + 4.0)], GREEN, 2.4);
    }
    fn minus(&mut self, x: f32, y: f32) {
        self.line(&[(x - 4.0, y), (x + 4.0, y)], RED, 2.4);
    }
    fn cross(&mut self, x: f32, y: f32) {
        self.line(&[(x - 3.6, y - 3.6), (x + 3.6, y + 3.6)], RED, 2.4);
        self.line(&[(x - 3.6, y + 3.6), (x + 3.6, y - 3.6)], RED, 2.4);
    }
    fn letter(&mut self, l: &str, x: f32, y: f32, c: Color32) {
        let l: &[&[P]] = match l {
            "X" => &[&[(0.0, 0.0), (5.0, 7.0)], &[(5.0, 0.0), (0.0, 7.0)]],
            "Y" => &[&[(0.0, 0.0), (2.5, 3.5), (5.0, 0.0)], &[(2.5, 3.5), (2.5, 7.0)]],
            "Z" => &[&[(0.0, 0.0), (5.0, 0.0), (0.0, 7.0), (5.0, 7.0)]],
            "P" => &[&[(0.0, 7.0), (0.0, 0.0), (3.5, 0.0), (4.8, 1.8), (3.5, 3.8), (0.0, 3.8)]],
            "R" => &[&[(0.0, 7.0), (0.0, 0.0), (3.5, 0.0), (4.8, 1.8), (3.5, 3.8), (0.0, 3.8)], &[(2.2, 3.8), (5.0, 7.0)]],
            "S" => &[&[(4.8, 0.8), (3.0, 0.0), (0.8, 0.6), (0.6, 2.4), (2.4, 3.4), (4.4, 4.4), (4.4, 6.2), (2.4, 7.0), (0.2, 6.2)]],
            "U" => &[&[(0.0, 0.0), (0.0, 5.0), (1.4, 7.0), (3.6, 7.0), (5.0, 5.0), (5.0, 0.0)]],
            _ => &[&[(0.0, 0.0), (2.5, 7.0), (5.0, 0.0)]],
        };
        for k in l {
            let k: Vec<P> = k.iter().map(|p| (p.0 + x, p.1 + y)).collect();
            self.line(&k, c, 1.6);
        }
    }
    fn shadow(&mut self, x: f32, y: f32, rx: f32, ry: f32) {
        for k in [1.0, 0.75, 0.5] {
            self.s.push(Shape::ellipse_filled(Pos2::new(x, y), vec2(rx * k, ry * k), Color32::from_black_alpha(34)));
        }
    }
    fn solid(&mut self, o: Solid) {
        let n: Vec<Vec3> = o.f.iter().map(|f| crate::mesh::newell(f.0.iter().map(|i| o.v[*i])).normalize_or_zero()).collect();
        let look = vec3(YAW.sin() * TILT.cos(), TILT.sin(), YAW.cos() * TILT.cos());
        let mut near: Vec<Vec<usize>> = vec![vec![]; o.v.len()];
        let mut sides: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (i, f) in o.f.iter().enumerate() {
            f.0.iter().for_each(|v| near[*v].push(i));
            for k in 0..f.0.len() {
                let (a, b) = (f.0[k], f.0[(k + 1) % f.0.len()]);
                sides.entry((a.min(b), a.max(b))).or_default().push(i);
            }
        }
        let closed = sides.values().all(|l| l.len() > 1);
        let seen = |i: usize| n[i].dot(look) > 0.0;
        let mut l: Vec<usize> = (0..o.f.len()).filter(|i| !closed || seen(*i)).collect();
        let far = |i: usize| o.f[i].0.iter().map(|v| deep(o.v[*v])).sum::<f32>() / o.f[i].0.len() as f32;
        l.sort_by(|a, b| far(*a).total_cmp(&far(*b)));
        for i in l {
            let (f, t) = &o.f[i];
            if *t != T::Ghost {
                let mut m = egui::Mesh::default();
                for v in f {
                    // Round where the faces meet flat, sharp where they meet at an angle.
                    let mut k: Vec3 = near[*v].iter().map(|j| n[*j]).filter(|k| k.dot(n[i]) > 0.62).sum();
                    k = k.normalize_or(n[i]);
                    m.colored_vertex(pos(at(o.v[*v])), shade(*t, if k.dot(look) < 0.0 && !closed { -k } else { k }));
                }
                for k in 1..f.len() as u32 - 1 {
                    m.add_triangle(0, k, k + 1);
                }
                self.s.push(Shape::mesh(m));
            }
            for k in 0..f.len() {
                let (a, b) = (f[k], f[(k + 1) % f.len()]);
                let s = &sides[&(a.min(b), a.max(b))];
                let edge = s.len() == 1 || closed && s.iter().any(|j| !seen(*j));
                let sharp = s.len() == 2 && n[s[0]].dot(n[s[1]]) < 0.62;
                if edge || sharp || o.lines {
                    let c = if *t == T::Ghost { GREY } else if edge { INK } else if sharp { INK.gamma_multiply(0.6) } else { INK.gamma_multiply(0.35) };
                    self.s.push(Shape::line_segment([pos(at(o.v[a])), pos(at(o.v[b]))], Stroke::new(if edge { 0.9 } else { 0.7 }, c)));
                }
            }
        }
    }
    /// A solid with its shadow on the ground.
    fn body(&mut self, o: Solid) {
        let b = o.v.iter().map(|p| at(*p)).fold((99.0f32, -99.0f32, -99.0f32), |a, p| (a.0.min(p.0), a.1.max(p.0), a.2.max(p.1)));
        self.shadow((b.0 + b.1) * 0.5 + 3.0, b.2 - 2.0, (b.1 - b.0) * 0.55, 3.0);
        self.solid(o);
    }
    /// A flat field of 4 by 4 with marked parts, for everything about selecting.
    fn field(&mut self, on: impl Fn(i32, i32) -> T) {
        for i in 0..4 {
            for j in 0..4 {
                let c = match on(i, j) {
                    T::Green => GREEN,
                    T::Pale => hex(0x86b8a0),
                    T::Steel | T::Sky | T::Gold | T::Violet => hex(0x9db2c6),
                    T::Ghost => hex(0x707a84),
                };
                self.rect(4.6 + i as f32 * 5.8, 4.6 + j as f32 * 5.8, 5.2, 5.2, c);
            }
        }
    }
    fn key(&mut self, x: f32, y: f32, r: f32, c: Color32) {
        self.poly(&[(x, y - r), (x + r * 0.8, y), (x, y + r), (x - r * 0.8, y)], c);
    }
    fn eye(&mut self, c: Color32) {
        let l = |s: f32| -> Vec<P> { smooth(&[(4.0, 16.0), (10.0, 16.0 - s), (16.0, 16.0 - s * 1.35), (22.0, 16.0 - s), (28.0, 16.0)]) };
        self.line(&l(5.5), c, 1.8);
        self.line(&l(-5.5), c, 1.8);
        self.disc((16.0, 16.0), 3.8, c);
        self.disc((15.0, 15.0), 1.2, INK);
    }
    fn page(&mut self, x: f32, y: f32, c: Color32) {
        self.poly(&[(x, y), (x + 13.0, y), (x + 13.0, y + 15.0), (x, y + 15.0)], c);
    }
    /// The checked square that stands for a texture.
    fn check(&mut self, x: f32, y: f32, s: f32) {
        self.rect(x - 0.8, y - 0.8, s + 1.6, s + 1.6, INK);
        for i in 0..4 {
            for j in 0..4 {
                let k = s / 4.0;
                self.s.push(Shape::rect_filled(Rect::from_min_size(Pos2::new(x + i as f32 * k, y + j as f32 * k), vec2(k, k)), 0.0, if (i + j) % 2 == 0 { hex(0xdce6ee) } else { hex(0x7f93a6) }));
            }
        }
    }
    /// Pieces of a texture map inside its square.
    fn isle(&mut self, l: &[P], c: Color32) {
        self.poly(l, c);
    }
    fn bone(&mut self, a: P, b: P, c: Color32) {
        let d = vec2(b.0 - a.0, b.1 - a.1);
        let (n, q) = (vec2(-d.y, d.x).normalized() * 3.0, (a.0 + d.x * 0.25, a.1 + d.y * 0.25));
        self.poly(&[a, (q.0 + n.x, q.1 + n.y), b, (q.0 - n.x, q.1 - n.y)], c);
        self.disc(a, 2.2, WHITE);
        self.disc(b, 2.2, WHITE);
    }
}
fn smooth(l: &[P]) -> Vec<P> {
    let g = |i: isize| l[i.clamp(0, l.len() as isize - 1) as usize];
    let mut o = vec![];
    for i in 0..l.len() as isize - 1 {
        let (a, b, c, d) = (g(i - 1), g(i), g(i + 1), g(i + 2));
        for k in 0..8 {
            let t = k as f32 / 8.0;
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t);
            o.push((f(a.0, b.0, c.0, d.0), f(a.1, b.1, c.1, d.1)));
        }
    }
    o.push(*l.last().unwrap());
    o
}

fn axes(o: &mut Pic, len: f32, tip: u8) {
    for i in [2, 1, 0] {
        let mut d = Vec3::ZERO;
        d[i] = if i == 2 { len * 1.25 } else { len };
        let e = at(d);
        if tip == 0 {
            o.arrow((16.0, 16.0), e, AXES[i]);
        } else {
            o.line(&[(16.0, 16.0), e], AXES[i], 1.8);
            o.dot(e, AXES[i]);
        }
    }
}
fn rings(o: &mut Pic, r: f32) {
    let ring = |f: &dyn Fn(f32) -> Vec3, a: f32, b: f32| -> Vec<P> { (0..=24).map(|i| at(f(a + (b - a) * i as f32 / 24.0) * r)).collect() };
    let x = ring(&|t| vec3(0.0, t.sin(), t.cos()), -0.7, 2.3);
    let y = ring(&|t| vec3(t.sin(), 0.0, t.cos()), -1.0, 2.2);
    let z = ring(&|t| vec3(t.cos(), t.sin(), 0.0), -0.5, 2.6);
    o.line(&x, RED, 1.8);
    o.line(&z, BLUE, 1.8);
    o.line(&y, LIME, 1.8);
}
fn hill(p: Vec3, r: f32) -> f32 {
    let d = (p.x * p.x + p.z * p.z) / (r * r);
    (-d * 2.2).exp()
}
fn mound(h: f32) -> Solid {
    sheet(24.0, 8).map(|p| p + vec3(0.0, hill(p, 9.0) * h - 4.0, 0.0)).tint(T::Pale, |c| c.y > h * 0.12 - 4.0).tint(T::Green, |c| c.y > h * 0.55 - 4.0)
}
/// A box standing on part of a cube: `up` high, `s` wide at the end.
fn tower(o: &mut Pic, up: f32, s: f32) {
    o.body(cube(14.0).at(0.0, -4.0, 0.0));
    o.solid(boxy(vec3(9.0, up, 9.0), [1; 3]).map(|p| if p.y > 0.0 { vec3(p.x * s, p.y, p.z * s) } else { p }).at(0.0, 3.0 + up / 2.0, 0.0).tint(T::Green, |_| true));
}
/// A flat surface with one side pulled up along a way.
fn pulled(o: &mut Pic, l: &[P]) {
    let l = smooth(l);
    let q: Vec<P> = l.iter().map(|p| (p.0 + 9.0, p.1 + 4.0)).collect();
    o.strip(&l, &q, hex(0x43b97c));
    o.line(&l, INK, 0.8);
    o.line(&q, INK, 0.8);
    for i in (0..l.len()).step_by(6).chain([l.len() - 1]) {
        o.line(&[l[i], q[i]], INK, 0.7);
    }
}
/// Two overlapping bodies: how the first, the second and the shared part look.
fn both(o: &mut Pic, a: T, b: T, join: T, round: bool) {
    let c = |t: T| match t {
        T::Steel | T::Sky | T::Gold | T::Violet => Some(hex(0xa9bfd3)),
        T::Green => Some(GREEN),
        T::Pale => Some(hex(0x86b8a0)),
        T::Ghost => None,
    };
    let circle: Vec<P> = (0..48).map(|i| i as f32 / 48.0 * TAU).map(|t| (20.0 + 8.0 * t.cos(), 20.0 + 8.0 * t.sin())).collect();
    let square = [(4.0, 4.0), (20.0, 4.0), (20.0, 20.0), (4.0, 20.0)];
    let inside: Vec<P> = [(20.0, 20.0)].into_iter().chain((0..=12).map(|i| PI + i as f32 / 12.0 * PI / 2.0).map(|t| (20.0 + 8.0 * t.cos(), 20.0 + 8.0 * t.sin()))).collect();
    let fill = |o: &mut Pic, l: &[P], c: Color32| o.s.push(Shape::convex_polygon(l.iter().map(|p| pos(*p)).collect(), c, Stroke::NONE));
    let ground = hex(0x606060);
    if let Some(c) = c(b) {
        fill(o, &circle, c);
    }
    if let Some(c) = c(a) {
        fill(o, &square, c);
        if round && a == b {
            // The melted seam.
            fill(o, &[(20.0, 6.0), (20.0, 12.0), (26.0, 14.6), (22.2, 11.6)], c);
            fill(o, &[(6.0, 20.0), (12.0, 20.0), (14.6, 26.0), (11.6, 22.2)], c);
        }
    }
    fill(o, &inside, c(join).unwrap_or(ground));
    let edge = |on: bool| if on { INK } else { hex(0x8b9299) };
    let mut ring = circle.clone();
    ring.push(circle[0]);
    let (sa, sb) = (a != T::Ghost, b != T::Ghost);
    if !(sa && sb && join == a && a == b) {
        o.line(&[(4.0, 4.0), (20.0, 4.0), (20.0, 20.0), (4.0, 20.0), (4.0, 4.0)], edge(sa), 1.0);
        o.line(&ring, edge(sb || sa && !sb), 1.0);
    }
    if round {
        o.arc((20.0, 20.0), (8.0, 8.0), PI, PI * 1.5, WHITE, 1.8);
    }
}
fn chain(o: &mut Pic, x: f32, y: f32) {
    o.arc((x - 2.4, y + 1.6), (3.4, 2.4), 0.0, TAU, WHITE, 1.6);
    o.arc((x + 2.4, y - 1.6), (3.4, 2.4), 0.0, TAU, WHITE, 1.6);
}
const CURVE: [P; 3] = [(4.0, 14.0), (15.0, 7.0), (28.0, 25.0)];

/// The picture for a button of this name. Brushes start with "~".
fn draw(name: &str) -> Option<Vec<Shape>> {
    let mut pic = Pic::default();
    let o = &mut pic;
    let mid = (16.0, 16.0);
    if warp::draw(o, name) || copies::draw(o, name) {
        return Some(pic.s);
    }
    match name {
        // ---- shapes
        "Cube" => o.body(cube(14.0)),
        "Sphere" => o.body(ball(10.0)),
        "Ellipsoid" => o.body(oval(12.5, 6.5).map(|p| vec3(p.x * 0.96 - p.y * 0.3, p.y * 0.96 + p.x * 0.3, p.z * 0.8))),
        "Cone" => o.body(cone(9.5, 20.0)),
        "Cylinder" => o.body(can(9.0, 16.0)),
        "Capsule" => {
            let l: Vec<P> = (0..=6).map(|i| (i as f32 / 6.0 - 1.0) * PI / 2.0).map(|a| (5.0 * a.cos(), 5.0 * a.sin() - 6.0)).chain((0..=6).map(|i| i as f32 / 6.0 * PI / 2.0).map(|a| (5.0 * a.cos(), 5.0 * a.sin() + 6.0))).collect();
            o.body(lathe(&l, 18))
        }
        "Toroid" => {
            let l: Vec<P> = (0..=14).map(|i| i as f32 / 14.0 * TAU).map(|a| (8.0 - 4.0 * a.cos(), -4.0 * a.sin())).collect();
            let l: Vec<P> = l.into_iter().rev().collect();
            o.body(lathe(&l, 28).map(|p| vec3(p.x, p.y * 0.5 - p.z * 0.86, p.y * 0.86 + p.z * 0.5)))
        }
        "Text" => {
            o.line(&[(4.0, 21.0), (10.0, 5.0), (16.0, 21.0)], WHITE, 2.6);
            o.line(&[(6.4, 15.4), (13.6, 15.4)], WHITE, 2.2);
            o.soft(&[(28.5, 28.0), (21.5, 19.0), (20.8, 15.5), (23.4, 13.6), (25.6, 15.6), (23.6, 18.6), (18.6, 22.4), (18.6, 26.6), (22.4, 28.0), (26.6, 25.0), (28.4, 20.6)], GREEN, 2.2);
        }
        "Tube" => {
            let l: Vec<Vec3> = (0..=40).map(|i| i as f32 / 40.0).map(|t| vec3((t * 13.0).cos() * 7.0, t * 19.0 - 9.5, (t * 13.0).sin() * 7.0)).collect();
            o.body(pipe(&l, 2.5))
        }
        "Arc" => {
            let mut l = vec![(16.0, 27.0)];
            l.extend((0..=12).map(|i| 3.75 + i as f32 / 12.0 * 1.8).map(|a| (16.0 + 15.0 * a.cos(), 25.5 + 17.0 * a.sin())));
            o.shadow(18.0, 26.0, 11.0, 3.0);
            o.poly(&l, hex(0xa9bfd3));
            o.line(&l[1..], GREEN, 2.0);
            o.dot(l[1], GREEN);
            o.dot(l[13], GREEN);
        }
        // ---- drawing
        "Topology Pen" => {
            let l = [(9.0, 5.0), (6.0, 26.0), (25.0, 27.0)];
            o.poly(&l, hex(0xa9bfd3));
            o.dot(l[1], WHITE);
            o.dot(l[2], WHITE);
            o.arrow((27.0, 9.0), (13.0, 6.0), GREEN);
            o.dot(l[0], GREEN);
        }
        "Pen" => {
            let l = [(7.0, 10.0), (15.0, 5.0), (27.0, 18.0), (12.0, 27.0)];
            o.poly(&l, hex(0xc3d6e7));
            l.into_iter().for_each(|p| o.dot(p, GREEN));
        }
        "Create Vertex" => {
            o.solid(sheet(22.0, 2).at(0.0, -4.0, 0.0));
            let p = at(vec3(0.0, 5.0, 0.0));
            o.dash(at(vec3(0.0, -4.0, 0.0)), p, WHITE);
            o.dot(p, GREEN);
            o.plus(26.0, 7.0);
        }
        "Curve" | "Retopo Sketch" => {
            if name == "Retopo Sketch" {
                o.solid(mound(7.0).tint(T::Steel, |_| true));
            }
            o.soft(&CURVE, GREEN, 1.8);
            CURVE.into_iter().for_each(|p| o.dot(p, GREEN));
        }
        "Bezier" => {
            o.line(&[(8.0, 4.0), (5.0, 15.0)], WHITE, 1.0);
            o.line(&[(8.0, 24.0), (26.0, 29.0)], WHITE, 1.0);
            o.line(&[(26.0, 9.0), (29.0, 18.0)], WHITE, 1.0);
            o.soft(&[(5.0, 15.0), (11.0, 8.0), (14.0, 21.0), (18.0, 26.6), (24.0, 19.0), (26.0, 9.0)], GREEN, 1.8);
            [(8.0, 4.0), (8.0, 24.0), (26.0, 29.0), (29.0, 18.0)].into_iter().for_each(|p| o.disc(p, 1.6, WHITE));
            [(5.0, 15.0), (18.0, 26.6), (26.0, 9.0)].into_iter().for_each(|p| o.dot(p, GREEN));
        }
        "B-Spline" => {
            let l = [(5.0, 18.0), (8.0, 5.0), (22.0, 7.0), (27.0, 27.0)];
            o.line(&l, PINK, 1.0);
            o.soft(&[l[0], (9.0, 11.0), (15.0, 9.0), (21.0, 13.0), l[3]], GREEN, 1.8);
            l.into_iter().for_each(|p| o.dot(p, GREEN));
        }
        "Sketch" => {
            o.soft(&[(7.0, 27.0), (5.0, 20.0), (9.0, 16.0), (13.0, 22.0), (17.0, 24.0), (18.0, 16.0), (14.0, 9.0), (19.0, 5.0), (26.0, 8.0), (27.0, 20.0)], GREEN, 1.8);
            o.dot((7.0, 27.0), GREEN);
        }
        "Patch" => {
            o.body(Solid { lines: false, ..sheet(20.0, 10) }.map(|p| vec3(p.x, (p.x * 0.33).sin() * 4.5, p.z)));
            for z in [-10.0, 10.0] {
                let l: Vec<P> = (0..=16).map(|i| (i as f32 / 16.0 - 0.5) * 20.0).map(|x| at(vec3(x, (x * 0.33).sin() * 4.5, z))).collect();
                o.line(&l, GREEN, 1.8);
                o.dot(l[0], GREEN);
                o.dot(l[16], GREEN);
            }
        }
        "Solid Sketch" => {
            let l = [vec3(-8.0, -8.0, 4.0), vec3(-3.0, 1.0, 0.0), vec3(4.0, 3.0, -2.0), vec3(8.0, 9.0, -3.0)];
            for w in l.windows(2) {
                o.solid(pipe(w, 2.6));
            }
            l.into_iter().for_each(|p| o.solid(ball(4.3).map(|q| q + p)));
        }
        // ---- cut, copy, paste
        "Cut" => {
            o.line(&[(11.0, 4.0), (19.5, 21.0)], WHITE, 2.4);
            o.line(&[(21.0, 4.0), (12.5, 21.0)], WHITE, 2.4);
            o.arc((10.4, 24.4), (3.2, 3.8), 0.0, TAU, WHITE, 2.0);
            o.arc((21.6, 24.4), (3.2, 3.8), 0.0, TAU, WHITE, 2.0);
        }
        "Copy" => {
            o.page(13.0, 4.0, hex(0x8c8c8c));
            o.page(6.0, 11.0, hex(0xe0e0e0));
        }
        "Paste" => {
            o.poly(&[(5.0, 6.0), (23.0, 6.0), (23.0, 28.0), (5.0, 28.0)], hex(0x8c8c8c));
            o.rect(10.0, 4.0, 8.0, 4.5, hex(0xe0e0e0));
            o.page(13.0, 13.0, hex(0xe0e0e0));
        }
        "Instance" => {
            o.solid(cube(9.0).at(-6.0, 2.0, 0.0));
            o.solid(cube(9.0).at(6.0, -2.0, 0.0).tint(T::Pale, |_| true));
            chain(o, 16.0, 26.0);
        }
        // ---- placing
        "Ground Align" | "Drop to Ground" => {
            o.solid(sheet(24.0, 1).at(0.0, -7.0, 0.0));
            o.solid(cube(9.0).at(0.0, -2.4, 0.0));
            o.arrow((27.0, 5.0), (27.0, 17.0), GREEN);
        }
        "Center All" | "Center X" | "Center Y" | "Center Z" => {
            o.solid(cube(9.0));
            let l = if name.ends_with('l') { vec![0, 1, 2] } else { vec![name.as_bytes()[7] as usize - 88] };
            for i in l {
                let mut d = Vec3::ZERO;
                d[i] = 16.0;
                let (a, b, e) = (at(d), at(-d), at(d * 0.45));
                o.arrow(a, e, AXES[i]);
                o.arrow(b, at(-d * 0.45), AXES[i]);
            }
        }
        // ---- measuring
        "Ruler" => {
            o.shadow(20.0, 22.0, 9.0, 4.0);
            o.poly(&[(3.0, 23.0), (22.0, 3.0), (28.0, 9.0), (9.0, 29.0)], hex(0xb9cbdf));
            for i in 0..6 {
                let (x, y) = (5.7 + i as f32 * 3.2, 20.2 - i as f32 * 3.36);
                let k = if i % 2 == 0 { 3.4 } else { 2.2 };
                o.line(&[(x, y), (x + k, y + k)], INK, 1.0);
            }
        }
        "Protractor" => {
            o.shadow(18.0, 25.0, 11.0, 3.0);
            let a = |r: f32| (0..=20).map(move |i| PI + i as f32 / 20.0 * PI).map(move |t| (16.0 + r * t.cos(), 23.0 + r * t.sin()));
            o.strip(&a(12.5).collect::<Vec<_>>(), &a(6.5).collect::<Vec<_>>(), hex(0xb9cbdf));
            o.rect(3.5, 22.0, 25.0, 4.0, hex(0xb9cbdf));
            o.line(&a(12.5).chain([(28.5, 26.0), (3.5, 26.0), (3.5, 23.0)]).collect::<Vec<_>>(), INK, 0.9);
            for i in 1..8 {
                let t = PI + i as f32 / 8.0 * PI;
                o.line(&[(16.0 + 12.0 * t.cos(), 23.0 + 12.0 * t.sin()), (16.0 + 9.5 * t.cos(), 23.0 + 9.5 * t.sin())], INK, 0.9);
            }
        }
        "Dimensions" => {
            o.body(cube(13.0).at(1.0, 1.0, 0.0));
            let (a, b) = (at(vec3(-8.0, -9.0, 10.0)), at(vec3(7.5, -9.0, 10.0)));
            o.arrow(b, a, RED);
            o.head(a, b, RED, 5.0);
            let (a, b) = (at(vec3(-8.5, -6.0, 8.0)), at(vec3(-8.5, 9.0, 8.0)));
            o.arrow(a, b, LIME);
        }
        // ---- moving
        "Transform" => {
            o.arc(mid, (13.5, 13.5), 0.0, TAU, hex(0x333333), 1.4);
            o.solid(cube(9.0));
            rings(o, 11.0);
            axes(o, 11.0, 1);
        }
        "Move" => {
            o.solid(cube(10.0));
            axes(o, 15.0, 0);
        }
        "Rotate" => {
            o.solid(cube(10.0));
            o.arc(mid, (13.5, 13.5), 0.0, TAU, hex(0x333333), 1.4);
            rings(o, 13.0);
        }
        "Scale" => {
            o.solid(cube(10.0));
            axes(o, 14.0, 1);
        }
        "Uniform Scale" => {
            o.solid(cube(9.0));
            for (x, y) in [(4.0, 4.0), (28.0, 4.0), (28.0, 28.0), (4.0, 28.0)] {
                o.arrow((16.0 + (x - 16.0) * 0.55, 16.0 + (y - 16.0) * 0.55), (x, y), GREEN);
            }
        }
        "Relax" => {
            o.solid(sheet(24.0, 5).map(|p| {
                let k = if p.x < -1.0 { 1.0 } else { 0.0 };
                p + vec3((p.z * 1.7 + p.x).sin() * 1.7, 0.0, (p.x * 2.3 + p.z).cos() * 1.7) * k * if p.x.abs() > 11.0 || p.z.abs() > 11.0 { 0.0 } else { 1.0 }
            }).tint(T::Green, |c| c.x > 0.0));
        }
        "Quantize" => {
            for (x, y, z) in [(-1, -1, -1), (0, -1, -1), (1, -1, -1), (-1, 0, -1), (0, 0, -1), (-1, 1, -1), (-1, -1, 0), (0, -1, 0), (1, -1, 0), (-1, 0, 0), (0, 0, 0), (-1, -1, 1), (0, -1, 1), (-1, 0, 1)] {
                let t = if x + y + z == 0 { T::Green } else { T::Steel };
                o.solid(cube(6.0).at(x as f32 * 6.0, y as f32 * 6.0, z as f32 * 6.0).tint(t, |_| true));
            }
        }
        // ---- lining up
        "Flatten" => {
            o.solid(sheet(24.0, 4).at(0.0, -6.0, 0.0).tint(T::Green, |_| true));
            o.soft(&[(6.0, 10.0), (11.0, 4.0), (16.0, 10.0), (21.0, 4.0), (26.0, 10.0)], hex(0xb9cbdf), 1.6);
            o.arrow((16.0, 9.0), (16.0, 20.0), WHITE);
        }
        "Set Position" => {
            o.line(&[(4.0, 16.0), (28.0, 16.0)], GREY, 1.2);
            o.line(&[(16.0, 4.0), (16.0, 28.0)], GREY, 1.2);
            o.arc(mid, (7.5, 7.5), 0.0, TAU, GREY, 1.4);
            o.dot(mid, GREEN);
        }
        "Align X" | "Align Y" | "Align Z" => {
            let i = name.as_bytes()[6] as usize - 88;
            let (a, b) = if i == 1 { ((3.0, 19.0), (29.0, 19.0)) } else { ((19.0, 3.0), (19.0, 29.0)) };
            o.line(&[a, b], AXES[i], 1.8);
            for (k, d) in [(6.0, 13.0), (16.0, 8.0), (26.0, 11.0)] {
                let (p, q) = if i == 1 { ((k, 19.0 - d), (k, 17.0)) } else { ((19.0 - d, k), (17.0, k)) };
                o.arrow(p, q, GREEN);
            }
            o.letter(&name[6..], 24.0, if i == 1 { 22.5 } else { 3.0 }, AXES[i]);
        }
        // ---- extruding
        "Pen Extrude" => {
            let l = [(4.0, 26.0), (8.0, 14.0), (18.0, 14.0), (20.0, 4.0)];
            for w in l.windows(2) {
                pulled(o, w);
            }
            l.into_iter().for_each(|p| o.dot(p, WHITE));
        }
        "Bezier Extrude" => {
            let l = [(4.0, 25.0), (7.0, 11.0), (14.0, 13.0), (20.0, 4.0)];
            pulled(o, &l);
            o.line(&[(4.0, 14.0), (10.0, 8.0)], WHITE, 1.0);
            [(4.0, 14.0), (10.0, 8.0)].into_iter().for_each(|p| o.disc(p, 1.5, WHITE));
            [l[0], l[1], l[3]].into_iter().for_each(|p| o.dot(p, WHITE));
        }
        "B-Spline Extrude" => {
            pulled(o, &[(5.0, 26.0), (7.0, 16.0), (14.0, 11.0), (20.0, 4.0)]);
            let l = [(5.0, 26.0), (4.0, 12.0), (16.0, 14.0), (20.0, 4.0)];
            o.line(&l, PINK, 1.0);
            l.into_iter().for_each(|p| o.dot(p, WHITE));
        }
        "Sketch Extrude" => {
            let l = [(3.0, 26.0), (9.0, 22.0), (6.0, 14.0), (13.0, 9.0), (19.0, 11.0), (20.0, 3.0)];
            pulled(o, &l);
            o.line(&[(29.0, 3.0), (21.0, 14.0)], INK, 2.6);
            o.head((29.0, 3.0), (19.0, 17.0), WHITE, 5.0);
        }
        "Extrude" => {
            tower(o, 8.0, 1.0);
            o.arrow((27.0, 14.0), (27.0, 3.0), GREEN);
        }
        "Poly Haul" => {
            tower(o, 9.0, 0.8);
            let p = at(vec3(0.0, 12.0, 0.0));
            o.dot(p, WHITE);
            o.arrow(p, (p.0 + 10.0, p.1 - 1.0), WHITE);
        }
        "Polygon Bevel" => tower(o, 6.0, 0.55),
        "Shift" => {
            tower(o, 4.0, 1.0);
            o.arrow((16.0, 9.0), (16.0, 0.5), WHITE);
        }
        "Inset" => {
            o.body(cube(17.0));
            let q = |s: f32| [vec3(-s, 8.5, s), vec3(s, 8.5, s), vec3(s, 8.5, -s), vec3(-s, 8.5, -s)].map(at);
            o.poly(&q(4.5), GREEN);
            for (a, b) in q(8.5).into_iter().zip(q(4.5)) {
                o.line(&[a, b], INK, 0.8);
            }
        }
        "Smooth Shift" => {
            o.solid(oval(8.0, 7.0).at(0.0, -4.0, 0.0));
            for (r, y) in [(11.5, -1.5)] {
                let l: Vec<P> = (0..=10).map(|i| i as f32 / 10.0 * PI / 2.0).map(|a| (r * a.cos(), r * a.sin() * 0.8)).collect();
                o.solid(lathe(&l, 20).at(0.0, y, 0.0).tint(T::Green, |_| true));
            }
            o.arrow((27.0, 10.0), (30.0, 2.0), WHITE);
        }
        "Thicken" => {
            o.solid(boxy(vec3(21.0, 5.0, 21.0), [1; 3]).at(0.0, -1.5, 0.0).tint(T::Green, |c| c.y < 0.9));
            o.arrow((28.0, 13.0), (28.0, 25.0), GREEN);
        }
        "Spike" => {
            o.body(cube(14.0).at(0.0, -5.0, 0.0));
            o.solid(boxy(vec3(14.0, 13.0, 14.0), [1; 3]).map(|p| if p.y > 0.0 { vec3(0.0, p.y, 0.0) } else { p }).at(0.0, 8.5, 0.0).tint(T::Green, |_| true));
        }
        "Scale Offset" => {
            o.solid(sheet(25.0, 1).at(0.0, -3.0, 0.0));
            for x in [-6.2, 6.2] {
                for z in [-6.2, 6.2] {
                    o.solid(sheet(7.5, 1).at(x, 0.0, z).tint(T::Green, |_| true));
                }
            }
        }
        // ---- copies
        // ---- cutting
        "Slice" => {
            o.body(cube(15.0));
            let l = [vec3(-7.5, 1.0, 7.5), vec3(7.5, 4.0, 7.5), vec3(7.5, 0.0, -7.5)].map(at);
            o.line(&l, GREEN, 2.0);
            o.dash((1.0, 13.0), l[0], WHITE);
            o.dash(l[2], (31.0, 14.0), WHITE);
        }
        "Loop Slice" | "Add Loop" => {
            o.body(cube(15.0));
            let ys: &[f32] = if name == "Add Loop" { &[0.0] } else { &[3.0, -3.0] };
            for y in ys {
                o.line(&[vec3(-7.5, *y, 7.5), vec3(7.5, *y, 7.5), vec3(7.5, *y, -7.5)].map(at), GREEN, 2.2);
            }
            if ys.len() == 1 {
                o.plus(26.5, 5.5);
            }
        }
        "Pen Slice" => {
            o.body(cube(15.0));
            let l = [vec3(-7.5, 3.0, 7.5), vec3(-1.0, -3.0, 7.5), vec3(3.0, 4.0, 7.5), vec3(7.5, 0.0, 7.5)].map(at);
            o.line(&l, GREEN, 1.8);
            l.into_iter().for_each(|p| o.dot(p, GREEN));
        }
        "Edge Slice" => {
            o.solid(sheet(24.0, 2));
            let l = [vec3(-6.0, 0.0, 12.0), vec3(0.0, 0.0, 5.0), vec3(6.0, 0.0, 0.0), vec3(12.0, 0.0, -7.0)].map(at);
            o.line(&l, GREEN, 1.8);
            l.into_iter().for_each(|p| o.dot(p, GREEN));
        }
        "Curve Slice" => {
            o.solid(sheet(24.0, 1));
            o.soft(&[vec3(-12.0, 0.0, 4.0), vec3(-4.0, 0.0, -4.0), vec3(3.0, 0.0, 5.0), vec3(12.0, 0.0, -5.0)].map(at), GREEN, 2.2);
        }
        "Primitive Slice" => {
            o.solid(sheet(24.0, 1));
            let l: Vec<P> = (0..=24).map(|i| i as f32 / 24.0 * TAU).map(|a| at(vec3(a.cos() * 7.0, 0.0, a.sin() * 7.0))).collect();
            o.line(&l, GREEN, 2.2);
        }
        "Julienne" => {
            o.body(cube(15.0));
            for k in [-3.75, 0.0, 3.75] {
                o.line(&[vec3(k, -7.5, 7.5), vec3(k, 7.5, 7.5), vec3(k, 7.5, -7.5)].map(at), GREEN, 1.4);
                o.line(&[vec3(-7.5, k, 7.5), vec3(7.5, k, 7.5), vec3(7.5, k, -7.5)].map(at), GREEN, 1.4);
            }
        }
        "Julienne by Distance" => {
            // Slices one way only, at even distances.
            o.body(cube(15.0));
            for k in [-5.0, -2.5, 0.0, 2.5, 5.0] {
                o.line(&[vec3(k, -7.5, 7.5), vec3(k, 7.5, 7.5), vec3(k, 7.5, -7.5)].map(at), GREEN, 1.2);
            }
        }
        "Dicer" => {
            o.body(cube(15.0));
            for k in [-3.75, 0.0, 3.75] {
                o.line(&[vec3(k, -7.5, 7.5), vec3(k, 7.5, 7.5), vec3(k, 7.5, -7.5)].map(at), GREEN, 1.2);
                o.line(&[vec3(-7.5, k, 7.5), vec3(7.5, k, 7.5), vec3(7.5, k, -7.5)].map(at), GREEN, 1.2);
                o.line(&[vec3(-7.5, 7.5, k), vec3(7.5, 7.5, k), vec3(7.5, -7.5, k)].map(at), GREEN, 1.2);
            }
        }
        "Edge Crease Tool" => {
            // A cup whose rim stays sharp.
            o.poly(&[(4.0, 9.0), (28.0, 9.0), (26.0, 20.0), (21.0, 27.0), (11.0, 27.0), (6.0, 20.0)], hex(0x7f9fb6));
            o.arc((16.0, 9.0), (12.0, 4.0), 0.0, TAU, hex(0xe05a5a), 2.2);
        }
        "Hair Guide" => {
            o.poly(&[(3.0, 28.0), (6.0, 24.0), (16.0, 22.0), (26.0, 24.0), (29.0, 28.0)], hex(0xa9bfd3));
            for (x, d) in [(9.0, -3.0), (16.0, 0.0), (23.0, 3.0)] {
                o.line(&[(x, 23.0), (x + d * 0.4, 14.0), (x + d, 5.0)], GREEN, 1.8);
                o.dot((x + d, 5.0), GREEN);
            }
        }
        "Diagonal Re-Direct" => {
            o.solid(sheet(24.0, 1));
            let e = 12.0;
            for k in [-e, 0.0, e] {
                let r = e - f32::abs(k) * 0.5;
                o.line(&[vec3(k * 0.5 - r, 0.0, -k * 0.5 - r), vec3(k * 0.5 + r, 0.0, -k * 0.5 + r)].map(at), GREEN, 1.4);
                o.line(&[vec3(k * 0.5 - r, 0.0, k * 0.5 + r), vec3(k * 0.5 + r, 0.0, k * 0.5 - r)].map(at), GREEN, 1.4);
            }
        }
        "Boolean" => {
            both(o, T::Steel, T::Green, T::Pale, false);
        }
        "Boolean Union" => both(o, T::Green, T::Green, T::Green, false),
        "Boolean Subtract" => both(o, T::Green, T::Ghost, T::Ghost, false),
        "Boolean Intersect" => both(o, T::Ghost, T::Ghost, T::Green, false),
        "Boolean Add" => both(o, T::Steel, T::Steel, T::Green, false),
        "Fusion Union" => {
            o.body(ball(7.5).at(-4.5, -3.0, 0.0));
            o.solid(ball(6.0).at(5.5, 4.0, 0.0));
            o.solid(oval(5.4, 4.6).at(1.0, 0.8, 1.0).tint(T::Green, |_| true));
        }
        "Fusion Subtract" => {
            o.body(ball(10.0));
            o.solid(ball(5.0).map(|p| vec3(p.x + 1.5, p.y * 0.8 + 6.0, p.z + 4.0)).tint(T::Green, |_| true));
            o.minus(27.0, 5.0);
        }
        "Fusion Intersect" => {
            o.arc((11.5, 16.0), (9.5, 9.5), 0.0, TAU, GREY, 1.3);
            o.arc((20.5, 16.0), (9.5, 9.5), 0.0, TAU, GREY, 1.3);
            o.solid(oval(4.6, 7.8).tint(T::Green, |_| true));
        }
        "Solid Drill" => {
            o.body(cube(15.0).at(0.0, -2.0, 0.0));
            o.solid(can(3.8, 13.0).at(0.0, 9.0, 0.0).tint(T::Green, |_| true));
        }
        "Axis Drill" => {
            o.body(cube(16.0).at(0.0, -2.0, 0.0));
            let q = [vec3(-4.0, 6.0, 4.0), vec3(4.0, 6.0, 4.0), vec3(4.0, 6.0, -4.0), vec3(-4.0, 6.0, -4.0)].map(at);
            o.poly(&q, GREEN);
            o.arrow((16.0, 0.5), (16.0, 10.0), WHITE);
        }
        "Stencil" => {
            o.body(cube(17.0));
            let star: Vec<P> = (0..=10).map(|i| (i as f32 / 10.0 * TAU, if i % 2 == 0 { 5.8 } else { 2.6 })).map(|(a, r)| at(vec3(a.sin() * r, 8.5, a.cos() * r))).collect();
            o.line(&star, GREEN, 1.8);
        }
        // ---- surfaces
        "Subdivision Surface" => {
            let l = cube(20.0);
            o.solid(ball(9.6).tint(T::Green, |_| true));
            for (a, b) in l.f.iter().flat_map(|f| (0..4).map(|k| (f.0[k], f.0[(k + 1) % 4]))).filter(|e| e.0 < e.1) {
                o.line(&[at(l.v[a]), at(l.v[b])], WHITE.gamma_multiply(0.75), 1.0);
            }
        }
        "Freeze Subdivision" => {
            o.body(ball(10.0).lined());
            for i in 0..3 {
                let a = i as f32 / 3.0 * PI + 0.5;
                o.line(&[(25.5 - 4.6 * a.cos(), 7.0 - 4.6 * a.sin()), (25.5 + 4.6 * a.cos(), 7.0 + 4.6 * a.sin())], GREEN, 1.7);
            }
        }
        "Subdivide SDS" => o.body(oval(10.5, 9.5).tint(T::Green, |c| c.x > 0.3).lined()),
        "Subdivide Faceted" => o.body(boxy(Vec3::splat(15.0), [3; 3]).tint(T::Green, |c| c.z < 7.0 && c.y < 7.0).lined()),
        "Subdivide Smooth" => o.body(boxy(Vec3::splat(16.0), [4; 3]).map(|p| p.lerp(p.normalize_or_zero() * 10.0, 0.45)).tint(T::Green, |c| c.x > 6.5 && c.y.abs() < 7.0).lined()),
        "UnSubdivide" => {
            o.solid(sheet(24.0, 4).tint(T::Green, |c| c.x > 0.0));
            o.minus(26.0, 5.0);
        }
        "Make Polygon" => {
            let l = [(6.0, 12.0), (16.0, 4.0), (27.0, 11.0), (23.0, 26.0), (9.0, 27.0)];
            o.poly(&l, GREEN);
            l.into_iter().for_each(|p| o.dot(p, WHITE));
        }
        "Close Holes" | "Curve Fill" => {
            let r = if name == "Close Holes" { 7.0 } else { 12.5 };
            let l: Vec<P> = (0..18).map(|i| i as f32 / 18.0 * TAU).map(|a| at(vec3(a.cos() * r, 0.0, a.sin() * r))).collect();
            if name == "Close Holes" {
                o.solid(sheet(25.0, 1));
            }
            o.poly(&l, GREEN);
            if name == "Curve Fill" {
                let l: Vec<P> = l.iter().chain([&l[0]]).copied().collect();
                o.line(&l, WHITE, 1.8);
            }
        }
        "Fix Black Dots" => {
            o.solid(sheet(24.0, 3));
            [vec3(-4.0, 0.0, 4.0), vec3(4.0, 0.0, 0.0), vec3(0.0, 0.0, -6.0)].into_iter().for_each(|p| o.disc(at(p), 2.2, INK));
            o.line(&[(19.0, 21.0), (23.0, 26.0), (29.0, 15.0)], GREEN, 2.6);
        }
        "Edge Zip" => {
            o.poly(&[(3.0, 5.0), (13.0, 5.0), (13.0, 14.0), (15.5, 28.0), (3.0, 28.0)], hex(0xa9bfd3));
            o.poly(&[(19.0, 5.0), (29.0, 5.0), (29.0, 28.0), (16.5, 28.0), (19.0, 14.0)], hex(0xa9bfd3));
            (0..4).for_each(|i| o.line(&[(13.0, 17.0 + i as f32 * 3.0), (19.0, 17.0 + i as f32 * 3.0)], GREEN, 1.6));
            o.dot((16.0, 13.0), GREEN);
        }
        "Automatic Retopology" => o.body(ball(10.5).lined().tint(T::Green, |c| ((c.y + 20.0) / 3.4) as i32 % 2 == 0)),
        "Reduction" => {
            let l: Vec<P> = (0..=4).map(|i| (i as f32 / 4.0 - 0.5) * PI).map(|a| (10.0 * a.cos(), 10.0 * a.sin())).collect();
            o.body(lathe(&l, 7).lined());
            o.minus(27.0, 5.0);
        }
        // ---- points
        "Vertex Bevel" => {
            o.body(cube(16.0));
            let c = vec3(8.0, 8.0, 8.0);
            let l = [c - Vec3::X * 7.0, c - Vec3::Y * 7.0, c - Vec3::Z * 7.0].map(at);
            o.poly(&l, GREEN);
            l.into_iter().for_each(|p| o.dot(p, WHITE));
        }
        "Vertex Extrude" => {
            o.solid(sheet(23.0, 3).at(0.0, -5.0, 0.0));
            o.solid(boxy(vec3(7.0, 13.0, 7.0), [1; 3]).map(|p| if p.y > 0.0 { vec3(0.0, p.y, 0.0) } else { p }).at(0.0, 1.5, 0.0).tint(T::Green, |_| true));
            o.dot(at(vec3(0.0, 8.0, 0.0)), WHITE);
        }
        "Merge Vertices" => {
            let l = [(5.0, 6.0), (27.0, 7.0), (25.0, 27.0), (6.0, 26.0)];
            l.into_iter().for_each(|p| o.arrow(p, (16.0 + (p.0 - 16.0) * 0.25, 16.0 + (p.1 - 16.0) * 0.25), GREY));
            l.into_iter().for_each(|p| o.dot(p, WHITE));
            o.dot(mid, GREEN);
        }
        "Weld" => {
            o.poly(&[(3.0, 6.0), (14.0, 12.0), (3.0, 27.0)], hex(0xa9bfd3));
            o.poly(&[(29.0, 6.0), (22.0, 20.0), (29.0, 27.0)], hex(0xa9bfd3));
            o.arrow((14.0, 12.0), (21.0, 19.0), GREEN);
            o.dot((14.0, 12.0), WHITE);
            o.dot((22.0, 20.0), GREEN);
        }
        "Tear" => {
            o.poly(&[(3.0, 4.0), (14.0, 4.0), (16.0, 13.0), (11.0, 28.0), (3.0, 28.0)], hex(0xa9bfd3));
            o.poly(&[(17.0, 4.0), (29.0, 4.0), (29.0, 28.0), (21.0, 28.0), (16.0, 13.0)], hex(0xa9bfd3));
            o.line(&[(11.0, 28.0), (16.0, 13.0), (21.0, 28.0)], GREEN, 2.0);
            o.dot((16.0, 13.0), GREEN);
        }
        "Slide" => {
            o.solid(sheet(24.0, 3));
            o.line(&[vec3(-1.0, 0.0, 12.0), vec3(-1.0, 0.0, -12.0)].map(at), GREEN, 2.2);
            let p = at(vec3(-1.0, 0.0, 0.0));
            o.arrow(p, at(vec3(11.0, 0.0, 0.0)), WHITE);
            o.arrow(p, at(vec3(-13.0, 0.0, 0.0)), WHITE);
        }
        "Split Polygon" => {
            o.poly(&[(5.0, 6.0), (27.0, 6.0), (27.0, 26.0), (5.0, 26.0)], hex(0xa9bfd3));
            o.line(&[(5.0, 26.0), (27.0, 6.0)], GREEN, 2.0);
            o.dot((5.0, 26.0), GREEN);
            o.dot((27.0, 6.0), GREEN);
        }
        "Split Off" => {
            o.solid(boxy(vec3(11.0, 15.0, 15.0), [1; 3]).at(-5.0, 0.0, 0.0));
            o.solid(boxy(vec3(2.0, 15.0, 15.0), [1; 3]).at(9.0, 0.0, 0.0).tint(T::Green, |_| true));
        }
        "Join" | "Join Averaged" => {
            let to = if name == "Join" { (25.0, 9.0) } else { mid };
            let (a, b) = ((7.0, 23.0), (25.0, 9.0));
            o.dash(a, b, GREY);
            if name == "Join" {
                o.arrow(a, (21.0, 12.0), WHITE);
            } else {
                o.arrow(a, (12.0, 19.0), WHITE);
                o.arrow(b, (20.0, 13.0), WHITE);
                o.dot(b, WHITE);
            }
            o.dot(a, WHITE);
            o.dot(to, GREEN);
        }
        "Collapse" => {
            o.frame(5.0, 5.0, 22.0, 22.0, GREY);
            [(5.0, 5.0), (27.0, 5.0), (27.0, 27.0), (5.0, 27.0)].into_iter().for_each(|p| o.arrow(p, (16.0 + (p.0 - 16.0) * 0.3, 16.0 + (p.1 - 16.0) * 0.3), WHITE));
            o.dot(mid, GREEN);
        }
        "Remove" => {
            o.poly(&[(4.0, 7.0), (28.0, 7.0), (28.0, 25.0), (4.0, 25.0)], hex(0xa9bfd3));
            o.dash((16.0, 7.0), (16.0, 25.0), RED);
            o.minus(16.0, 16.0);
        }
        "Delete" => {
            o.line(&[(6.0, 8.0), (26.0, 8.0)], WHITE, 2.2);
            o.line(&[(13.0, 8.0), (13.0, 5.0), (19.0, 5.0), (19.0, 8.0)], WHITE, 1.6);
            o.line(&[(8.0, 11.0), (9.5, 28.0), (22.5, 28.0), (24.0, 11.0)], WHITE, 2.0);
            [13.0, 16.0, 19.0].into_iter().for_each(|x| o.line(&[(x, 13.0), (x, 25.0)], GREY, 1.4));
        }
        "Add Point" => {
            o.line(&[(4.0, 25.0), (28.0, 9.0)], hex(0xb9cbdf), 2.2);
            o.dot((4.0, 25.0), WHITE);
            o.dot((28.0, 9.0), WHITE);
            o.dot((16.0, 17.0), GREEN);
            o.plus(12.0, 7.0);
        }
        // ---- edges
        "Edge Bevel" | "Edge Chamfer" | "Rounded Edge" => {
            let k = if name == "Edge Chamfer" { 1 } else { 5 };
            let (s, r) = (8.0, 7.5);
            let l: Vec<P> = (0..=k).map(|i| i as f32 / k as f32 * PI / 2.0).map(|a| (s - r + r * a.sin(), s - r + r * a.cos())).collect();
            let mut c = Solid::default();
            let mut top = vec![(-s, -s), (-s, s)];
            top.extend(&l);
            top.push((s, -s));
            // The outline lies in X and Y and runs back along Z.
            let q = |p: P, z: f32| vec3(p.0, p.1, z);
            c.face(&top.iter().rev().map(|p| q(*p, s)).collect::<Vec<_>>(), T::Steel);
            c.face(&top.iter().map(|p| q(*p, -s)).collect::<Vec<_>>(), T::Steel);
            for i in 0..top.len() {
                let (a, b) = (top[i], top[(i + 1) % top.len()]);
                let t = if (2..2 + k).contains(&i) { T::Green } else { T::Steel };
                c.face(&[q(a, s), q(b, s), q(b, -s), q(a, -s)], t);
            }
            o.body(c);
        }
        "Edge Extrude" => {
            o.body(cube(14.0).at(-1.0, -4.0, 0.0));
            let l = [vec3(6.0, 3.0, 7.0), vec3(6.0, 3.0, -7.0), vec3(12.0, 10.0, -7.0), vec3(12.0, 10.0, 7.0)].map(at);
            o.poly(&l, GREEN);
            o.line(&[l[2], l[3]], WHITE, 1.8);
        }
        "Edge Extend" => {
            o.solid(sheet(14.0, 1).at(-6.0, 0.0, 0.0));
            o.solid(sheet(14.0, 1).map(|p| vec3(p.x * 0.7, p.y, p.z)).at(6.0, 0.0, 0.0).tint(T::Green, |_| true));
            o.arrow(at(vec3(5.0, 0.0, 0.0)), at(vec3(17.0, 0.0, 0.0)), WHITE);
        }
        "Edge Relax" => {
            o.solid(sheet(24.0, 3));
            o.line(&[vec3(-12.0, 0.0, 0.0), vec3(-6.0, 0.0, 5.0), vec3(0.0, 0.0, -4.0), vec3(6.0, 0.0, 4.0), vec3(12.0, 0.0, 0.0)].map(at), GREY, 1.4);
            o.soft(&[vec3(-12.0, 0.0, 0.0), vec3(-4.0, 0.0, 1.4), vec3(4.0, 0.0, 0.4), vec3(12.0, 0.0, 0.0)].map(at), GREEN, 2.4);
        }
        "Grow Quads" => {
            o.solid(sheet(24.0, 3).tint(T::Green, |c| c.x > 4.0 || c.z < -4.0));
            o.arrow(at(vec3(0.0, 0.0, 4.0)), at(vec3(13.0, 0.0, 4.0)), WHITE);
        }
        "Fill Quads" => {
            o.solid(sheet(24.0, 4).tint(T::Green, |c| c.x.abs() < 6.0 && c.z.abs() < 6.0));
        }
        "Subdivide Edges" => {
            o.line(&[(4.0, 26.0), (28.0, 6.0)], hex(0xb9cbdf), 2.2);
            (0..5).for_each(|i| o.dot((4.0 + 6.0 * i as f32, 26.0 - 5.0 * i as f32), if i % 4 == 0 { WHITE } else { GREEN }));
        }
        "Unbevel" => {
            o.line(&[(4.0, 27.0), (4.0, 14.0), (14.0, 5.0), (28.0, 5.0)], GREY, 1.8);
            o.line(&[(4.0, 14.0), (4.0, 5.0), (14.0, 5.0)], GREEN, 2.4);
            o.arrow((16.0, 17.0), (7.0, 8.0), WHITE);
        }
        "Edges to Curves" => {
            o.solid(cube(12.0).at(-3.0, -1.0, 0.0));
            o.soft(&[(6.0, 12.0), (15.0, 5.0), (22.0, 10.0), (29.0, 5.0)], GREEN, 2.2);
            o.dot((6.0, 12.0), GREEN);
            o.dot((29.0, 5.0), GREEN);
        }
        "Spin Edge" => {
            o.poly(&[(6.0, 6.0), (26.0, 6.0), (26.0, 26.0), (6.0, 26.0)], hex(0xa9bfd3));
            o.dash((6.0, 26.0), (26.0, 6.0), INK);
            o.line(&[(6.0, 6.0), (26.0, 26.0)], GREEN, 2.0);
            o.swing(mid, (5.5, 5.5), -0.9, 0.6, WHITE);
        }
        // ---- polygons
        "Merge Polygons" => {
            o.solid(sheet(24.0, 1).tint(T::Green, |_| true));
            o.dash(at(vec3(0.0, 0.0, 12.0)), at(vec3(0.0, 0.0, -12.0)), WHITE);
            o.dash(at(vec3(12.0, 0.0, 0.0)), at(vec3(-12.0, 0.0, 0.0)), WHITE);
        }
        "Triple" | "Triple Fan" | "Quadruple" => {
            let l = [(16.0, 4.0), (28.0, 13.0), (23.5, 27.0), (8.5, 27.0), (4.0, 13.0)];
            if name == "Triple Fan" {
                o.poly(&l, hex(0xa9bfd3));
                o.line(&[l[2], l[0], l[3]], GREEN, 1.8);
                o.dot(l[0], GREEN);
            } else {
                o.poly(&[(5.0, 6.0), (27.0, 6.0), (27.0, 26.0), (5.0, 26.0)], hex(0xa9bfd3));
                if name == "Triple" {
                    o.line(&[(5.0, 26.0), (27.0, 6.0)], GREEN, 2.0);
                } else {
                    o.dash((5.0, 26.0), (27.0, 6.0), GREY);
                    o.frame(5.0, 6.0, 22.0, 20.0, GREEN);
                }
            }
        }
        "Flip" => {
            o.solid(sheet(22.0, 1));
            o.arrow(at(Vec3::ZERO), (16.0, 2.0), GREY);
            o.arrow(at(Vec3::ZERO), (16.0, 30.0), GREEN);
        }
        "Align Polygons" => {
            o.solid(sheet(24.0, 2));
            for (x, z) in [(-6.0, -6.0), (6.0, -6.0), (-6.0, 6.0), (6.0, 6.0)] {
                let p = at(vec3(x, 0.0, z));
                o.arrow(p, (p.0, p.1 - 10.0), GREEN);
            }
        }
        "Flatten Ngons" => {
            let h = |r: f32, y: f32| (0..6).map(move |i| i as f32 / 6.0 * TAU).map(move |a| vec3(a.cos() * r, y, a.sin() * r)).map(at).collect::<Vec<P>>();
            o.poly(&h(11.0, -5.0), GREEN);
            let l: Vec<P> = (0..=6).map(|i| (i as f32 / 6.0 * TAU, i % 2)).map(|(a, k)| at(vec3(a.cos() * 11.0, 5.0 + k as f32 * 4.0, a.sin() * 11.0))).collect();
            o.line(&l, GREY, 1.4);
            o.arrow((16.0, 9.0), (16.0, 20.0), WHITE);
        }
        "Set Material..." => {
            o.body(ball(10.0).tint(T::Green, |c| c.x * 0.6 + c.z * 0.8 > 1.0));
            o.disc((25.0, 7.0), 4.4, RED);
            o.disc((23.6, 5.6), 1.3, WHITE);
        }
        "Set Part" => o.body(boxy(Vec3::splat(15.0), [2; 3]).tint(T::Green, |c| c.y > 0.0 && c.x < 0.0).lined()),
        // ---- curves
        "Make Open" | "Make Closed" => {
            let open = name == "Make Open";
            let e = if open { 5.0 } else { TAU - 0.6 };
            o.arc(mid, (11.0, 9.0), -0.6, e - 0.6, if open { GREEN } else { hex(0xb9cbdf) }, 2.0);
            if !open {
                o.arc(mid, (11.0, 9.0), -1.4, -0.5, GREEN, 2.6);
            }
            o.dot((16.0 + 11.0 * 0.825, 16.0 - 9.0 * 0.565), WHITE);
            o.dot((16.0 + 11.0 * (e - 0.6).cos(), 16.0 + 9.0 * (e - 0.6).sin()), WHITE);
        }
        "Reverse Curve" => {
            o.soft(&CURVE, hex(0xb9cbdf), 1.8);
            o.dot(CURVE[2], WHITE);
            o.swing((14.0, 21.0), (7.0, 5.0), 0.4, 3.9, GREEN);
        }
        "Offset Curve" => {
            o.soft(&[(4.0, 26.0), (9.0, 14.0), (20.0, 12.0), (28.0, 20.0)], hex(0xb9cbdf), 1.8);
            o.soft(&[(3.0, 17.0), (8.0, 6.0), (21.0, 4.0), (29.0, 11.0)], GREEN, 2.2);
        }
        "Convert to Curve" | "Convert to Bezier" | "Convert to B-Spline" => {
            let base = draw(name.trim_start_matches("Convert to "))?;
            o.s.extend(base);
            o.swing((22.0, 7.0), (5.0, 4.0), 2.8, 6.0, WHITE);
        }
        // ---- selecting
        "All" => o.field(|_, _| T::Green),
        "None" => o.field(|_, _| T::Steel),
        "Invert" => o.field(|i, j| if (1..3).contains(&i) && (1..3).contains(&j) { T::Steel } else { T::Green }),
        "Connected" | "Invert Connected" => {
            let f = name == "Connected";
            for (x, y, c) in [(3.0, 5.0, if f { GREEN } else { hex(0x9db2c6) }), (17.0, 15.0, if f { hex(0x9db2c6) } else { GREEN })] {
                (0..4).for_each(|k| o.rect(x + (k % 2) as f32 * 6.4, y + (k / 2) as f32 * 6.4, 5.8, 5.8, c));
            }
            if !f {
                o.dot((9.0, 11.0), WHITE);
            }
        }
        "Grow" | "Shrink" => {
            o.field(|i, j| if (1..3).contains(&i) && (1..3).contains(&j) { T::Green } else { T::Steel });
            for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let (a, b) = ((16.0 + x * 5.0, 16.0 + y * 5.0), (16.0 + x * 14.0, 16.0 + y * 14.0));
                if name == "Grow" { o.arrow(a, b, WHITE) } else { o.arrow(b, a, WHITE) }
            }
        }
        "Loop" => {
            o.field(|_, _| T::Steel);
            o.line(&[(15.9, 3.0), (15.9, 29.0)], GREEN, 3.0);
        }
        "Ring" => {
            o.field(|_, _| T::Steel);
            (0..5).for_each(|i| o.line(&[(4.3 + i as f32 * 5.8, 9.6), (4.3 + i as f32 * 5.8, 16.0)], GREEN, 3.0));
        }
        "Previous Loop" | "Next Loop" => {
            o.field(|_, _| T::Steel);
            let k = if name == "Next Loop" { 1.0 } else { -1.0 };
            o.line(&[(15.9 - k * 5.8, 3.0), (15.9 - k * 5.8, 29.0)], hex(0x6fa58b), 2.4);
            o.line(&[(15.9 + k * 5.8, 3.0), (15.9 + k * 5.8, 29.0)], GREEN, 3.0);
            o.arrow((15.9 - k * 5.0, 16.0), (15.9 + k * 5.4, 16.0), WHITE);
        }
        "Boundary" => {
            o.field(|_, _| T::Steel);
            o.line(&[(4.2, 4.2), (27.6, 4.2), (27.6, 27.6), (4.2, 27.6), (4.2, 3.0)], GREEN, 2.8);
        }
        "Between" => {
            o.field(|i, j| if j == 1 && i > 0 && i < 3 { T::Pale } else { T::Steel });
            o.line(&[(7.2, 13.0), (24.6, 13.0)], GREEN, 1.8);
            o.dot((7.2, 13.0), GREEN);
            o.dot((24.6, 13.0), GREEN);
        }
        "More" => {
            o.field(|i, j| if j == 1 && i % 2 == 0 { T::Green } else { T::Steel });
            o.arrow((8.0, 24.0), (20.0, 24.0), WHITE);
            o.plus(26.0, 24.0);
        }
        "Less" => {
            o.field(|i, j| if j == 1 && i == 0 { T::Green } else if j == 1 && i == 2 { T::Pale } else { T::Steel });
            o.arrow((20.0, 24.0), (8.0, 24.0), WHITE);
            o.minus(26.0, 24.0);
        }
        "Symmetrical" => {
            o.field(|i, j| if j == 1 && i == 0 { T::Green } else if j == 1 && i == 3 { T::Pale } else { T::Steel });
            o.dash((15.9, 2.0), (15.9, 30.0), WHITE);
        }
        "From Falloff" => {
            for i in 0..4 {
                for j in 0..4 {
                    o.rect(4.6 + i as f32 * 5.8, 4.6 + j as f32 * 5.8, 5.2, 5.2, mix(GREEN, hex(0x9db2c6), i as f32 / 3.0));
                }
            }
        }
        "Coplanar / Colinear" => {
            for (x, y) in [(-8.0, 0.0), (0.0, 5.0), (8.0, 0.0)] {
                o.solid(boxy(vec3(8.0, 8.0 + y, 13.0), [1; 3]).at(x, y / 2.0 - 2.0, 0.0).tint(T::Green, |c| c.y > 1.5 && y == 0.0));
            }
        }
        "Sharp Edges" => {
            o.body(cube(15.0));
            let q = |x: f32, y: f32, z: f32| at(vec3(x, y, z) * 7.5);
            o.line(&[q(-1.0, 1.0, 1.0), q(1.0, 1.0, 1.0), q(1.0, 1.0, -1.0)], GREEN, 2.2);
            o.line(&[q(1.0, 1.0, 1.0), q(1.0, -1.0, 1.0)], GREEN, 2.2);
        }
        "Convert to Vertices" | "Convert to Edges" | "Convert to Polygons" | "Vertices" | "Edges" | "Polygons" => {
            let l = [(7.0, 6.0), (26.0, 9.0), (24.0, 26.0), (6.0, 25.0)];
            o.poly(&l, if name.ends_with("Polygons") { GREEN } else { hex(0x9db2c6) });
            if name.ends_with("Edges") {
                o.line(&[l[0], l[1], l[2], l[3], l[0]], GREEN, 3.0);
            }
            if name.ends_with("Vertices") {
                l.into_iter().for_each(|p| o.dot(p, GREEN));
            }
            if name.starts_with("Convert") {
                o.arrow((1.0, 15.5), (16.0, 15.5), WHITE);
            }
        }
        "Materials" => o.solid(ball(10.0)),
        "Items" => o.solid(cube(14.0)),
        "Store Selection" => {
            o.field(|i, j| if i < 2 && j < 2 { T::Green } else { T::Steel });
            o.poly(&[(17.0, 14.0), (28.0, 14.0), (28.0, 30.0), (22.5, 25.0), (17.0, 30.0)], hex(0xe8c15a));
        }
        "Unhide" => o.eye(GREEN),
        "Hide Selected" => {
            o.eye(GREY);
            o.line(&[(6.0, 27.0), (26.0, 5.0)], RED, 2.4);
        }
        "Hide Unselected" => {
            o.eye(GREY);
            o.frame(3.0, 5.0, 26.0, 22.0, RED);
            o.dot(mid, GREEN);
        }
        "Invert Hidden" => {
            o.eye(WHITE);
            o.swing(mid, (12.0, 12.0), 3.7, 5.6, GREEN);
            o.swing(mid, (12.0, 12.0), 0.6, 2.4, GREEN);
        }
        // ---- texture maps
        "Planar Projection" => {
            o.solid(boxy(vec3(13.0, 8.0, 13.0), [1; 3]).at(0.0, -6.0, 0.0));
            o.solid(sheet(17.0, 2).at(0.0, 9.0, 0.0).tint(T::Green, |_| true));
            o.arrow((27.5, 10.0), (27.5, 22.0), WHITE);
        }
        "Cubic Projection" => {
            for (x, y) in [(0, 1), (1, 0), (1, 1), (1, 2), (2, 1), (3, 1)] {
                let (x, y) = (3.0 + x as f32 * 6.6, 6.0 + y as f32 * 6.6);
                o.poly(&[(x, y), (x + 6.6, y), (x + 6.6, y + 6.6), (x, y + 6.6)], if x > 9.0 && x < 10.0 { GREEN } else { hex(0xa9bfd3) });
            }
        }
        "Cylindrical Projection" => {
            o.body(can(6.0, 17.0));
            o.arc((16.0, 16.0), (12.0, 5.0), 0.0, PI, GREEN, 2.0);
            o.arc((16.0, 11.0), (12.0, 5.0), 0.0, PI, GREEN, 2.0);
            o.line(&[(4.0, 11.0), (4.0, 16.0)], GREEN, 2.0);
            o.line(&[(28.0, 11.0), (28.0, 16.0)], GREEN, 2.0);
        }
        "Spherical Projection" => {
            o.solid(ball(10.0));
            for r in [4.0, 8.5] {
                o.arc(mid, (r, 11.0), 0.0, TAU, GREEN, 1.4);
            }
            [-5.0, 0.0, 5.0].into_iter().for_each(|y: f32| { o.arc((16.0, 16.0 + y), ((100.0 - y * y).sqrt(), 2.5), 0.0, PI, GREEN, 1.4); });
        }
        "Atlas Map" | "Pack UVs" => {
            o.rect(3.0, 3.0, 26.0, 26.0, hex(0x3c454e));
            let c = if name == "Atlas Map" { [GREEN, hex(0xa9bfd3), hex(0xe8c15a), PINK] } else { [GREEN; 4] };
            o.isle(&[(4.5, 4.5), (15.0, 4.5), (15.0, 15.0), (4.5, 15.0)], c[0]);
            o.isle(&[(17.0, 4.5), (27.5, 4.5), (27.5, 11.0), (17.0, 11.0)], c[1]);
            o.isle(&[(17.0, 13.0), (27.5, 13.0), (27.5, 27.5), (17.0, 27.5)], c[2]);
            o.isle(&[(4.5, 17.0), (15.0, 17.0), (15.0, 27.5), (4.5, 27.5)], c[3]);
        }
        "Unwrap" => {
            o.body(ball(6.5).at(-8.0, 5.0, 0.0));
            for i in 0..4 {
                let x = 14.5 + i as f32 * 4.4;
                let l: Vec<P> = (0..=6).map(|k| k as f32 / 6.0 * PI).map(|a| (x + 2.1 * a.sin(), 21.0 - 7.5 * a.cos())).collect();
                let r: Vec<P> = l.iter().rev().map(|p| (2.0 * x - p.0, p.1)).collect();
                o.poly(&[&l[..], &r[1..6]].concat(), GREEN);
            }
            o.swing((15.0, 12.0), (8.0, 8.0), -1.8, -0.5, WHITE);
        }
        "Fit UVs" => {
            o.frame(3.0, 3.0, 26.0, 26.0, GREY);
            o.isle(&[(11.0, 11.0), (21.0, 11.0), (21.0, 21.0), (11.0, 21.0)], GREEN);
            [(4.5, 4.5), (27.5, 4.5), (27.5, 27.5), (4.5, 27.5)].into_iter().for_each(|p: P| o.arrow((16.0 + (p.0 - 16.0) * 0.35, 16.0 + (p.1 - 16.0) * 0.35), p, WHITE));
        }
        "Flip U" | "Flip V" => {
            let u = name == "Flip U";
            let q = |x: f32, y: f32| if u { (x, y) } else { (y, x) };
            o.poly(&[q(4.0, 27.0), q(14.0, 27.0), q(14.0, 7.0)], hex(0xa9bfd3));
            o.poly(&[q(28.0, 27.0), q(18.0, 27.0), q(18.0, 7.0)], GREEN);
            o.dash(q(16.0, 2.0), q(16.0, 30.0), WHITE);
            o.letter(&name[5..], if u { 4.0 } else { 24.0 }, 4.0, WHITE);
        }
        "Rotate 90" => {
            o.poly(&[(9.0, 13.0), (20.0, 13.0), (20.0, 28.0), (9.0, 28.0)], hex(0xa9bfd3));
            o.swing((14.0, 16.0), (12.0, 11.0), -2.3, -0.1, GREEN);
        }
        "Relax UVs" => {
            let q = |i: i32, j: i32| -> P { (4.0 + i as f32 * 8.0, 4.0 + j as f32 * 8.0) };
            for j in 0..4 {
                for i in 0..4 {
                    let b = |p: P, k: f32| (p.0 + (p.1 * 0.9 + k).sin() * 1.6, p.1 + (p.0 * 0.8 + k).cos() * 1.6);
                    let f = |i: i32, j: i32| if i < 2 { b(q(i, j), 1.0) } else { q(i, j) };
                    let c = if i < 2 { hex(0xb9cbdf) } else { GREEN };
                    if i < 3 {
                        o.line(&[f(i, j), f(i + 1, j)], c, 1.5);
                    }
                    if j < 3 {
                        o.line(&[f(i, j), f(i, j + 1)], c, 1.5);
                    }
                }
            }
        }
        "Sew Selected" => {
            o.poly(&[(3.0, 5.0), (13.0, 5.0), (13.0, 27.0), (3.0, 27.0)], hex(0xa9bfd3));
            o.poly(&[(19.0, 5.0), (29.0, 5.0), (29.0, 27.0), (19.0, 27.0)], hex(0xa9bfd3));
            (0..4).for_each(|i| o.line(&[(10.0, 8.0 + i as f32 * 5.0), (22.0, 10.5 + i as f32 * 5.0)], GREEN, 1.8));
        }
        "Clear UVs" => {
            o.frame(3.0, 3.0, 20.0, 20.0, GREY);
            o.isle(&[(6.0, 6.0), (19.0, 8.0), (15.0, 19.0), (7.0, 17.0)], hex(0xa9bfd3));
            o.cross(25.0, 25.0);
        }
        "Checker Texture" => o.check(6.0, 6.0, 20.0),
        "New Texture" => {
            o.check(4.0, 8.0, 19.0);
            o.plus(26.0, 7.0);
        }
        "Load Texture..." => {
            o.check(4.0, 10.0, 18.0);
            o.arrow((26.0, 3.0), (17.0, 16.0), GREEN);
        }
        "Save Texture..." => {
            o.check(4.0, 10.0, 18.0);
            o.arrow((16.0, 17.0), (28.0, 4.0), GREEN);
        }
        "Remove Texture" => {
            o.check(4.0, 4.0, 18.0);
            o.cross(25.0, 25.0);
        }
        // ---- skeletons and links
        "Skeleton" => {
            o.bone((7.0, 27.0), (12.0, 15.0), hex(0xa9bfd3));
            o.bone((12.0, 15.0), (25.0, 5.0), GREEN);
        }
        "Mirror Joints" => {
            o.bone((12.0, 27.0), (4.0, 6.0), hex(0xa9bfd3));
            o.bone((20.0, 27.0), (28.0, 6.0), GREEN);
            o.dash((16.0, 2.0), (16.0, 30.0), WHITE);
        }
        "Bind Mesh" | "Unbind Mesh" => {
            let l: Vec<Vec3> = (0..=10).map(|i| i as f32 / 10.0).map(|t| vec3(t * t * 9.0 - 5.0, t * 19.0 - 9.5, 0.0)).collect();
            o.solid(pipe(&l, 5.0));
            o.bone((12.0, 26.0), (14.0, 15.0), GREEN);
            o.bone((14.0, 15.0), (19.0, 6.0), GREEN);
            if name.starts_with('U') {
                o.cross(26.0, 25.0);
            }
        }
        "Parent" | "Unparent" => {
            o.solid(cube(8.0).at(-5.0, 7.0, 0.0));
            o.solid(cube(6.5).at(7.0, -5.0, 0.0).tint(T::Green, |_| true));
            o.line(&[(11.0, 16.5), (11.0, 24.0), (15.0, 24.0)], WHITE, 1.6);
            if name == "Unparent" {
                o.cross(9.0, 26.0);
            }
        }
        "New Group" => {
            o.poly(&[(3.0, 8.0), (12.0, 8.0), (14.0, 11.0), (26.0, 11.0), (26.0, 27.0), (3.0, 27.0)], hex(0xe0c884));
            o.plus(26.0, 8.0);
        }
        "Match Position" | "Match Rotation" | "Match Scale" => {
            let (a, s) = (if name.ends_with("Rotation") { 0.5 } else { 0.0 }, if name.ends_with("Scale") { 6.0 } else { 9.0 });
            o.solid(cube(9.0).at(7.0, 1.0, 0.0));
            o.solid(cube(s).map(|p| turn(p, a)).at(-7.0, -1.0, 0.0).tint(T::Green, |_| true));
            match &name[6..] {
                "Position" => o.arrow((5.0, 7.0), (19.0, 4.0), WHITE),
                "Rotation" => o.swing((11.0, 10.0), (7.0, 5.0), 3.4, 6.0, WHITE),
                _ => {
                    o.arrow((8.0, 9.0), (2.0, 5.0), WHITE);
                    o.arrow((12.0, 9.0), (17.0, 3.0), WHITE);
                }
            }
        }
        "Item to Origin" => {
            o.line(&[(2.0, 23.0), (30.0, 23.0)], RED, 1.6);
            o.line(&[(10.0, 3.0), (10.0, 30.0)], LIME, 1.6);
            o.solid(cube(8.0).at(8.0, 6.0, 0.0));
            o.arrow((18.0, 13.0), (11.5, 21.5), WHITE);
            o.dot((10.0, 23.0), GREEN);
        }
        "Pivot to Center" => {
            o.solid(cube(14.0));
            o.arc(mid, (5.0, 5.0), 0.0, TAU, GREEN, 2.0);
            o.line(&[(8.0, 16.0), (24.0, 16.0)], GREEN, 1.4);
            o.line(&[(16.0, 8.0), (16.0, 24.0)], GREEN, 1.4);
        }
        "Freeze Transform" => {
            o.solid(cube(11.0).at(-2.0, -2.0, 0.0));
            for i in 0..3 {
                let a = i as f32 / 3.0 * PI + 0.5;
                let d = (6.0 * a.cos(), 6.0 * a.sin());
                o.line(&[(24.0 - d.0, 9.0 - d.1), (24.0 + d.0, 9.0 + d.1)], hex(0xa8dcff), 1.8);
            }
        }
        "Position Constraint" | "Rotation Constraint" | "Scale Constraint" | "Direction Constraint" | "Path Constraint" => {
            match &name[..3] {
                "Pos" => axes(o, 13.0, 0),
                "Rot" => rings(o, 12.0),
                "Sca" => axes(o, 13.0, 1),
                "Dir" => {
                    o.solid(cone(4.5, 10.0).map(|p| vec3(p.y - 8.0, p.x + 4.0, p.z)));
                    o.dash((14.0, 13.0), (27.0, 10.0), WHITE);
                    o.dot((28.0, 9.5), GREEN);
                }
                _ => {
                    o.soft(&[(3.0, 20.0), (10.0, 6.0), (20.0, 14.0), (29.0, 5.0)], GREEN, 2.0);
                    o.solid(cube(6.0).at(-3.0, 4.0, 0.0));
                }
            }
            chain(o, 23.0, 26.0);
        }
        // ---- time
        "Key All" | "Key Position" | "Key Rotation" | "Key Scale" => {
            o.key(14.0, 17.0, 10.0, hex(0xf0a030));
            let l = &name[4..5];
            if l == "A" { o.plus(26.0, 6.0) } else { o.letter(l, 24.0, 3.0, WHITE) }
        }
        "Delete Key" => {
            o.key(14.0, 15.0, 10.0, hex(0xa38a62));
            o.cross(25.0, 25.0);
        }
        "Next Key" => {
            o.key(8.0, 16.0, 6.0, hex(0xa38a62));
            o.arrow((14.0, 16.0), (29.0, 16.0), GREEN);
        }
        "Previous Key" => {
            o.key(24.0, 16.0, 6.0, hex(0xa38a62));
            o.arrow((18.0, 16.0), (3.0, 16.0), GREEN);
        }
        "First Frame" | "Last Frame" => {
            let k = |x: f32| if name == "First Frame" { x } else { 32.0 - x };
            o.poly(&[(k(24.0), 7.0), (k(24.0), 25.0), (k(10.0), 16.0)], WHITE);
            o.rect(k(8.0) - 1.5, 7.0, 3.0, 18.0, GREEN);
        }
        "Play" => o.poly(&[(9.0, 5.0), (26.0, 16.0), (9.0, 27.0)], GREEN),
        "Store Pose" => {
            o.disc((13.0, 7.0), 3.4, WHITE);
            for l in [[(13.0, 11.0), (13.0, 19.0), (8.0, 28.0)], [(13.0, 19.0), (18.0, 28.0), (18.0, 28.0)], [(4.0, 10.0), (13.0, 13.0), (22.0, 8.0)]] {
                o.line(&l, hex(0xb9cbdf), 2.4);
            }
            o.plus(26.0, 23.0);
        }
        // ---- pictures and lights
        "Render" | "Render Animation..." => {
            o.rect(3.0, 5.0, 26.0, 22.0, INK);
            o.rect(5.0, 7.0, 22.0, 18.0, hex(0x8fb0d0));
            o.solid(ball(6.5));
            if name != "Render" {
                for i in 0..6 {
                    o.rect(4.6 + i as f32 * 4.2, 4.0, 2.4, 2.4, WHITE);
                    o.rect(4.6 + i as f32 * 4.2, 25.6, 2.4, 2.4, WHITE);
                }
            }
        }
        "360 Picture" | "360 Stereo Picture" => {
            let l: &[f32] = if name == "360 Picture" { &[16.0] } else { &[9.0, 23.0] };
            let r = if l.len() == 1 { 11.0 } else { 6.6 };
            for x in l {
                o.solid(ball(r).at((x - 16.0) / YAW.cos(), (x - 16.0) * 0.33, 0.0));
                o.arc((*x, 16.0), (r * 0.45, r), 0.0, TAU, GREEN, 1.3);
                o.arc((*x, 16.0), (r, r * 0.35), 0.0, PI, GREEN, 1.3);
            }
        }
        "Side-by-Side Picture" => {
            for x in [2.5, 16.5] {
                o.rect(x, 8.0, 13.0, 16.0, hex(0x8fb0d0));
                o.frame(x, 8.0, 13.0, 16.0, INK);
                o.solid(cube(6.0).at((x - 9.5) / YAW.cos(), (x - 9.5) * 0.33, 0.0));
            }
        }
        "New Directional Light" => {
            o.disc(mid, 6.0, hex(0xffd766));
            for i in 0..8 {
                let a = i as f32 / 8.0 * TAU;
                o.line(&[(16.0 + 8.5 * a.cos(), 16.0 + 8.5 * a.sin()), (16.0 + 13.0 * a.cos(), 16.0 + 13.0 * a.sin())], hex(0xffd766), 2.0);
            }
        }
        "New Camera" => {
            o.poly(&[(4.0, 11.0), (20.0, 11.0), (20.0, 25.0), (4.0, 25.0)], hex(0xa9bfd3));
            o.poly(&[(20.0, 16.0), (28.0, 11.0), (28.0, 25.0), (20.0, 20.0)], hex(0x7f98b0));
            o.disc((9.0, 7.5), 3.5, hex(0xb9b9b9));
            o.disc((16.5, 7.5), 3.5, hex(0xb9b9b9));
        }
        "Background Constraint" => {
            o.solid(cube(13.0).at(0.0, -3.0, 0.0).tint(T::Green, |_| true));
            o.arrow((16.0, 2.0), (16.0, 12.0), WHITE);
        }
        "Export STL (3D print)..." => {
            o.solid(cube(11.0).at(-3.0, -3.0, 0.0));
            o.arrow((17.0, 13.0), (28.0, 5.0), WHITE);
        }
        "New Point Light" => {
            o.disc((16.0, 13.0), 8.0, hex(0xffd766));
            o.poly(&[(12.0, 19.0), (20.0, 19.0), (19.0, 27.0), (13.0, 27.0)], hex(0xb9b9b9));
            o.line(&[(13.0, 23.0), (19.4, 23.0)], INK, 1.0);
            o.disc((13.4, 10.4), 2.0, WHITE);
        }
        _ => {
            let b = name.strip_prefix('~')?;
            brush(o, b)?;
        }
    }
    Some(pic.s)
}

/// Brushes: the shape they leave behind, or the colour they put down.
fn brush(o: &mut Pic, b: &str) -> Option<()> {
    let steel = hex(0xb9cbdf);
    // The surface seen from the side.
    let side = |o: &mut Pic, l: &[P], c: Color32| {
        let l = smooth(l);
        o.strip(&l, &l.iter().map(|p| (p.0, 28.0)).collect::<Vec<_>>(), hex(0x8197ac));
        o.line(&l, c, 2.2);
    };
    let paint = |o: &mut Pic, c: Color32| {
        o.soft(&[(4.0, 25.0), (10.0, 21.0), (15.0, 26.0), (21.0, 22.0)], c, 5.0);
        o.line(&[(29.0, 3.0), (21.0, 13.0)], hex(0xc89a5a), 3.2);
        o.poly(&[(19.0, 11.5), (23.0, 15.0), (17.0, 21.0)], WHITE);
    };
    match b {
        "Push" => {
            side(o, &[(3.0, 21.0), (9.0, 20.0), (16.0, 11.0), (23.0, 20.0), (29.0, 21.0)], GREEN);
            o.arrow((16.0, 22.0), (16.0, 3.0), WHITE);
        }
        "Smooth" => {
            side(o, &[(3.0, 21.0), (12.0, 19.0), (20.0, 19.0), (29.0, 21.0)], GREEN);
            o.line(&[(3.0, 13.0), (8.0, 7.0), (12.0, 14.0), (17.0, 6.0), (22.0, 14.0), (28.0, 8.0)], steel, 1.4);
        }
        "Carve" => {
            side(o, &[(3.0, 13.0), (9.0, 14.0), (16.0, 23.0), (23.0, 14.0), (29.0, 13.0)], GREEN);
            o.arrow((16.0, 4.0), (16.0, 19.0), WHITE);
        }
        "Inflate" => {
            side(o, &[(3.0, 23.0), (8.0, 21.0), (9.0, 14.0), (16.0, 9.0), (23.0, 14.0), (24.0, 21.0), (29.0, 23.0)], GREEN);
            for (x, y) in [(-9.0, -5.0), (0.0, -7.0), (9.0, -5.0)] {
                o.arrow((16.0 + x * 0.6, 12.0 + y * 0.4), (16.0 + x * 1.2, 11.0 + y * 1.3), WHITE);
            }
        }
        "Clay" => {
            side(o, &[(3.0, 22.0), (29.0, 22.0)], steel);
            o.poly(&[(5.0, 21.0), (9.0, 16.0), (23.0, 16.0), (27.0, 21.0)], GREEN);
            o.poly(&[(9.0, 15.0), (12.0, 11.0), (20.0, 11.0), (23.0, 15.0)], GREEN);
        }
        "Flatten" => {
            side(o, &[(3.0, 22.0), (8.0, 17.0), (8.5, 16.8), (23.5, 16.8), (24.0, 17.0), (29.0, 22.0)], GREEN);
            o.arrow((16.0, 3.0), (16.0, 14.0), WHITE);
        }
        "Pinch" => {
            side(o, &[(3.0, 22.0), (13.0, 20.0), (16.0, 8.0), (19.0, 20.0), (29.0, 22.0)], GREEN);
            o.arrow((3.0, 13.0), (12.0, 13.0), WHITE);
            o.arrow((29.0, 13.0), (20.0, 13.0), WHITE);
        }
        "Smudge" => {
            side(o, &[(3.0, 22.0), (12.0, 20.0), (18.0, 12.0), (25.0, 13.0), (24.0, 19.0), (29.0, 22.0)], GREEN);
            o.arrow((8.0, 8.0), (26.0, 8.0), WHITE);
        }
        "Move" => {
            side(o, &[(3.0, 23.0), (10.0, 20.0), (16.0, 13.0), (22.0, 20.0), (29.0, 23.0)], GREEN);
            o.dot((16.0, 13.0), WHITE);
            o.arrow((16.0, 13.0), (27.0, 4.0), WHITE);
        }
        "Spin" => {
            side(o, &[(3.0, 21.0), (29.0, 21.0)], steel);
            o.swing((16.0, 15.0), (10.0, 6.0), 2.8, 8.4, GREEN);
        }
        "Scar" => {
            side(o, &[(3.0, 17.0), (11.0, 16.0), (13.5, 11.0), (16.0, 24.0), (18.5, 11.0), (21.0, 16.0), (29.0, 17.0)], GREEN);
        }
        "Fold" => side(o, &[(3.0, 14.0), (10.0, 12.0), (15.0, 15.0), (16.0, 25.0), (17.0, 15.0), (22.0, 12.0), (29.0, 14.0)], GREEN),
        "Emboss" => {
            side(o, &[(3.0, 21.0), (8.0, 21.0), (9.0, 13.0), (9.5, 12.8), (22.5, 12.8), (23.0, 13.0), (24.0, 21.0), (29.0, 21.0)], GREEN);
            o.arrow((16.0, 11.0), (16.0, 3.0), WHITE);
        }
        "Attenuate" => {
            o.line(&smooth(&[(3.0, 18.0), (9.0, 5.0), (16.0, 18.0), (23.0, 5.0), (29.0, 18.0)]), steel, 1.4);
            side(o, &[(3.0, 20.0), (9.0, 15.0), (16.0, 20.0), (23.0, 15.0), (29.0, 20.0)], GREEN);
        }
        "Smooth Mask" | "Scale Mask" | "Smooth Weight" | "Scale Weight" => {
            brush(o, b.split_once(' ')?.1)?;
            if b.starts_with("Smooth") {
                o.line(&smooth(&[(4.0, 27.0), (10.0, 22.0), (16.0, 27.0), (22.0, 22.0), (28.0, 27.0)]), WHITE, 1.8);
            } else {
                o.arrow((26.0, 6.0), (26.0, 26.0), WHITE);
            }
        }
        "Clone" => {
            for (x, c) in [(3.0, steel), (15.0, GREEN)] {
                o.poly(&[(x, 27.0), (x, 22.0), (x + 4.5, 20.0), (x + 3.5, 12.0), (x + 6.5, 9.0), (x + 9.5, 12.0), (x + 8.5, 20.0), (x + 13.0, 22.0), (x + 13.0, 27.0)], c);
            }
            o.arrow((8.0, 5.0), (24.0, 5.0), WHITE);
        }
        "Paint Line" => {
            o.line(&[(5.0, 26.0), (27.0, 6.0)], GREEN, 4.2);
            [(5.0, 26.0), (27.0, 6.0)].into_iter().for_each(|p| o.dot(p, WHITE));
        }
        "Paint Lasso" => {
            let l = smooth(&[(6.0, 18.0), (8.0, 7.0), (19.0, 4.0), (28.0, 11.0), (25.0, 23.0), (14.0, 27.0), (6.0, 18.0)]);
            o.poly(&l, GREEN);
            o.line(&l, WHITE, 1.4);
        }
        "Radial Gradient" => {
            for i in 0..9 {
                o.disc((16.0, 16.0), 13.0 - i as f32 * 1.5, mix(WHITE, GREEN, i as f32 / 8.0));
            }
        }
        "Mask" => {
            o.body(ball(10.5).tint(T::Ghost, |_| false));
            o.poly(&(0..14).map(|i| i as f32 / 14.0 * TAU).map(|a| (14.0 + 6.0 * a.cos(), 15.0 + 6.5 * a.sin())).collect::<Vec<_>>(), hex(0x5a4048));
        }
        "Weight" => {
            for i in 0..5 {
                o.disc(at(Vec3::ZERO), 12.5 - i as f32 * 2.5, mix(hex(0x3a62c8), hex(0xe8432e), i as f32 / 4.0));
            }
        }
        "Paintbrush" => paint(o, GREEN),
        "Airbrush" => {
            o.poly(&[(17.0, 11.0), (28.0, 11.0), (28.0, 28.0), (17.0, 28.0)], steel);
            o.rect(20.0, 6.0, 5.0, 5.0, WHITE);
            for (x, y) in [(15.0, 8.0), (11.0, 5.0), (11.0, 9.0), (7.0, 3.0), (6.0, 7.5), (7.0, 12.0), (3.0, 5.0), (3.0, 10.0)] {
                o.disc((x, y), 1.3, GREEN);
            }
        }
        "Eraser" => {
            o.poly(&[(11.0, 27.0), (4.0, 20.0), (18.0, 5.0), (27.0, 13.0), (15.0, 27.0)], hex(0xe9a5a5));
            o.poly(&[(11.0, 27.0), (4.0, 20.0), (9.0, 14.6), (19.6, 22.0), (15.0, 27.0)], WHITE);
            o.line(&[(8.0, 29.0), (28.0, 29.0)], GREY, 1.6);
        }
        "Smudge Paint" => {
            for (i, x) in [5.0, 10.0, 15.0, 20.0, 25.0].into_iter().enumerate() {
                o.line(&[(4.0, x + 1.0), (28.0 - i as f32 * 3.0, x + 1.0)], mix(GREEN, steel, i as f32 / 4.0), 3.4);
            }
            o.arrow((8.0, 16.0), (29.0, 16.0), WHITE);
        }
        "Blur" => {
            for i in 0..7 {
                o.disc((16.0, 16.0), 13.0 - i as f32 * 1.7, GREEN.gamma_multiply(0.24));
            }
        }
        "Sharpen" => {
            o.poly(&[(16.0, 3.0), (28.0, 27.0), (4.0, 27.0)], GREEN);
            o.poly(&[(16.0, 3.0), (28.0, 27.0), (16.0, 27.0)], hex(0x1f8a55));
        }
        "Fill" => {
            o.poly(&[(5.0, 14.0), (15.0, 5.0), (25.0, 15.0), (15.0, 25.0)], steel);
            o.poly(&[(7.0, 16.0), (24.0, 16.0), (15.0, 25.0)], GREEN);
            o.arc((13.0, 8.0), (4.0, 5.0), 2.4, 5.4, WHITE, 1.6);
            o.poly(&[(27.0, 17.0), (30.0, 25.0), (27.0, 28.0), (24.0, 25.0)], GREEN);
        }
        "Gradient" => {
            let mut m = egui::Mesh::default();
            for (p, c) in [((4.0, 6.0), GREEN), ((28.0, 6.0), WHITE), ((28.0, 26.0), WHITE), ((4.0, 26.0), GREEN)] {
                m.colored_vertex(pos(p), c);
            }
            m.add_triangle(0, 1, 2);
            m.add_triangle(0, 2, 3);
            o.s.push(Shape::mesh(m));
            o.frame(4.0, 6.0, 24.0, 20.0, INK);
        }
        "Blow" | "Comb" | "Curl" | "Separate" | "Stretch" | "Root Puff" | "Smooth Guides" | "Move Guides" | "Sketch Guides" => {
            // A piece of skin with three hairs, bent the way the brush leaves them.
            o.poly(&[(3.0, 29.0), (6.0, 25.5), (16.0, 24.0), (26.0, 25.5), (29.0, 29.0)], hex(0xa9bfd3));
            let hair = |o: &mut Pic, x: f32, l: &[P]| {
                let l = smooth(&l.iter().map(|p| (x + p.0, 25.0 - p.1)).collect::<Vec<_>>());
                o.line(&l, GREEN, 1.8);
            };
            for (i, x) in [8.0, 15.0, 22.0].into_iter().enumerate() {
                let out = i as f32 - 1.0;
                match b {
                    "Blow" => hair(o, x, &[(0.0, 0.0), (-1.0, 7.0), (-4.0, 11.0), (-6.0, 12.0)]),
                    "Comb" => hair(o, x, &[(0.0, 0.0), (1.0, 6.0), (4.0, 10.0), (7.0, 12.0)]),
                    "Curl" => hair(o, x, &[(0.0, 0.0), (-2.5, 4.0), (2.5, 8.0), (-2.5, 12.0), (2.0, 16.0)]),
                    "Separate" => hair(o, x, &[(0.0, 0.0), (out, 7.0), (out * 4.5, 15.0)]),
                    "Stretch" => hair(o, x, &[(0.0, 0.0), (0.0, 9.0), (0.0, [12.0, 20.0, 12.0][i])]),
                    "Root Puff" => hair(o, x, &[(0.0, 0.0), (0.5, 8.0), (3.0, 12.0), (7.0, 9.0), (8.0, 4.0)]),
                    "Smooth Guides" => hair(o, x, &[(0.0, 0.0), (0.0, 8.0), (0.0, 16.0)]),
                    "Move Guides" => hair(o, x, &[(0.0, 0.0), (0.5, 7.0), (3.0, 14.0)]),
                    _ if i < 2 => hair(o, x, &[(0.0, 0.0), (0.0, 8.0), (2.0, 15.0)]),
                    _ => {}
                }
            }
            match b {
                "Blow" => [4.0, 8.0, 12.0].into_iter().for_each(|y| o.line(&[(28.0, y), (20.0, y)], WHITE, 1.3)),
                "Comb" => {
                    o.line(&[(8.0, 4.0), (26.0, 4.0)], WHITE, 2.2);
                    (0..5).for_each(|i| o.line(&[(9.0 + i as f32 * 4.0, 4.0), (9.0 + i as f32 * 4.0, 9.0)], WHITE, 1.2));
                }
                "Stretch" => o.arrow((26.0, 20.0), (26.0, 4.0), WHITE),
                "Separate" => {
                    o.arrow((13.0, 5.0), (4.0, 5.0), WHITE);
                    o.arrow((18.0, 5.0), (27.0, 5.0), WHITE);
                }
                "Move Guides" => o.arrow((12.0, 5.0), (26.0, 5.0), WHITE),
                "Sketch Guides" => {
                    let l = smooth(&[(22.0, 25.0), (22.5, 17.0), (26.0, 9.0)]);
                    o.line(&l, WHITE, 1.4);
                    o.dot((26.0, 9.0), WHITE);
                }
                _ => {}
            }
        }
        "Smooth Particles" | "Smudge Particles" | "Move Particles" | "Pinch Particles" | "Tangent Pinch" | "Spin Particles" | "Flatten Particles" | "Size" | "Dissolve" | "Particle Paint" => {
            for i in 0..19 {
                let t = i as f32;
                let (a, r) = (t * 2.4, t.sqrt() * 2.9);
                let (x, y) = (a.cos() * r, a.sin() * r);
                let (x, y) = match b {
                    "Pinch Particles" => (x * 0.55, y * 0.55),
                    "Tangent Pinch" => (x * 1.1, y * 0.25),
                    "Flatten Particles" => (x, y * 0.3 + 5.0),
                    "Smudge Particles" | "Move Particles" => (x * 0.8 + y * 0.3, y * 0.7 + 3.0),
                    _ => (x, y),
                };
                let size = if b == "Size" { 0.7 + t * 0.12 } else { 1.3 };
                let c = if b == "Dissolve" { GREEN.gamma_multiply(1.0 - t / 20.0) } else { GREEN };
                o.disc((16.0 + x, 16.0 + y), size, c);
            }
            match b {
                "Smudge Particles" => o.arrow((6.0, 6.0), (26.0, 6.0), WHITE),
                "Move Particles" => o.arrow((16.0, 19.0), (27.0, 4.0), WHITE),
                "Pinch Particles" => {
                    o.arrow((2.0, 16.0), (9.0, 16.0), WHITE);
                    o.arrow((30.0, 16.0), (23.0, 16.0), WHITE);
                }
                "Tangent Pinch" => {
                    o.arrow((16.0, 4.0), (16.0, 11.0), WHITE);
                    o.arrow((16.0, 28.0), (16.0, 21.0), WHITE);
                }
                "Spin Particles" => o.swing((16.0, 16.0), (13.0, 13.0), 3.4, 5.6, WHITE),
                "Flatten Particles" => o.arrow((16.0, 4.0), (16.0, 14.0), WHITE),
                "Particle Paint" => {
                    o.line(&[(29.0, 3.0), (21.0, 13.0)], hex(0xc89a5a), 3.2);
                    o.poly(&[(19.0, 11.5), (23.0, 15.0), (17.0, 21.0)], WHITE);
                }
                _ => {}
            }
        }
        _ => return None,
    }
    Some(())
}

/// Buttons that borrow the picture of a close relative.
pub fn stand_in(name: &str) -> &str {
    match name {
        "Boolean..." => "Boolean Subtract",
        "Solid Drill..." => "Solid Drill",
        "Axis Drill..." => "Axis Drill",
        "Merge Vertices..." => "Merge Vertices",
        "Scale Offset Detach" => "Scale Offset",
        "Open Curve Offset" | "Closed Curve Offset" | "Open Curve Offset Trio" | "Closed Curve Offset Trio" => "Offset Curve",
        "UnSubdivide Polygon..." => "Subdivide Faceted",
        "Subdivide Polygons..." => "Subdivide SDS",
        "Boolean CSG..." => "Boolean Subtract",
        "Retopo Sketch" => "Sketch",
        "Create Guides" | "Edit Guides" | "Tack Guides" => "Hair Guide",
        n => n,
    }
}
/// Is there a picture for this button?
pub fn has(name: &str) -> bool {
    !WORDS.contains(&name) && with(name, |s| s.is_some())
}
fn with<R>(name: &str, f: impl FnOnce(Option<&[Shape]>) -> R) -> R {
    thread_local!(static DONE: RefCell<HashMap<String, Option<Vec<Shape>>>> = RefCell::default());
    DONE.with(|d| {
        let mut d = d.borrow_mut();
        if !d.contains_key(name) {
            let s = draw(name);
            d.insert(name.into(), s);
        }
        f(d[name].as_deref())
    })
}
/// Draws the picture into the middle of `r`, `size` points wide.
pub fn show(p: &Painter, r: Rect, size: f32, name: &str) {
    paint(p, r, size, name, false);
}
/// The same picture washed out, for tools that cannot be used now.
pub fn show_dim(p: &Painter, r: Rect, size: f32, name: &str) {
    paint(p, r, size, name, true);
}
fn paint(p: &Painter, r: Rect, size: f32, name: &str, dim: bool) {
    with(name, |s| {
        let k = size / 32.0;
        let to = r.center().to_vec2() - vec2(16.0, 16.0) * k;
        for s in s.unwrap_or_default() {
            let mut s = s.clone();
            s.transform(egui::emath::TSTransform::new(to, k));
            if dim {
                egui::epaint::shape_transform::adjust_colors(&mut s, |c| {
                    // Shadows and glass stay as they are.
                    if c.a() == 255 {
                        let g = (c.r() as f32 * 0.3 + c.g() as f32 * 0.59 + c.b() as f32 * 0.11) as u8;
                        *c = mix(mix(Color32::from_gray(g), *c, 0.28), hex(0x8c8c8c), 0.3);
                    }
                });
            }
            p.add(s);
        }
    })
}
