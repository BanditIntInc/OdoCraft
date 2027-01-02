//! The 3D view: drawing it, moving around in it, selecting, and pulling tool handles.
use crate::app::*;
use crate::disp::Disp;
use crate::gl::{Frame, Geo, Part};
use crate::mesh::*;
use crate::scene::*;
use crate::shade::{Book, Spot, View as How};
use rayon::prelude::*;
use crate::tools::*;
use crate::view::*;
use eframe::egui::{self, Color32, PointerButton as Btn, Pos2, Rect, Stroke};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Handle {
    Axis(usize),
    Plane(usize),
    Free,
    Ring(usize),
    RingView,
    Size(usize),
    SizeAll,
    Face(usize, bool),
    Center,
    Along,
    Across,
    Start,
    End,
    FallStart,
    FallEnd,
    FallCenter,
    FallSize(usize),
    /// One of the clicked points.
    Point(usize),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Nav {
    Orbit,
    Pan,
    Zoom,
    Roll,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    Set,
    Add,
    Sub,
}
#[derive(Default, Clone, Debug)]
pub enum Drag {
    #[default]
    None,
    Nav(Nav),
    Paint(Op),
    Lasso { from: Vec2, pts: Vec<Vec2>, through: bool, op: Op },
    ZoomBox { a: Vec2 },
    Brush,
    Haul { handle: Option<Handle>, start: Vec2, last: Vec2, p0: Params, f0: Falloff, turn: f32, moved: bool, hit: Option<Vec3>, fresh: bool, began: bool },
}

#[derive(Clone, Copy, PartialEq)]
enum Tip {
    None,
    Arrow,
    Box,
    Dot,
}
struct Grip {
    h: Handle,
    line: Vec<Vec2>,
    color: Color32,
    tip: Tip,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
const AXIS: [Color32; 3] = [rgb(230, 51, 51), rgb(51, 204, 51), rgb(51, 102, 255)];
const HANDLE: Color32 = rgb(102, 255, 255);
const HOT: Color32 = rgb(255, 230, 102);
const GUIDE: Color32 = rgb(204, 153, 255);
const CAGE: Color32 = rgb(102, 204, 153);
const SELECT: [f32; 3] = [1.0, 0.66, 0.16];
const ROLL: [f32; 3] = [0.55, 0.71, 0.78];
const BACK: [f32; 3] = [0.263, 0.263, 0.263];

#[allow(clippy::too_many_arguments)]
fn build_geo(d: &Disp, m: &Mesh, scene: &Scene, id: u32, slot: u32, heat: Option<&VMap>, mode: Mode, active: bool, chosen: bool, wire_style: bool, verts: bool) -> Geo {
    let mut g = Geo::default();
    let item = mode == Mode::Item;
    let sel = if active && !item { m.poly_flags(&m.sel_p) } else { vec![false; m.polys.len()] };
    let show = mode.comp() == Mode::Poly;
    g.tris.reserve(d.tris.len() * 3);
    // Same brightness curve as the finished picture.
    let tone = |c: Vec3| c.to_array().map(|x| x.clamp(0.0, 1.0).powf(1.0 / 2.2));
    let world = scene.world(id);
    let turn = Mat3::from_mat4(world).inverse().transpose();
    // How each kind of surface is shown: one colour, a picture, or worked out from place to place.
    let mut book = Book::new(scene);
    let of: Vec<u16> = (0..m.polys.len()).map(|p| book.find(id, m, p)).collect();
    let recipes = book.recipes;
    let looks: Vec<(Option<usize>, bool)> = recipes
        .iter()
        .enumerate()
        .map(|(n, r)| match r.view(&scene.images) {
            _ if heat.is_some() => (None, false),
            How::Plain => (None, false),
            How::Picture(p) => (Some(p), false),
            How::Spots => {
                g.live = true;
                (None, true)
            }
            How::Baked => {
                g.live = true;
                const S: usize = 512;
                let mut px = vec![255u8; S * S * 4];
                px.par_chunks_mut(S * 4).enumerate().for_each(|(y, row)| {
                    for (x, o) in row.chunks_mut(4).enumerate() {
                        let uv = Vec2::new((x as f32 + 0.5) / S as f32, 1.0 - (y as f32 + 0.5) / S as f32);
                        let c = tone(r.at(&Spot { world: Vec3::ZERO, local: Vec3::ZERO, n: Vec3::Y, up: 0.0, uv, cos: 1.0, dist: 1.0 }, &scene.images).plain());
                        (0..3).for_each(|i| o[i] = (c[i] * 255.0 + 0.5) as u8);
                    }
                });
                let k = 1_000_000 + slot as usize * 1024 + n;
                g.pics.push((k, Picture { name: String::new(), w: S as u32, h: S as u32, px: px.into() }));
                (Some(k), false)
            }
        })
        .collect();
    let look: Vec<[f32; 3]> = recipes.iter().map(|r| tone(r.base.plain())).collect();
    // Triangles with the same picture are drawn together. Without a texture map there is nothing to lay it on.
    let bare = |i: usize| d.uv.get(i).is_none_or(|u| !u[0].is_finite());
    let pic = |i: u32| looks[of[d.poly[i as usize] as usize] as usize].0.filter(|_| !bare(i as usize));
    let mut order: Vec<u32> = (0..d.tris.len() as u32).collect();
    if looks.iter().any(|l| l.0.is_some()) {
        order.sort_by_key(|i| pic(*i));
    }
    // Coarse shapes are cut finer where the colour changes from place to place.
    let fine = ((40_000.0 / d.tris.len().max(1) as f32).sqrt().ceil() as usize).clamp(1, 40);
    // Weights go from blue over green to red.
    let warm = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        [(x * 2.0 - 0.7).clamp(0.12, 0.95), (1.0 - (x * 2.0 - 1.0).abs()).clamp(0.15, 0.85), (0.9 - x * 2.0).clamp(0.12, 0.9)]
    };
    let cage: Map<u32, u32> = if heat.is_some() { d.vert.iter().enumerate().map(|(i, v)| (*v, i as u32)).collect() } else { Map::default() };
    for i in order {
        let pk = pic(i);
        let at = g.tris.len() as i32;
        match g.runs.last_mut() {
            Some(r) if r.0 == pk => {}
            _ => g.runs.push((pk, at, 0)),
        }
        let i = i as usize;
        let t = &d.tris[i];
        let p = d.poly[i] as usize;
        let rn = of[p] as usize;
        let c = look[rn];
        let s = if sel[p] { if show { 1.0 } else { 0.35 } } else { 0.0 };
        if looks[rn].1 {
            let (q, n) = (t.map(|v| d.pos[v as usize]), d.nrm[i]);
            let u = d.uv.get(i).copied().unwrap_or([Vec2::NAN; 3]);
            let kind = if bare(i) { 0.0 } else { 1.0 };
            let (mid, mid_uv) = ((q[0] + q[1] + q[2]) / 3.0, (u[0] + u[1] + u[2]) / 3.0);
            let corner = |x: usize, y: usize| {
                let (b, c) = (x as f32 / fine as f32, y as f32 / fine as f32);
                let a = 1.0 - b - c;
                let (q, n, u) = (q[0] * a + q[1] * b + q[2] * c, n[0] * a + n[1] * b + n[2] * c, u[0] * a + u[1] * b + u[2] * c);
                // The rim is asked a little inside, or it would show the colour from around the corner.
                let (iq, iu) = (q.lerp(mid, 2e-3), u.lerp(mid_uv, 2e-3));
                let k = tone(recipes[rn].at(&Spot { world: world.transform_point3(iq), local: iq, n, up: (turn * n).normalize_or_zero().y, uv: iu, cos: 1.0, dist: 1.0 }, &scene.images).plain());
                let u = if u.is_finite() { u } else { Vec2::ZERO };
                [q.x, q.y, q.z, n.x, n.y, n.z, k[0], k[1], k[2], s, u.x, u.y, kind]
            };
            for y in 0..fine {
                let (low, high): (Vec<_>, Vec<_>) = ((0..=fine - y).map(|x| corner(x, y)).collect(), (0..fine - y).map(|x| corner(x, y + 1)).collect());
                for x in 0..fine - y {
                    g.tris.extend([low[x], low[x + 1], high[x]]);
                    if x + 1 < fine - y {
                        g.tris.extend([low[x + 1], high[x + 1], high[x]]);
                    }
                }
            }
            let end = g.tris.len() as i32;
            g.runs.last_mut().unwrap().2 += end - at;
            continue;
        }
        g.runs.last_mut().unwrap().2 += 3;
        for k in 0..3 {
            let (q, n) = (d.pos[t[k] as usize], d.nrm[i][k]);
            let u = d.uv.get(i).map(|u| u[k]).filter(|u| u.is_finite());
            let kind = if u.is_none() { 0.0 } else if pk.is_some() { 2.0 } else { 1.0 };
            let u = u.unwrap_or_default();
            let c = match heat {
                // Points between the cage points take the value of the nearest corner of their polygon.
                Some(h) => {
                    let far = |v: u32| m.pos[v as usize].distance_squared(q);
                    let v = cage.get(&t[k]).copied().or_else(|| m.polys[p].v.iter().copied().min_by(|a, b| far(*a).total_cmp(&far(*b))));
                    warm(v.and_then(|v| h.val.get(v as usize)).copied().unwrap_or(0.0))
                }
                None => c,
            };
            g.tris.push([q.x, q.y, q.z, n.x, n.y, n.z, c[0], c[1], c[2], s, u.x, u.y, kind]);
        }
    }
    let line = if chosen && item {
        SELECT
    } else if wire_style {
        if active { [0.72; 3] } else { [0.12; 3] }
    } else if active && !item {
        [0.21, 0.21, 0.21]
    } else {
        [0.27, 0.27, 0.27]
    };
    let vsel = if active && !item { m.vert_flags(&m.sel_v) } else { vec![] };
    let esel: Set<E> = if active && !item { m.sel_e.iter().copied().collect() } else { Set::default() };
    // Edges of selected polygons stay readable as a set.
    let mut psel: Set<E> = Set::default();
    if active && show {
        for p in &m.sel_p {
            let v = &m.polys[*p as usize].v;
            (0..v.len()).for_each(|i| {
                psel.insert(ek(v[i], v[(i + 1) % v.len()]));
            });
        }
    }
    let w = if chosen && item { 1.3 } else { 0.9 };
    for (e, l) in &d.lines {
        let on = esel.contains(e);
        let (c, w) = if on {
            (SELECT, if mode == Mode::Edge { 2.6 } else { 1.4 })
        } else if psel.contains(e) {
            (SELECT, 1.6)
        } else if active && !item && m.crease.get(e).is_some_and(|w| *w > 0.0) && m.has_subd() {
            ([0.35, 0.75, 0.95], 1.6)
        } else {
            (line, w)
        };
        for q in l.windows(2) {
            g.line(d.pos[q[0] as usize], d.pos[q[1] as usize], c, w);
        }
    }
    for (k, l) in d.curves.iter().enumerate() {
        // Guides of hair may have a colour of their own, or be out of sight.
        let (own, hidden) = m.curves.get(k).map_or((None, false), |c| crate::hair::look(m, c));
        if hidden {
            continue;
        }
        let c = if chosen && item { SELECT } else if let Some(c) = own { c } else if active { [0.95, 0.95, 0.97] } else { [0.75, 0.77, 0.8] };
        for q in l.windows(2) {
            g.line(q[0], q[1], c, 1.6);
        }
    }
    let unseen: Set<u32> = m.curves.iter().filter(|c| crate::hair::look(m, c).1).flat_map(|c| c.v.iter().copied()).collect();
    if active && !item {
        // The points that steer a curve hang on thin lines.
        for c in m.curves.iter().filter(|c| c.kind != Line::Curve) {
            for (i, w) in c.v.windows(2).enumerate() {
                if c.kind == Line::BSpline || i % 3 != 1 {
                    g.line(m.pos[w[0] as usize], m.pos[w[1] as usize], [0.45, 0.62, 0.68], 0.7);
                }
            }
        }
        if mode != Mode::Vert {
            m.curves.iter().flat_map(|c| &c.v).filter(|v| !unseen.contains(*v)).for_each(|v| g.point(m.pos[*v as usize], if vsel[*v as usize] { SELECT } else { [0.8, 0.82, 0.85] }, 2.4));
        }
    }
    let every = mode == Mode::Vert && !item || verts;
    if active && (!item || verts) && (every || m.polys.is_empty() || !m.sel_v.is_empty()) {
        for v in 0..m.pos.len() as u32 {
            if d.hidden[v as usize] || unseen.contains(&v) {
                continue;
            }
            if vsel.get(v as usize) == Some(&true) {
                g.point(d.at(v), SELECT, if mode == Mode::Vert { 4.5 } else { 2.5 });
            } else if every {
                g.point(d.at(v), if wire_style { [0.85; 3] } else { [0.1, 0.1, 0.12] }, 2.4);
            }
        }
    }
    g
}

/// Hair as the view shows it: lines that are darker at the root and lit by where they point.
fn build_hair(scene: &Scene, d: &Disp, m: &Mesh, id: u32, world: Mat4) -> Geo {
    let mut g = Geo::default();
    let mut book = Book::new(scene);
    let coats = crate::hair::coats(scene, &mut book, id, m);
    for (layer, on) in &coats {
        let Some(crate::shade::Kind::Fur(f)) = scene.layer(*layer).map(|l| &l.kind) else { continue };
        let grow = crate::hair::Grow { m, d, fur: f, on, recipes: &book.recipes, pics: &scene.images, world, share: f.p.f("display"), most: 30_000 };
        let own = f.p.b("glColorOverride").then(|| ["glColor.R", "glColor.G", "glColor.B"].map(|k| f.p.f(k)));
        let turn = Mat3::from_mat4(world);
        for h in grow.hairs() {
            let r = &book.recipes[on[h.poly as usize].unwrap() as usize];
            let c = own.unwrap_or_else(|| {
                let spot = Spot { world: world.transform_point3(h.item_at), local: h.item_at, n: h.n, up: h.n.y, uv: h.uv, cos: 1.0, dist: 1.0 };
                r.at(&spot, &scene.images).plain().to_array()
            });
            let k = h.pts.len() - 1;
            // Every second part is enough for long hairs.
            let step = (k / 8).max(1);
            let mut i = 0;
            while i < k {
                let j = (i + step).min(k);
                let way = (turn * (h.pts[j] - h.pts[i])).normalize_or_zero();
                let side = (1.0 - way.dot(Vec3::new(0.35, 0.85, 0.4).normalize()).powi(2)).max(0.0).sqrt();
                let light = (0.35 + 0.65 * (j as f32 / k as f32)) * (0.45 + 0.65 * side);
                g.line(h.pts[i], h.pts[j], c.map(|x| (x * light).clamp(0.0, 1.0).powf(1.0 / 2.2)), 1.0);
                i = j;
            }
        }
    }
    g
}

/// The main direction the ground grid and new shapes use for a view.
pub fn work_axis(s: &Snap) -> usize {
    let d = s.dir.abs();
    if let Some(a) = s.plane.filter(|a| d[*a] > 0.05) {
        return a;
    }
    if s.flat {
        return (0..3).max_by(|a, b| d[*a].total_cmp(&d[*b])).unwrap();
    }
    // The floor is preferred unless the view is nearly level.
    if d.y > 0.17 { 1 } else if d.x > d.z { 0 } else { 2 }
}

/// The coloured axes go to one set of lines, the faint grid to the other.
fn grid(axes: &mut Geo, faint: &mut Geo, s: &Snap, v: &View, step: f32) {
    let a = work_axis(s);
    let (u, w) = ((a + 1) % 3, (a + 2) % 3);
    let n = if s.flat { ((s.size.max_element() * s.pixel(v.center) / step) as i32 / 2 + 2).min(200) } else { 15 };
    let mut mid = Vec3::ZERO;
    if s.flat {
        mid = (v.center / step).round() * step;
    }
    mid[a] = 0.0;
    let col = Vec3::splat(0.15);
    let bg = Vec3::from(BACK);
    let axis = [Vec3::new(0.78, 0.28, 0.20), Vec3::new(0.30, 0.62, 0.28), Vec3::new(0.28, 0.35, 0.80)];
    let parts = if s.flat { 1 } else { 12 };
    for (x, y) in [(u, w), (w, u)] {
        for i in -n..=n {
            let k = (mid[x] / step).round() as i32 + i;
            let c = if k == 0 { axis[y].lerp(bg, 0.05) } else if k % 10 == 0 { col } else { bg.lerp(col, 0.22) };
            for j in 0..parts {
                let at = |t: i32| {
                    let mut p = mid;
                    p[x] += i as f32 * step;
                    p[y] += (t as f32 / parts as f32 * 2.0 - 1.0) * n as f32 * step;
                    p
                };
                let (p, q) = (at(j), at(j + 1));
                let far = ((p + q) * 0.5 - mid).length() / (n as f32 * step);
                let f = if s.flat { 1.0 } else { (1.0 - far).clamp(0.0, 1.0).powf(0.7) };
                if f > 0.02 {
                    if k == 0 { axes.line(p, q, bg.lerp(c, f).to_array(), 1.0) } else { faint.line(p, q, bg.lerp(c, f).to_array(), 0.6) }
                }
            }
        }
    }
}

pub fn boxed(a: Vec3, b: Vec3, l: &mut dyn FnMut(Vec3, Vec3)) {
    let q = |i: usize| Vec3::new(if i & 1 > 0 { b.x } else { a.x }, if i & 2 > 0 { b.y } else { a.y }, if i & 4 > 0 { b.z } else { a.z });
    for i in 0..8 {
        for k in [1, 2, 4] {
            if i & k == 0 {
                l(q(i), q(i | k));
            }
        }
    }
}
fn circle(a: Vec3, b: Vec3, o: Vec3, r: f32, l: &mut dyn FnMut(Vec3, Vec3)) {
    let p = |i: i32| {
        let t = i as f32 / 16.0 * std::f32::consts::TAU;
        o + (a * t.cos() + b * t.sin()) * r
    };
    for i in 0..16 {
        l(p(i), p(i + 1));
    }
}
fn helper_items(app: &App, g: &mut Geo, look_through: bool) {
    ways(app, g);
    for i in app.scene.items.iter().filter(|i| app.scene.shown(i.id)) {
        let w = app.scene.world(i.id);
        let on = app.scene.sel.contains(&i.id);
        // While parts of a mesh are worked on, cameras and lights would only be in the way.
        if !on && !app.item_mode() && matches!(i.what, What::Camera(_) | What::Light(_)) {
            continue;
        }
        let c = if on { SELECT } else if app.hover_item == Some(i.id) { ROLL } else { [0.86, 0.87, 0.89] };
        let mut l = |a: Vec3, b: Vec3| g.line(w.transform_point3(a), w.transform_point3(b), c, 1.0);
        match &i.what {
            What::Camera(_) if !look_through => {
                // A body with its tube in front and two reels on top.
                let (x, y, z) = (0.055, 0.075, 0.13);
                boxed(Vec3::new(-x, -y, -z), Vec3::new(x, y, z), &mut l);
                boxed(Vec3::new(-0.035, -0.035, -z - 0.09), Vec3::new(0.035, 0.035, -z), &mut l);
                for at in [-0.085, 0.085] {
                    for side in [-0.03, 0.03] {
                        circle(Vec3::Y, Vec3::Z, Vec3::new(side, y + 0.085, at), 0.085, &mut l);
                    }
                }
            }
            What::Light(k) => {
                if k.point {
                    for (a, b) in [(Vec3::X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::X, Vec3::Z)] {
                        circle(a, b, Vec3::ZERO, 0.1, &mut l);
                    }
                } else {
                    // A tube that shines along its arrow.
                    let (r, z) = (0.1, 0.14);
                    circle(Vec3::X, Vec3::Y, Vec3::Z * z, r, &mut l);
                    circle(Vec3::X, Vec3::Y, -Vec3::Z * z, r, &mut l);
                    for t in 0..4 {
                        let a = t as f32 * std::f32::consts::FRAC_PI_2;
                        let p = Vec3::new(a.cos(), a.sin(), 0.0) * r;
                        l(p - Vec3::Z * z, p + Vec3::Z * z);
                    }
                    let end = -Vec3::Z * 0.5;
                    l(-Vec3::Z * z, end);
                    for s in [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y] {
                        l(end, end + s * 0.04 + Vec3::Z * 0.08);
                    }
                }
            }
            What::Joint => {
                // A bone reaches to every joint below it.
                let me = w.w_axis.truncate();
                let kids: Vec<Vec3> = app.scene.items.iter().filter(|k| k.parent == Some(i.id) && matches!(k.what, What::Joint)).map(|k| app.scene.world(k.id).w_axis.truncate()).collect();
                let size = kids.iter().map(|k| k.distance(me)).fold(f32::INFINITY, f32::min);
                let size = if size.is_finite() { size * 0.12 } else { 0.06 };
                let c = if on { SELECT } else if app.hover_item == Some(i.id) { ROLL } else { [0.85, 0.8, 0.55] };
                for a in 0..3 {
                    let (x, y) = (Vec3::AXES[a], Vec3::AXES[(a + 1) % 3]);
                    for t in 0..12 {
                        let p = |t: i32| me + (x * (t as f32 * 0.5236).cos() + y * (t as f32 * 0.5236).sin()) * size;
                        g.line(p(t), p(t + 1), c, 1.2);
                    }
                }
                for k in kids {
                    let d = k - me;
                    let (x, y) = d.normalize_or(Vec3::Y).any_orthonormal_pair();
                    let q = [x, y, -x, -y].map(|s| me + d * 0.15 + s * size);
                    for i in 0..4 {
                        g.line(me, q[i], c, 1.2);
                        g.line(q[i], q[(i + 1) % 4], c, 1.0);
                        g.line(q[i], k, c, 1.2);
                    }
                }
            }
            What::Grains(_) => crate::sand::show(&app.scene, i, c, on, g),
            What::Group => {
                for a in Vec3::AXES {
                    l(-a * 0.15, a * 0.15);
                }
            }
            _ => {}
        }
    }
}

impl App {
    fn normal_at(&self) -> Option<(Vec3, Vec3)> {
        let s = self.sess.as_ref()?;
        let m = &s.base;
        if s.kind == Kind::VertExtrude {
            let v = m.work_verts(Mode::Vert);
            let f = m.vert_flags(&v);
            let l: Vec<u32> = (0..m.polys.len() as u32).filter(|p| m.polys[*p as usize].v.iter().any(|v| f[*v as usize])).collect();
            let (a, b) = m.bounds(&v)?;
            return Some(((a + b) * 0.5, avg_normal(m, &l)));
        }
        let l = m.work_polys();
        let n = avg_normal(m, &l);
        let c = l.iter().map(|p| m.poly_center(*p as usize)).sum::<Vec3>() / l.len().max(1) as f32;
        // A whole closed shape has no direction of its own.
        Some((c, if n.length() < 0.5 { Vec3::Y } else { n }))
    }

    fn grips(&self, s: &Snap) -> Vec<Grip> {
        let mut out = vec![];
        let space = self.tool_space();
        let info = s.info(space);
        let to = |p: Vec3| info.project(p);
        let scale = Mat3::from_mat4(space).determinant().abs().cbrt().max(1e-9);
        let px = |p: Vec3| s.pixel(space.transform_point3(p)) / scale;
        let mut add = |h: Handle, pts: &[Vec3], color: Color32, tip: Tip| {
            let q: Vec<(Vec2, f32)> = pts.iter().map(|p| to(*p)).collect();
            if q.iter().all(|q| q.1 > 0.0) {
                out.push(Grip { h, line: q.into_iter().map(|q| q.0).collect(), color, tip });
            }
        };
        if let Some(t) = &self.sess {
            let p = &t.params;
            let f = t.frame;
            let ring = |c: Vec3, a: Vec3, b: Vec3, r: f32, n: usize, full: f32| -> Vec<Vec3> {
                (0..=n).map(|i| i as f32 / n as f32 * full).map(|t| c + (a * t.cos() + b * t.sin()) * r).collect()
            };
            match t.kind.giz() {
                g @ (Giz::Move | Giz::Rotate | Giz::Scale | Giz::All) if t.kind != Kind::ElementMove => {
                    let base = if p.has("cx") { p.v3(CEN) } else if t.kind == Kind::Extrude || t.kind == Kind::EdgeExtend {
                        self.normal_at().filter(|_| t.kind == Kind::Extrude).map(|n| n.0).unwrap_or(t.center)
                    } else { t.center };
                    let c = base + f * p.v3(POS);
                    let r = px(c);
                    let long = if g == Giz::All { 100.0 } else { 78.0 };
                    if matches!(g, Giz::Rotate | Giz::All) {
                        for i in 0..3 {
                            let (a, b) = (f.col((i + 1) % 3), f.col((i + 2) % 3));
                            // Only the half facing the viewer is drawn.
                            let pts = ring(c, a, b, 72.0 * r, 64, std::f32::consts::TAU);
                            let mut run: Vec<Vec3> = vec![];
                            let back = Mat3::from_mat4(space).inverse();
                            let dir = if s.flat { back * s.dir } else { space.inverse().transform_point3(s.eye) * -1.0 + c };
                            for q in pts.iter().chain([&pts[1]]) {
                                if (*q - c).dot(dir) <= 72.0 * r * dir.length() * 0.05 {
                                    run.push(*q);
                                } else if !run.is_empty() {
                                    add(Handle::Ring(i), &std::mem::take(&mut run), AXIS[i], Tip::None);
                                }
                            }
                            if run.len() > 1 {
                                add(Handle::Ring(i), &run, AXIS[i], Tip::None);
                            }
                        }
                        if g == Giz::Rotate {
                            let back = Mat3::from_mat4(space).inverse();
                            let (a, b) = ((back * s.x).normalize_or_zero(), (back * s.y).normalize_or_zero());
                            add(Handle::RingView, &ring(c, a, b, 86.0 * r, 64, std::f32::consts::TAU), Color32::from_gray(190), Tip::None);
                        }
                    }
                    if matches!(g, Giz::Scale | Giz::All) {
                        let k = xform_of(p).scl;
                        for i in 0..3 {
                            let l = if g == Giz::All { 52.0 } else { long * k[i].clamp(0.2, 2.5) };
                            add(Handle::Size(i), &[c, c + f.col(i) * l * r], AXIS[i], Tip::Box);
                        }
                        add(Handle::SizeAll, &[c, c], HANDLE, Tip::Box);
                    }
                    if matches!(g, Giz::Move | Giz::All) {
                        for i in 0..3 {
                            add(Handle::Axis(i), &[c, c + f.col(i) * long * r], AXIS[i], Tip::Arrow);
                        }
                        if g == Giz::Move {
                            for i in 0..3 {
                                let (a, b) = (f.col((i + 1) % 3) * 26.0 * r, f.col((i + 2) % 3) * 26.0 * r);
                                add(Handle::Plane(i), &[c + a, c + a + b, c + b], AXIS[i], Tip::None);
                            }
                            add(Handle::Free, &[c, c], HANDLE, Tip::Dot);
                        }
                    }
                }
                Giz::Prim if t.applied => {
                    let c = p.v3(CEN);
                    let half = p.v3(SCL) * if t.kind == Kind::Cube { 0.5 } else { 1.0 } * if t.kind == Kind::Torus { 1.0 + p.f("hole") } else { 1.0 };
                    let mut half = half;
                    if t.kind == Kind::Torus {
                        half[p.u("axis")] = p.v3(SCL)[p.u("axis")];
                    }
                    let corner = |i: usize| c + half * Vec3::new(if i & 1 > 0 { 1.0 } else { -1.0 }, if i & 2 > 0 { 1.0 } else { -1.0 }, if i & 4 > 0 { 1.0 } else { -1.0 });
                    for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
                        add(Handle::Center, &[corner(a), corner(b)], CAGE, Tip::None);
                    }
                    for i in 0..3 {
                        for side in [true, false] {
                            let d = Vec3::AXES[i] * if side { 1.0 } else { -1.0 };
                            let at = c + d * half[i];
                            // Flat shapes get their handle a little off the surface so it can be grabbed.
                            let off = if half[i] < px(at) * 10.0 { d * px(at) * 28.0 } else { Vec3::ZERO };
                            add(Handle::Face(i, side), &[at, at + off], AXIS[i], Tip::Box);
                        }
                    }
                    add(Handle::Center, &[c, c], HANDLE, Tip::Dot);
                }
                Giz::Normal(key, across) if !t.base.polys.is_empty() => {
                    if let Some((c, n)) = self.normal_at() {
                        let r = px(c);
                        let at = c + n * p.f(key);
                        add(Handle::Along, &[c, at + n * 60.0 * r], AXIS[2], Tip::Arrow);
                        if let Some(k) = across {
                            let side = frame_on(n).x_axis;
                            add(Handle::Across, &[at, at + side * (40.0 * r + p.f(k).max(0.0))], AXIS[0], Tip::Box);
                        }
                    }
                }
                Giz::Line if t.applied => {
                    let (a, b) = (p.v3(CEN), p.v3(END));
                    add(Handle::End, &[a, b], HANDLE, Tip::Dot);
                    add(Handle::Start, &[a, a], HANDLE, Tip::Dot);
                    add(Handle::End, &[b, b], HANDLE, Tip::Dot);
                }
                Giz::Center => {
                    let c = p.v3(CEN);
                    let a = Vec3::AXES[if p.has("axis") { p.u("axis").min(2) } else { 1 }];
                    let r = px(c);
                    if p.has("axis") {
                        add(Handle::Center, &[c - a * 90.0 * r, c + a * 90.0 * r], AXIS[p.u("axis").min(2)], Tip::None);
                    }
                    add(Handle::Center, &[c, c], HANDLE, Tip::Dot);
                }
                _ => {}
            }
            if t.kind.is_pen() && !t.kind.is_sketch() {
                let shut = p.b("closed") && t.pts.len() > 2;
                for (i, w) in t.pts.windows(2).enumerate() {
                    // Pairs and sets of four stand for themselves.
                    if !(t.kind == Kind::Weld && i % 2 == 1 || t.kind == Kind::TopoPen && i % 4 == 3) {
                        add(Handle::Center, w, HANDLE, Tip::None);
                    }
                }
                if shut {
                    add(Handle::Center, &[*t.pts.last().unwrap(), t.pts[0]], HANDLE, Tip::None);
                }
                t.pts.iter().enumerate().for_each(|(i, q)| add(Handle::Point(i), &[*q, *q], HANDLE, Tip::Dot));
            }
            if t.kind.is_sketch() && !t.pts.is_empty() {
                add(Handle::Center, &t.pts, HANDLE, Tip::None);
            }
            if t.kind == Kind::SoftDrag && (t.applied || t.params.v3(CEN) != Vec3::ZERO) {
                let back = Mat3::from_mat4(space).inverse();
                let (a, b) = ((back * s.x).normalize_or_zero(), (back * s.y).normalize_or_zero());
                add(Handle::Free, &ring(p.v3(CEN) + p.v3(POS), a, b, p.f("size"), 48, std::f32::consts::TAU), GUIDE, Tip::None);
            }
            // Falloff guides
            let w = &self.falloff;
            if t.kind.is_deform() && !(self.item_mode()) {
                match w.kind {
                    Fall::Linear => {
                        let d = w.end - w.start;
                        let side = d.any_orthogonal_vector().normalize_or_zero() * d.length() * 0.18;
                        add(Handle::FallEnd, &[w.start - side, w.start + side, w.end, w.start - side], GUIDE, Tip::None);
                        add(Handle::FallStart, &[w.start, w.start], GUIDE, Tip::Dot);
                        add(Handle::FallEnd, &[w.end, w.end], GUIDE, Tip::Dot);
                    }
                    Fall::Radial | Fall::Cylinder => {
                        for i in 0..3 {
                            let (a, b) = ((i + 1) % 3, (i + 2) % 3);
                            let pts: Vec<Vec3> = (0..=48)
                                .map(|k| k as f32 / 48.0 * std::f32::consts::TAU)
                                .map(|t| w.center + Vec3::AXES[a] * w.size[a] * t.cos() + Vec3::AXES[b] * w.size[b] * t.sin())
                                .collect();
                            if w.kind == Fall::Radial || i == w.axis {
                                add(Handle::FallCenter, &pts, GUIDE, Tip::None);
                            }
                            if w.kind == Fall::Radial || i != w.axis {
                                let e = w.center + Vec3::AXES[i] * w.size[i];
                                add(Handle::FallSize(i), &[e, e], AXIS[i], Tip::Box);
                            }
                        }
                        add(Handle::FallCenter, &[w.center, w.center], GUIDE, Tip::Dot);
                    }
                    _ => {}
                }
            }
        }
        out
    }

    fn hit_grip(&self, s: &Snap, p: Vec2) -> Option<Handle> {
        let g = self.grips(s);
        let mut best: Option<(f32, Handle)> = None;
        for k in &g {
            // The shape's guide lines are not handles, only their ends are.
            let bare = k.tip == Tip::None && matches!(k.h, Handle::Center | Handle::FallEnd | Handle::FallCenter | Handle::Free)
                || (k.h == Handle::End && k.line.first() != k.line.last());
            if bare {
                continue;
            }
            let end = *k.line.last().unwrap();
            let d = match k.tip {
                Tip::Dot | Tip::Box if k.line.len() == 2 && matches!(k.h, Handle::Face(..)) => p.distance(end) - 6.0,
                Tip::None => dist_to_line(p, &k.line),
                _ => (p.distance(end) - 7.0).min(dist_to_line(p, &k.line)).max(0.0),
            };
            // Small centre handles win over the lines that start there.
            let bonus = if matches!(k.h, Handle::Free | Handle::SizeAll | Handle::Center) { 3.0 } else { 0.0 };
            if d < 8.0 && best.is_none_or(|b| d - bonus < b.0) {
                best = Some((d - bonus, k.h));
            }
        }
        best.map(|b| b.1)
    }

    fn snap_len(&self, v: f32, step: f32) -> f32 {
        if self.snap { (v / step).round() * step } else { v }
    }

    /// Point on the work plane under the pointer, in tool space.
    fn floor_point(&self, s: &Snap, p: Vec2) -> Option<Vec3> {
        let space = self.tool_space();
        let n = Vec3::AXES[work_axis(s)];
        let q = on_plane(s.ray(p, Mat4::IDENTITY), Vec3::ZERO, n)?;
        let mut q = q;
        if self.snap {
            let step = App::unit_scale(s.pixel(q));
            q = (q / step).round() * step;
        }
        Some(space.inverse().transform_point3(q))
    }

    fn haul(&mut self, s: &Snap, now: Vec2, ctrl: bool, shift: bool) {
        let Drag::Haul { handle, start, last, p0, f0, turn, hit, fresh, .. } = &mut self.drag else { return };
        let (handle, start, prev, p0, f0, hit, fresh) = (*handle, *start, std::mem::replace(last, now), p0.clone(), f0.clone(), *hit, *fresh);
        // Turning adds up over the drag so that several full turns work.
        let mut spin = *turn;
        let space = self.tool_space();
        let Some(t) = self.sess.clone() else { return };
        let (r0, r1) = (s.ray(start, space), s.ray(now, space));
        let f = t.frame;
        let k = t.kind;
        let base = if p0.has("cx") { p0.v3(CEN) } else { t.center };
        let c = base + f * p0.v3(POS);
        let back = Mat3::from_mat4(space).inverse();
        let view_n = (back * s.dir).normalize_or_zero();
        let unit = s.pixel(space.transform_point3(c)) * back.determinant().abs().cbrt();
        let step = App::unit_scale(unit);
        let d = now - start;
        let slide = |at: Vec3, a: Vec3| -> f32 {
            match (along_axis(r0, at, a), along_axis(r1, at, a)) {
                (Some(x), Some(y)) => y - x,
                _ => 0.0,
            }
        };
        let plane = |at: Vec3, n: Vec3| -> Vec3 {
            match (on_plane(r0, at, n), on_plane(r1, at, n)) {
                (Some(x), Some(y)) => y - x,
                _ => Vec3::ZERO,
            }
        };
        let one = |v: Vec3| {
            // Ctrl keeps to the strongest direction.
            if !ctrl {
                return v;
            }
            let i = (0..3).max_by(|a, b| v[*a].abs().total_cmp(&v[*b].abs())).unwrap();
            Vec3::AXES[i] * v[i]
        };
        let mut p = p0.clone();
        let mut w = f0.clone();
        let move_by = |p: &mut Params, v: Vec3, app: &App| {
            let mut q = p0.v3(POS) + v;
            (0..3).filter(|i| v[*i] != 0.0).for_each(|i| q[i] = app.snap_len(q[i], step));
            p.set3(POS, q);
        };
        let rotate = |p: &mut Params, axis: Vec3, i: Option<usize>, a: f32| {
            let a = if ctrl { (a / 15.0).round() * 15.0 } else { a };
            let r = p0.v3(ROT);
            match i {
                Some(i) if (0..3).all(|j| j == i || r[j] == 0.0) => {
                    let mut r = r;
                    r[i] += a;
                    p.set3(ROT, r);
                }
                _ => p.set3(ROT, to_euler(Quat::from_axis_angle(axis, a.to_radians()) * euler(r))),
            }
        };
        let grow = |p: &mut Params, k: Vec3| {
            if p0.has("factor") {
                p.set("factor", p0.f("factor") * k.x);
            } else {
                p.set3(SCL, p0.v3(SCL) * k);
            }
        };
        let screen_turn = |spin: &mut f32, axis: Vec3| {
            let (m, _) = s.info(space).project(c);
            let (a, b) = (prev - m, now - m);
            if a.length() > 2.0 && b.length() > 2.0 {
                let d = a.perp_dot(b).atan2(a.dot(b)).to_degrees();
                *spin += if axis.dot(view_n) < 0.0 { -d } else { d };
            }
        };
        let two = |p: &mut Params, app: &App| {
            let (h, v) = k.haul();
            for (key, amount) in [(h, d.x), (v, -d.y)] {
                let Some(key) = key else { continue };
                let Some(a) = p0.0.iter().find(|a| a.key == key) else { continue };
                let x = p0.f(key);
                p.set(key, match (a.val, a.unit) {
                    (Val::I(_), _) => x + (amount / 25.0).trunc(),
                    (_, Unit::Dist) => app.snap_len(x + amount * unit, step),
                    (_, Unit::Angle) => {
                        let a = x + amount * 0.5;
                        if ctrl { (a / 15.0).round() * 15.0 } else { a }
                    }
                    _ => {
                        let a = x + amount * 0.005;
                        if ctrl { (a * 10.0).round() / 10.0 } else { a }
                    }
                });
            }
        };
        if k.is_pen() {
            return self.haul_pen(s, handle, hit, now, ctrl, fresh);
        }
        match handle {
            Some(Handle::Point(_)) => {}
            Some(Handle::Axis(i)) => move_by(&mut p, Vec3::AXES[i] * slide(c, f.col(i)), self),
            Some(Handle::Plane(i)) => move_by(&mut p, one(f.transpose() * plane(c, f.col(i))), self),
            Some(Handle::Free) => move_by(&mut p, one(f.transpose() * plane(c, view_n)), self),
            Some(Handle::Ring(i)) => {
                screen_turn(&mut spin, f.col(i));
                rotate(&mut p, Vec3::AXES[i], Some(i), spin);
            }
            Some(Handle::RingView) => {
                screen_turn(&mut spin, -view_n);
                rotate(&mut p, f.transpose() * -view_n, None, spin);
            }
            Some(Handle::Size(i)) => {
                if let (Some(a), Some(b)) = (along_axis(r0, c, f.col(i)), along_axis(r1, c, f.col(i)))
                    && a.abs() > 1e-9
                {
                    let mut v = Vec3::ONE;
                    v[i] = if ctrl { (b / a * 10.0).round() / 10.0 } else { b / a };
                    if p0.has("factor") {
                        v = Vec3::splat(v[i]);
                    }
                    grow(&mut p, v);
                }
            }
            Some(Handle::SizeAll) => grow(&mut p, Vec3::splat((1.0 + d.x / 100.0).max(0.0))),
            Some(Handle::Face(i, side)) => {
                let a = Vec3::AXES[i] * if side { 1.0 } else { -1.0 };
                let mut x = slide(p0.v3(CEN), a);
                let key = SCL[i];
                if k == Kind::Cube {
                    x = self.snap_len(x, step);
                    let size = p0.f(key) + x;
                    let edge = p0.v3(CEN)[i] - a[i] * p0.f(key) * 0.5;
                    p.set(key, size.abs());
                    p.set(CEN[i], edge + a[i] * size * 0.5);
                    if shift {
                        // Shift grows both sides.
                        p.set(key, (p0.f(key) + 2.0 * x).max(0.0));
                        p.set(CEN[i], p0.f(CEN[i]));
                    }
                } else {
                    if k == Kind::Torus && i != p0.u("axis") {
                        x /= 1.0 + p0.f("hole");
                    }
                    let v = self.snap_len(p0.f(key) + x, step).max(0.0);
                    p.set(key, v);
                    // Round shapes stay round unless Ctrl is held.
                    if !ctrl && k != Kind::Cube && i != p0.u("axis") {
                        let j = 3 - i - p0.u("axis");
                        if (p0.f(SCL[j]) - p0.f(key)).abs() < 1e-6 {
                            p.set(SCL[j], v);
                        }
                    }
                    if !ctrl && matches!(k, Kind::Sphere | Kind::Ellipsoid) {
                        (0..3).filter(|j| (p0.f(SCL[*j]) - p0.f(key)).abs() < 1e-6).for_each(|j| p.set(SCL[j], v));
                    }
                }
            }
            Some(Handle::Center) => {
                let n = if k.is_prim() { back * Vec3::AXES[work_axis(s)] } else { view_n };
                let v = one(plane(p0.v3(CEN), n.normalize_or_zero()));
                let mut q = p0.v3(CEN) + v;
                (0..3).filter(|i| v[*i].abs() > 1e-9).for_each(|i| q[i] = self.snap_len(q[i], step));
                p.set3(CEN, q);
            }
            Some(Handle::Along) => {
                if let (Some((c, n)), Giz::Normal(key, _)) = (self.normal_at(), k.giz()) {
                    p.set(key, self.snap_len(p0.f(key) + slide(c, n), step));
                }
            }
            Some(Handle::Across) => {
                if let (Some((c, n)), Giz::Normal(_, Some(key))) = (self.normal_at(), k.giz()) {
                    p.set(key, self.snap_len(p0.f(key) + slide(c, frame_on(n).x_axis), step));
                }
            }
            Some(h @ (Handle::Start | Handle::End)) => {
                let keys = if h == Handle::Start { CEN } else { END };
                p.set3(keys, p0.v3(keys) + plane(p0.v3(keys), view_n));
            }
            Some(Handle::FallStart) => w.start = f0.start + plane(f0.start, view_n),
            Some(Handle::FallEnd) => w.end = f0.end + plane(f0.end, view_n),
            Some(Handle::FallCenter) => w.center = f0.center + plane(f0.center, view_n),
            Some(Handle::FallSize(i)) => w.size[i] = (f0.size[i] + slide(f0.center, Vec3::AXES[i])).max(0.0),
            None if k.is_prim() => {
                if fresh {
                    // First drag: draw the footprint on the work plane.
                    let (Some(a), Some(b)) = (hit, self.floor_point(s, now)) else { return };
                    let up = work_axis(s);
                    let fresh = k.defaults();
                    if k == Kind::Cube {
                        let mut size = (b - a).abs();
                        if ctrl {
                            let m = size.max_element();
                            size = Vec3::splat(m);
                            p.set3(CEN, a);
                            size *= 2.0;
                        } else {
                            size[up] = 0.0;
                            p.set3(CEN, (a + b) * 0.5);
                        }
                        p.set3(SCL, size);
                    } else {
                        let r = a.distance(b);
                        let axis = fresh.u("axis");
                        let r = if k == Kind::Torus { r / (1.0 + p0.f("hole")) } else { r };
                        let v = fresh.v3(SCL);
                        let wide = v[(axis + 1) % 3];
                        p.set3(CEN, a);
                        p.set3(SCL, v * (r / wide));
                        if p.has("esize") {
                            p.set("esize", r);
                        }
                        // The shape stands on the plane it was drawn on.
                        if !matches!(k, Kind::Sphere | Kind::Torus | Kind::Ellipsoid | Kind::Arc) {
                            p.set("axis", up as f32);
                            let mut q = Vec3::splat(r);
                            q[up] = r * v[axis] / wide;
                            p.set3(SCL, q);
                            let mut c = a;
                            c[up] += q[up];
                            p.set3(CEN, c);
                        } else if matches!(k, Kind::Torus | Kind::Arc) {
                            p.set("axis", up as f32);
                        }
                    }
                } else {
                    let n = (back * Vec3::AXES[work_axis(s)]).normalize_or_zero();
                    p.set3(CEN, p0.v3(CEN) + one(plane(p0.v3(CEN), n)));
                }
            }
            None => match k {
                Kind::PrimSlice => {
                    if let Some(a) = hit {
                        let r = on_plane(r1, a, view_n).unwrap_or(a).distance(a);
                        p.set3(CEN, a);
                        p.set3(SCL, Vec3::splat(r));
                    }
                }
                Kind::Move | Kind::Transform | Kind::EdgeExtend | Kind::Clone => {
                    let n = if self.item_mode() || s.flat { view_n } else { (back * Vec3::AXES[work_axis(s)]).normalize_or_zero() };
                    // Steep planes would throw things far away.
                    let n = if n.dot(view_n).abs() < 0.25 { view_n } else { n };
                    move_by(&mut p, one(f.transpose() * plane(c, n)), self);
                }
                Kind::ElementMove | Kind::SoftDrag => {
                    let at = hit.unwrap_or(c);
                    let v = one(plane(at, view_n));
                    p.set3(POS, p0.v3(POS) + v);
                }
                Kind::Extrude => {
                    let n = self.normal_at().map(|n| n.1).unwrap_or(Vec3::Y);
                    p.set3(POS, p0.v3(POS) + n * self.snap_len(d.x * unit, step));
                }
                Kind::QuickAlign if d.length() > 4.0 => {
                    // How a direction of the mesh runs on the screen.
                    let on = |v: Vec3| {
                        let w = space.transform_vector3(v).normalize_or_zero();
                        Vec2::new(w.dot(s.x), -w.dot(s.y))
                    };
                    if p0.u("mode") == 0 {
                        let fit = |i: usize| (on(Vec3::AXES[i]).normalize_or_zero().dot(d) * on(Vec3::AXES[i]).length().min(0.3)).abs();
                        let i = (0..3).max_by(|a, b| fit(*a).total_cmp(&fit(*b))).unwrap();
                        p.set("axis", i as f32 + 1.0);
                    } else {
                        // Against the direction of the part turns the other way round.
                        let n = p0.v3(crate::align::NRM);
                        let o = on(n);
                        let along = if o.length() > 0.15 { o.dot(d) } else { -d.y };
                        p.set3(crate::align::NRM, if along < 0.0 { -n } else { n });
                    }
                }
                Kind::QuickAlign | Kind::GroundAlign => {}
                Kind::Rotate if matches!(t.name, Some("Twist" | "Vortex")) => {
                    // These turn round their falloff.
                    let l = f0.start - f0.end;
                    let i = if f0.kind == Fall::Linear { (0..3).max_by(|a, b| l[*a].abs().total_cmp(&l[*b].abs())).unwrap() } else { f0.axis };
                    rotate(&mut p, Vec3::AXES[i], Some(i), d.x * 0.5);
                }
                Kind::Rotate => {
                    let i = (0..3).max_by(|a, b| f.col(*a).dot(view_n).abs().total_cmp(&f.col(*b).dot(view_n).abs())).unwrap();
                    rotate(&mut p, Vec3::AXES[i], Some(i), d.x * 0.5 * if f.col(i).dot(view_n) > 0.0 { 1.0 } else { -1.0 });
                }
                Kind::Scale | Kind::UScale => grow(&mut p, Vec3::splat((1.0 + d.x / 100.0).max(0.0))),
                Kind::Slice => {
                    if let Some(a) = hit {
                        let mut b = on_plane(r1, a, view_n).unwrap_or(a);
                        if ctrl {
                            let l = b - a;
                            let (x, y) = ((back * s.x).normalize_or_zero(), (back * s.y).normalize_or_zero());
                            b = if l.dot(x).abs() > l.dot(y).abs() { a + x * l.dot(x) } else { a + y * l.dot(y) };
                        }
                        p.set3(CEN, a);
                        p.set3(END, b);
                        p.set3(DIR, view_n);
                    }
                }
                Kind::LoopSlice => {
                    // Follow the pointer along the chosen edge.
                    let m = &t.base;
                    if let Some(e) = m.sel_e.first() {
                        let i = s.info(space);
                        let (a, b) = (i.project(m.pos[e.0 as usize]), i.project(m.pos[e.1 as usize]));
                        let l = b.0 - a.0;
                        if a.1 > 0.0 && b.1 > 0.0 && l.length() > 4.0 {
                            let x = p0.f("at") + d.dot(l) / l.length_squared();
                            p.set("at", if ctrl { (x * 10.0).round() / 10.0 } else { x });
                        }
                    } else {
                        two(&mut p, self);
                    }
                }
                Kind::Mirror | Kind::RadialArray | Kind::RadialSweep if d.length() > 0.0 => {
                    if k == Kind::Mirror {
                        p.set3(CEN, p0.v3(CEN) + plane(p0.v3(CEN), view_n));
                    } else {
                        two(&mut p, self);
                    }
                }
                _ => two(&mut p, self),
            },
        }
        if let Drag::Haul { turn, .. } = &mut self.drag {
            *turn = spin;
        }
        self.falloff = w;
        if let Some(t) = &mut self.sess {
            t.params = p;
            t.view = s.info(space);
        }
        self.refresh();
    }

    /// Left button went down with a tool active.
    fn press_tool(&mut self, s: &Snap, at: Vec2, shift: bool, ctrl: bool, right: bool) {
        let handle = self.hit_grip(s, at);
        if self.sess.as_ref().is_some_and(|t| t.kind.is_pen()) {
            return self.press_pen(s, at, shift, handle);
        }
        let space = self.tool_space();
        let Some(k) = self.sess.as_ref().map(|t| t.kind) else { return };
        if shift && !matches!(handle, Some(Handle::Face(..))) && self.sess.as_ref().is_some_and(|t| t.applied) {
            self.rebase();
        }
        let mut hit = None;
        let mut fresh = false;
        let fall = matches!(handle, Some(Handle::FallStart | Handle::FallEnd | Handle::FallCenter | Handle::FallSize(_)));
        if handle.is_none() {
            let surface = |app: &mut App| -> Option<Vec3> {
                let id = app.active()?;
                let (d, m) = (app.disp(id)?, app.scene.mesh()?.clone());
                let l = Looker::new(&m, &d, s, space, false);
                l.surface(at).map(|h| h.1)
            };
            if k.is_prim() {
                let applied = self.sess.as_ref().unwrap().applied;
                fresh = !applied;
                hit = self.floor_point(s, at);
                if fresh && hit.is_none() {
                    return self.warn("The view shows the work plane edge-on; turn the view a little");
                }
            } else if matches!(k, Kind::ElementMove | Kind::SoftDrag | Kind::ElementPush) {
                if self.sess.as_ref().unwrap().applied {
                    self.rebase();
                }
                let id = self.active().unwrap();
                let (Some(d), Some(m)) = (self.disp(id), self.scene.mesh().cloned()) else { return };
                let l = Looker::new(&m, &d, s, space, false);
                if k == Kind::SoftDrag {
                    hit = l.surface(at).map(|h| h.1);
                    let Some(h) = hit else { return };
                    self.sess.as_mut().unwrap().params.set3(CEN, h);
                } else {
                    let v = l.vert(at, 9.0).map(|v| vec![v]);
                    let e = || l.edge(at, 7.0).map(|e| vec![e.0, e.1]);
                    let p = || l.surface(at).map(|h| m.polys[h.0 as usize].v.clone());
                    let Some(v) = v.or_else(e).or_else(p) else { return };
                    hit = m.bounds(&v).map(|(a, b)| (a + b) * 0.5);
                    self.sess.as_mut().unwrap().only = Some(v);
                }
            } else if matches!(k, Kind::QuickAlign | Kind::GroundAlign) {
                if self.sess.as_ref().unwrap().applied {
                    self.rebase();
                }
                let quick = k == Kind::QuickAlign;
                let mut to = None;
                if quick && self.sess.as_ref().unwrap().params.u("tgt") == 0 {
                    let id = self.active().unwrap();
                    let (Some(d), Some(m)) = (self.disp(id), self.scene.mesh().cloned()) else { return };
                    let l = Looker::new(&m, &d, s, space, false);
                    let near = |v: &[u32], all: bool| -> Vec3 {
                        let on = |q: &Poly| if all { v.iter().all(|x| q.v.contains(x)) } else { v.iter().any(|x| q.v.contains(x)) };
                        (0..m.polys.len()).filter(|i| on(&m.polys[*i])).map(|i| m.normal(i)).sum::<Vec3>().normalize_or(Vec3::Y)
                    };
                    let v = l.vert(at, 9.0).map(|v| (m.pos[v as usize], near(&[v], true)));
                    let e = || l.edge(at, 7.0).map(|e| ((m.pos[e.0 as usize] + m.pos[e.1 as usize]) * 0.5, near(&[e.0, e.1], true)));
                    let p = || l.surface(at).map(|h| (m.poly_center(h.0 as usize), m.normal(h.0 as usize)));
                    to = v.or_else(e).or_else(p);
                    if to.is_none() {
                        return self.warn("Click a point, edge or polygon to align to");
                    }
                }
                if !quick && right && !self.scene.mesh().is_some_and(|m| m.sel_count(self.mode) > 0) {
                    return self.warn("Select the side that should lie level first");
                }
                // The button and the keys choose; the settings can be changed afterwards.
                let p = &mut self.sess.as_mut().unwrap().params;
                if let Some((c, n)) = to {
                    p.set3(CEN, c);
                    p.set3(crate::align::NRM, n);
                }
                p.set("mode", if quick { right as u8 as f32 } else if right { 2.0 } else { ctrl as u8 as f32 });
                p.set("conn", (shift == quick) as u8 as f32);
                if quick {
                    p.set("flat", ctrl as u8 as f32);
                    p.set("axis", 0.0);
                }
            } else if matches!(k, Kind::Text | Kind::Paste) {
                if self.sess.as_ref().unwrap().applied {
                    self.rebase();
                }
                // Letters stand on the ground, or on the surface that was clicked.
                if let Some(c) = surface(self).or_else(|| self.floor_point(s, at)) {
                    self.sess.as_mut().unwrap().params.set3(CEN, c);
                }
            } else if matches!(k, Kind::Slice | Kind::PrimSlice) {
                if self.sess.as_ref().unwrap().applied {
                    self.rebase();
                }
                let c = self.scene.mesh().and_then(|m| m.bounds_all()).map(|(a, b)| (a + b) * 0.5).unwrap_or_default();
                let n = (Mat3::from_mat4(space).inverse() * s.dir).normalize_or_zero();
                hit = on_plane(s.ray(at, space), c, n);
                if k == Kind::PrimSlice {
                    hit = surface(self).or(hit);
                }
            } else if k == Kind::LoopSlice && self.scene.mesh().is_some_and(|m| m.sel_e.is_empty()) && self.mode.comp() != Mode::Poly {
                // Without a selection, the edge under the pointer is the one to cut.
                let id = self.active().unwrap();
                let (Some(d), Some(m)) = (self.disp(id), self.scene.mesh().cloned()) else { return };
                if let Some(e) = Looker::new(&m, &d, s, space, false).edge(at, 14.0) {
                    let mut m = (*m).clone();
                    m.sel_e = vec![e];
                    self.scene.set_mesh(id, m);
                    self.rebase();
                }
            } else if self.act == Act::Auto && matches!(k, Kind::Rotate | Kind::Scale | Kind::UScale) && !self.item_mode() && matches!(self.sess.as_ref().unwrap().name, None | Some("Swirl")) {
                // Automatic action centre: clicking puts the centre there.
                if self.sess.as_ref().unwrap().applied {
                    self.rebase();
                }
                if let Some(c) = surface(self).or_else(|| self.floor_point(s, at)) {
                    let t = self.sess.as_mut().unwrap();
                    t.params.set3(CEN, c);
                    if t.name.is_some() {
                        self.falloff.center = c;
                    }
                }
            } else if self.act == Act::Element && k.is_xform() && !self.item_mode() {
                if self.sess.as_ref().unwrap().applied {
                    self.rebase();
                }
                let id = self.active().unwrap();
                let (Some(d), Some(m)) = (self.disp(id), self.scene.mesh().cloned()) else { return };
                let l = Looker::new(&m, &d, s, space, false);
                let r = match l.pick(self.mode, at) {
                    Some(Pick::Vert(v)) => Some((m.pos[v as usize], Mat3::IDENTITY)),
                    Some(Pick::Edge(e)) => {
                        let (a, b) = (m.pos[e.0 as usize], m.pos[e.1 as usize]);
                        Some(((a + b) * 0.5, frame_on((b - a).normalize_or_zero())))
                    }
                    Some(Pick::Poly(p)) => Some((m.poly_center(p as usize), frame_on(m.normal(p as usize)))),
                    None => None,
                };
                if let (Some((c, f)), Some(t)) = (r, &mut self.sess) {
                    (t.center, t.frame) = (c, f);
                    t.params.set3(CEN, c);
                }
            }
        }
        if let (Some(a), Some(id)) = (self.sym, self.active()) {
            // The half that is grabbed leads.
            let d = self.disp(id);
            let m = self.scene.mesh().cloned();
            if let (Some(d), Some(m), Some(t)) = (d, m, &mut self.sess) {
                let l = Looker::new(&m, &d, s, space, false);
                let p = l.surface(at).map(|h| h.1).or(hit).unwrap_or(t.center);
                t.side = if p[a] < 0.0 { -1.0 } else { 1.0 };
            }
        }
        // Pulling a falloff before the tool did anything changes no mesh yet.
        let was = self.sess.as_ref().is_some_and(|t| t.applied);
        let began = !fall || was;
        if began {
            self.begin();
        }
        let Some(t) = &self.sess else { return };
        self.drag = Drag::Haul { handle, start: at, last: at, p0: t.params.clone(), f0: self.falloff.clone(), turn: 0.0, moved: false, hit, fresh, began };
    }

    fn pick_item(&mut self, s: &Snap, at: Vec2) -> Option<u32> {
        let mut best: Option<(f32, u32)> = None;
        for i in self.scene.items.iter().map(|i| i.id).collect::<Vec<_>>() {
            if !self.scene.shown(i) {
                continue;
            }
            let w = self.scene.world(i);
            if let Some((m, d)) = self.seen(i) {
                let l = Looker::new(&m, &d, s, w, false);
                if let Some((_, p, _)) = l.surface(at) {
                    let r = (w.transform_point3(p) - s.eye).length();
                    if best.is_none_or(|b| r < b.0) {
                        best = Some((r, i));
                    }
                }
            } else {
                let o = w.w_axis.truncate();
                let (p, z) = s.info(Mat4::IDENTITY).project(o);
                if z > 0.0 && p.distance(at) < 18.0 {
                    let r = (o - s.eye).length() * 0.5;
                    if best.is_none_or(|b| r < b.0) {
                        best = Some((r, i));
                    }
                }
            }
        }
        best.map(|b| b.1)
    }

    fn look_at(&mut self, s: &Snap, at: Vec2, open: bool) -> Option<Pick> {
        let id = self.active()?;
        if !self.scene.shown(id) {
            return None;
        }
        let d = self.disp(id)?;
        let m = self.scene.mesh()?.clone();
        let l = Looker::new(&m, &d, s, self.scene.world(id), open);
        if self.how.lazy { l.nearest(self.mode, at) } else { l.pick(self.mode, at) }
    }

    pub fn viewports(&mut self, ui: &mut egui::Ui) {
        let all = ui.available_rect_before_wrap();
        ui.painter().rect_filled(all, 0.0, Color32::from_gray(30));
        if self.quad {
            let c = all.center();
            let g = 1.0;
            let r = [
                Rect::from_min_max(all.min, c - egui::vec2(g, g)),
                Rect::from_min_max(Pos2::new(c.x + g, all.top()), Pos2::new(all.right(), c.y - g)),
                Rect::from_min_max(Pos2::new(all.left(), c.y + g), Pos2::new(c.x - g, all.bottom())),
                Rect::from_min_max(c + egui::vec2(g, g), all.max),
            ];
            for (i, r) in r.into_iter().enumerate() {
                self.viewport(ui, r, i);
            }
        } else {
            self.viewport(ui, all, self.focus_view);
        }
        ui.allocate_rect(all, egui::Sense::hover());
    }

    pub fn viewport(&mut self, ui: &mut egui::Ui, rect: Rect, vi: usize) {
        if rect.width() < 20.0 || rect.height() < 20.0 {
            return;
        }
        let resp = ui.interact(rect, ui.scope_id().with(("view", vi)), egui::Sense::click_and_drag());
        let reach = self.bounds(None).map(|(a, b)| a.length().max(b.length())).unwrap_or(1.0).max(5.0);
        let size = Vec2::new(rect.width(), rect.height());
        let mut s = Snap::new(&self.views[vi], size, &self.scene, reach);
        let (pos, mods, mut pressed, mut down, wheel) = ui.input(|i| {
            let b = [Btn::Primary, Btn::Secondary, Btn::Middle];
            let wheel: f32 = i
                .events
                .iter()
                .map(|e| match e {
                    egui::Event::MouseWheel { unit, delta, .. } => delta.y / if *unit == egui::MouseWheelUnit::Point { 50.0 } else { 1.0 },
                    _ => 0.0,
                })
                .sum();
            (i.pointer.latest_pos(), i.modifiers, b.map(|b| i.pointer.button_pressed(b)), b.map(|b| i.pointer.button_down(b)), wheel)
        });
        if self.focus_view == vi || !self.quad {
            self.last_view = s.info(self.tool_space());
            self.view_at = rect;
        }
        let local = |p: Pos2| Vec2::new(p.x - rect.left(), p.y - rect.top());
        let over = resp.contains_pointer();
        if over {
            self.focus_view = if matches!(self.drag, Drag::None) { vi } else { self.focus_view };
        }
        let mine = self.focus_view == vi;
        if self.shelf == crate::shelf::Shelf::Animate {
            if let (true, Some(p)) = (over, pos) {
                let (o, d) = s.ray(local(p), Mat4::IDENTITY);
                let a = work_axis(&s);
                if d[a].abs() > 1e-6 {
                    self.desk.deck.at = o - d * (o[a] / d[a]);
                }
            }
            // The time tool: dragging sideways walks through the frames.
            if self.desk.deck.scrub && !mods.alt {
                if resp.dragged_by(Btn::Primary) {
                    let (a, b) = self.scene.time.view();
                    let t = (self.scene.time.now + resp.drag_delta().x * 0.25).clamp(a, b);
                    self.scene.go_to(t);
                } else if resp.drag_stopped() {
                    let t = self.scene.time.now.round();
                    self.scene.go_to(t);
                }
                (pressed[0], down[0]) = (false, false);
            }
        }
        if over && wheel != 0.0 && self.views[vi].look != Look::Camera {
            let v = &mut self.views[vi];
            let k = 0.85f32.powf(wheel);
            if let (true, Some(p)) = (s.flat, pos) {
                // Zoom towards the pointer.
                let (o, _) = s.ray(local(p), Mat4::IDENTITY);
                let mut to = o - v.center;
                to -= s.dir * to.dot(s.dir);
                v.center += to * (1.0 - k);
            }
            v.dist = (v.dist * k).clamp(1e-4, 1e6);
        }
        // ---- buttons going down
        if let (true, true, Some(p)) = (over, pressed.contains(&true) && matches!(self.drag, Drag::None), pos) {
            let at = local(p);
            let op = if mods.shift { Op::Add } else if mods.command { Op::Sub } else { Op::Set };
            ui.memory_mut(|m| if let Some(f) = m.focused() { m.surrender_focus(f) });
            if mods.alt {
                self.drag = match (pressed[0], pressed[1], pressed[2]) {
                    (true, ..) if mods.command => Drag::Nav(Nav::Zoom),
                    (true, ..) if mods.shift => Drag::Nav(Nav::Pan),
                    (true, ..) => Drag::Nav(if s.flat { Nav::Pan } else { Nav::Orbit }),
                    (_, true, _) if mods.command => Drag::ZoomBox { a: at },
                    (_, true, _) => Drag::Nav(Nav::Zoom),
                    _ => Drag::Nav(if s.flat { Nav::Pan } else { Nav::Roll }),
                };
            } else if pressed[0] && self.painting() && !self.item_mode() {
                if self.brush_down(&s, at, mods.command, mods.shift) {
                    self.drag = Drag::Brush;
                }
            } else if pressed[0] && self.sess.is_some() {
                self.press_tool(&s, at, mods.shift, mods.command, false);
            } else if pressed[1] && self.sess.as_ref().is_some_and(|t| matches!(t.kind, Kind::QuickAlign | Kind::GroundAlign)) {
                self.press_tool(&s, at, mods.shift, mods.command, true);
            } else if pressed[0] && self.item_mode() {
                let hit = self.pick_item(&s, at);
                let mut l = self.scene.sel.clone();
                match (hit, op) {
                    (Some(i), Op::Set) => l = vec![i],
                    (Some(i), Op::Add) => {
                        l.retain(|x| *x != i);
                        l.push(i)
                    }
                    (Some(i), Op::Sub) => l.retain(|x| *x != i),
                    (None, Op::Set) => l.clear(),
                    _ => {}
                }
                if l != self.scene.sel {
                    self.remember("Select Item");
                    self.select_items(l);
                }
            } else if pressed[0] && matches!(self.how.way, Some(crate::select::Way::Loop | crate::select::Way::Coplanar)) {
                let hit = self.look_at(&s, at, self.views[vi].style == Style::Wire);
                self.way_click(hit, op);
            } else if pressed[0] && self.lasso {
                self.drag = Drag::Lasso { from: at, pts: vec![at], through: self.views[vi].style == Style::Wire, op };
            } else if pressed[0] {
                let open = self.views[vi].style == Style::Wire;
                let hit = self.look_at(&s, at, open);
                let any = self.scene.mesh().is_some_and(|m| m.sel_count(self.mode) > 0);
                if hit.is_some() || (op == Op::Set && any) {
                    self.remember("Select");
                    if op == Op::Set
                        && let (Some(id), Some(m)) = (self.active(), self.scene.mesh())
                    {
                        let mut m = (**m).clone();
                        match self.mode.comp() {
                            Mode::Vert => m.sel_v.clear(),
                            Mode::Edge => m.sel_e.clear(),
                            _ => m.sel_p.clear(),
                        }
                        self.scene.set_mesh(id, m);
                    }
                }
                if let Some(h) = hit {
                    self.pick(&[h], op != Op::Sub);
                    if op == Op::Add {
                        self.link_up();
                    }
                }
                self.drag = Drag::Paint(op);
            } else if (pressed[1] || pressed[2]) && self.sess.is_none() && !self.item_mode() {
                self.drag = Drag::Lasso { from: at, pts: vec![at], through: pressed[2] || self.views[vi].style == Style::Wire, op };
            }
        }
        // ---- moving and letting go
        if let (true, Some(p)) = (mine, pos) {
            let at = local(p);
            let delta = ui.input(|i| i.pointer.delta());
            let held = down.contains(&true);
            match self.drag.clone() {
                Drag::Nav(n) => {
                    if self.views[vi].look != Look::Camera {
                        self.steer(vi, n, delta, &s);
                        s = Snap::new(&self.views[vi], size, &self.scene, reach);
                    }
                }
                Drag::Paint(op) if delta != egui::Vec2::ZERO && !self.item_mode() => {
                    if let Some(h) = self.look_at(&s, at, self.views[vi].style == Style::Wire) {
                        let m = self.scene.mesh().unwrap();
                        let has = match h {
                            Pick::Vert(v) => m.sel_v.contains(&v),
                            Pick::Edge(e) => m.sel_e.contains(&e),
                            Pick::Poly(p) => m.sel_p.contains(&p),
                        };
                        if has == (op == Op::Sub) {
                            self.pick(&[h], op != Op::Sub);
                        }
                    }
                }
                Drag::Lasso { .. } => {
                    let shape = self.how.shape;
                    if let Drag::Lasso { from, pts, .. } = &mut self.drag {
                        if shape > 0 {
                            *pts = if from.distance(at) > 2.0 { crate::select::outline(shape, *from, at) } else { vec![*from] };
                        } else if pts.last().unwrap().distance(at) > 2.0 {
                            pts.push(at);
                        }
                    }
                }
                Drag::Brush if held && delta != egui::Vec2::ZERO => self.brush_move(&s, at, mods.command, mods.shift),
                Drag::Haul { start, moved, .. } if held => {
                    if moved || start.distance(at) > 3.0 {
                        if let Drag::Haul { moved, .. } = &mut self.drag {
                            *moved = true;
                        }
                        if delta != egui::Vec2::ZERO || !moved {
                            self.haul(&s, at, mods.command, mods.shift);
                        }
                    }
                }
                _ => {}
            }
            if !held {
                match std::mem::take(&mut self.drag) {
                    Drag::Lasso { pts, through, op, .. } => {
                        let Some(id) = self.active() else { return };
                        let line = if pts.len() > 2 { pts } else { vec![] };
                        if line.is_empty() {
                            // A plain right click does nothing.
                        } else if let (Some(d), Some(m)) = (self.disp(id), self.scene.mesh().cloned()) {
                            let l = Looker::new(&m, &d, &s, self.scene.world(id), false).lasso(self.mode, &line, through);
                            self.remember("Select Lasso");
                            if op == Op::Set {
                                let mut m = (*m).clone();
                                match self.mode.comp() {
                                    Mode::Vert => m.sel_v.clear(),
                                    Mode::Edge => m.sel_e.clear(),
                                    _ => m.sel_p.clear(),
                                }
                                self.scene.set_mesh(id, m);
                            }
                            self.pick(&l, op != Op::Sub);
                        }
                    }
                    Drag::Brush => self.brush_up(&s, at),
                    // A clicked point stays; the click was the edit.
                    Drag::Haul { moved: false, fresh: true, .. } if self.sess.as_ref().is_some_and(|t| t.kind.is_pen()) => {}
                    Drag::Haul { moved: false, began: true, handle, .. } => {
                        let k = self.sess.as_ref().map(|t| t.kind);
                        if handle.is_none() && k.is_some_and(|k| !k.is_prim() && !matches!(k, Kind::Slice | Kind::PrimSlice)) {
                            // A click without dragging applies the tool with its present settings.
                            let info = s.info(self.tool_space());
                            if let Some(t) = &mut self.sess {
                                t.view = info;
                            }
                            self.refresh();
                        } else {
                            // Nothing happened, so there is nothing to undo.
                            if let (Some(t), Some((_, u))) = (&mut self.sess, self.hist.undo.pop()) {
                                t.applied = u.sess.is_some_and(|t| t.applied);
                            }
                            self.log.pop();
                        }
                    }
                    Drag::ZoomBox { a } => {
                        let r = (at - a).abs();
                        if r.max_element() > 8.0 && self.views[vi].look != Look::Camera {
                            let v = &mut self.views[vi];
                            let m = (a + at) * 0.5;
                            if let Some(c) = on_plane(s.ray(m, Mat4::IDENTITY), v.center, s.dir) {
                                v.center = c;
                                v.dist *= (r.x / size.x).max(r.y / size.y);
                            }
                            s = Snap::new(&self.views[vi], size, &self.scene, reach);
                        }
                    }
                    _ => {}
                }
            }
        }
        if resp.double_clicked() && self.sess.is_none() && !self.painting() && !self.item_mode() && self.scene.mesh().is_some_and(|m| m.sel_count(self.mode) > 0) {
            self.run(if self.mode == Mode::Edge { Cmd::Loop } else { Cmd::Connected });
        }
        // ---- what is under the pointer
        let still = matches!(self.drag, Drag::None);
        let mut hot = match &self.drag {
            Drag::Haul { handle, .. } => *handle,
            _ => None,
        };
        if mine {
            self.hover = None;
            self.hover_item = None;
        }
        if let (true, true, Some(p)) = (over, still, pos) {
            if self.sess.is_some() {
                hot = self.hit_grip(&s, local(p));
                if matches!(self.sess.as_ref().unwrap().kind, Kind::LoopSlice) && self.mode == Mode::Edge && !self.sess.as_ref().unwrap().applied {
                    self.hover = self.look_at(&s, local(p), false);
                }
            } else if self.painting() && !self.item_mode() {
                // The brush circle shows what will be touched.
            } else if self.item_mode() {
                self.hover_item = self.pick_item(&s, local(p));
            } else {
                self.hover = self.look_at(&s, local(p), self.views[vi].style == Style::Wire);
            }
        }
        self.paint(ui, rect, vi, &s, if mine { hot } else { None });
        self.view_bar(ui, rect, vi, &s);
    }

    fn paint(&mut self, ui: &mut egui::Ui, rect: Rect, vi: usize, s: &Snap, hot: Option<Handle>) {
        let v = self.views[vi].clone();
        let item_mode = self.item_mode();
        let active = self.active();
        let mut parts = vec![];
        self.tris = 0;
        // Marks of the shader tree and of the pictures it uses.
        use std::hash::{Hash, Hasher};
        let (recipe, dots) = {
            let mut h = std::hash::DefaultHasher::new();
            format!("{:?}{:?}", self.scene.layers, self.scene.materials).hash(&mut h);
            let mut k = std::hash::DefaultHasher::new();
            self.scene.images.iter().for_each(|i| (Arc::as_ptr(&i.px) as usize).hash(&mut k));
            (h.finish(), k.finish())
        };
        let moves = self.scene.layers.iter().any(|l| l.place.world || matches!(l.kind, crate::shade::Kind::Gradient { input: 1, .. }));
        let mut images: Vec<(usize, u64, Picture)> = self.scene.images.iter().enumerate().map(|(i, p)| (i, Arc::as_ptr(&p.px) as u64, p.clone())).collect();
        for id in self.scene.items.iter().filter(|i| matches!(i.what, What::Mesh(_) | What::Instance(_) | What::Replica(..))).map(|i| i.id).collect::<Vec<_>>() {
            if !self.scene.shown(id) {
                continue;
            }
            let Some((m, d)) = self.seen(id) else { continue };
            let (on, chosen) = (Some(id) == active, self.scene.sel.contains(&id));
            let wire = v.style == Style::Wire;
            self.tris += d.tris.len();
            let mut h = std::hash::DefaultHasher::new();
            (Arc::as_ptr(&d) as usize, Arc::as_ptr(&m) as usize, self.mode, on, chosen, wire, self.show_verts).hash(&mut h);
            recipe.hash(&mut h);
            if moves {
                self.scene.world(id).to_cols_array().map(f32::to_bits).hash(&mut h);
            }
            let heat = self.shown_map().filter(|_| on);
            heat.hash(&mut h);
            let key = h.finish();
            // Two views may show the same item in different styles.
            let slot = id * 2 + wire as u32;
            if self.geo.get(&slot).is_none_or(|g| g.key != key || g.geo.live && g.dots != dots) {
                self.versions += 1;
                let g = build_geo(&d, &m, &self.scene, id, slot, heat.and_then(|h| m.map(&h)), self.mode, on, chosen, wire, self.show_verts);
                self.geo.insert(slot, GeoCache { key, dots, version: self.versions, geo: Arc::new(g) });
            }
            let c = &self.geo[&slot];
            images.extend(c.geo.pics.iter().map(|(k, p)| (*k, c.version, p.clone())));
            parts.push(Part {
                key: slot as u64 + 16,
                version: c.version,
                geo: c.geo.clone(),
                model: self.scene.world(id),
                surface: !wire,
                soft: false,
                lines: wire || v.wire || !d.curves.is_empty() || (on && !item_mode && !(self.painting() && d.tris.len() > 4000)) || (chosen && item_mode),
            });
        }
        self.hair_parts(&mut parts, recipe, dots, v.style == Style::Wire);
        let step = App::unit_scale(s.pixel(v.center));
        let mut g = Geo::default();
        if v.grid {
            let mut faint = Geo::default();
            grid(&mut g, &mut faint, s, &v, step);
            self.versions += 1;
            parts.push(Part { key: vi as u64 + 8, version: self.versions, geo: Arc::new(faint), model: Mat4::IDENTITY, surface: false, lines: true, soft: true });
        }
        if v.helpers {
            helper_items(self, &mut g, v.look == Look::Camera);
        }
        // Highlight below the pointer.
        if let (Some(h), Some(id)) = (self.hover, active)
            && self.focus_view == vi
            && let Some(d) = self.disp(id)
        {
            let w = self.scene.world(id);
            let m = self.scene.mesh().unwrap().clone();
            let mut edge = |e: E, width: f32| {
                if let Some((_, l)) = d.lines.iter().find(|l| l.0 == e) {
                    l.windows(2).for_each(|q| g.line(w.transform_point3(d.pos[q[0] as usize]), w.transform_point3(d.pos[q[1] as usize]), ROLL, width));
                }
            };
            match h {
                Pick::Vert(v) if (v as usize) < m.pos.len() => g.point(w.transform_point3(d.at(v)), ROLL, 5.5),
                Pick::Edge(e) => edge(e, 2.8),
                Pick::Poly(p) if (p as usize) < m.polys.len() => {
                    let v = &m.polys[p as usize].v;
                    (0..v.len()).for_each(|i| edge(ek(v[i], v[(i + 1) % v.len()]), 2.0));
                }
                _ => {}
            }
        }
        self.versions += 1;
        parts.push(Part { key: vi as u64, version: self.versions, geo: Arc::new(g), model: Mat4::IDENTITY, surface: false, lines: true, soft: false });
        let scale = ui.ctx().pixels_per_point();
        let frame = Frame { parts, view: s.view, proj: s.proj, plain: v.style == Style::Shaded, solid: v.style == Style::Solid && !(self.painting() || self.checker || self.shelf == crate::shelf::Shelf::Paint), back: BACK, scale, images, checker: self.checker };
        if let Some(gpu) = self.gpu.clone() {
            let px = (rect.width() * scale, rect.height() * scale);
            ui.painter_at(rect).add(egui::PaintCallback {
                rect,
                callback: Arc::new(egui_glow::CallbackFn::new(move |_, p| {
                    if let Ok(mut g) = gpu.lock() {
                        g.paint(p.gl(), &frame, px);
                    }
                })),
            });
        }
        // ---- flat overlays
        let paint = ui.painter_at(rect);
        let to = |p: Vec2| Pos2::new(rect.left() + p.x, rect.top() + p.y);
        for g in self.grips(s) {
            let c = if hot == Some(g.h) { HOT } else { g.color };
            let w = if hot == Some(g.h) { 2.5 } else { 1.6 };
            let l: Vec<Pos2> = g.line.iter().map(|p| to(*p)).collect();
            if let Handle::Plane(_) = g.h {
                paint.add(egui::Shape::line(l, Stroke::new(w * 0.8, c)));
                continue;
            }
            let (a, b) = (l[0], *l.last().unwrap());
            if l.len() > 2 || a != b {
                paint.add(egui::Shape::line(l, Stroke::new(w, c)));
            }
            match g.tip {
                Tip::Arrow => {
                    let d = (b - a).normalized();
                    let n = egui::vec2(-d.y, d.x);
                    paint.add(egui::Shape::convex_polygon(vec![b + d * 9.0, b + n * 4.5, b - n * 4.5], c, Stroke::NONE));
                }
                Tip::Box => {
                    paint.rect_filled(Rect::from_center_size(b, egui::vec2(8.0, 8.0)), 1.0, c);
                }
                Tip::Dot => {
                    paint.circle(b, 5.0, Color32::from_black_alpha(60), Stroke::new(1.8, c));
                }
                Tip::None => {}
            }
        }
        if self.falloff.kind == Fall::Screen && self.sess.as_ref().is_some_and(|t| t.kind.is_deform()) {
            paint.circle_stroke(to(self.falloff.spot), self.falloff.radius, Stroke::new(1.5, GUIDE));
        }
        if self.focus_view == vi {
            match &self.drag {
                Drag::Lasso { pts, .. } => {
                    let mut l: Vec<Pos2> = pts.iter().map(|p| to(*p)).collect();
                    l.push(l[0]);
                    paint.add(egui::Shape::line(l, Stroke::new(1.2, HANDLE)));
                }
                Drag::ZoomBox { a } => {
                    if let Some(p) = ui.input(|i| i.pointer.latest_pos()) {
                        paint.rect_stroke(Rect::from_two_pos(to(*a), p), 0.0, Stroke::new(1.2, HANDLE), egui::StrokeKind::Middle);
                    }
                }
                _ => {}
            }
        }
        if v.look == Look::Camera {
            // Everything outside the picture is darkened.
            let pic = self.scene.render.w as f32 / self.scene.render.h.max(1) as f32;
            let r = rect.size();
            let k = if r.x / r.y > pic { egui::vec2(r.y * pic, r.y) } else { egui::vec2(r.x, r.x / pic) };
            let f = Rect::from_center_size(rect.center(), k);
            for q in [
                Rect::from_min_max(rect.min, Pos2::new(f.left(), rect.bottom())),
                Rect::from_min_max(Pos2::new(f.right(), rect.top()), rect.max),
                Rect::from_min_max(rect.min, Pos2::new(rect.right(), f.top())),
                Rect::from_min_max(Pos2::new(rect.left(), f.bottom()), rect.max),
            ] {
                paint.rect_filled(q, 0.0, Color32::from_black_alpha(70));
            }
        }
        if let (true, true, Some(p)) = (self.painting() && !item_mode, self.focus_view == vi, ui.input(|i| i.pointer.latest_pos()))
            && rect.contains(p)
        {
            paint.circle_stroke(p, self.paint.size, Stroke::new(1.4, HANDLE));
            paint.circle_stroke(p, self.paint.size * self.paint.hard, Stroke::new(0.7, HANDLE.gamma_multiply(0.6)));
            let l: Vec<Pos2> = self.comb_line().iter().chain(&self.paint_line()).map(|p| to(*p)).collect();
            if l.len() > 1 {
                paint.add(egui::Shape::line(l, Stroke::new(1.8, HANDLE)));
            }
        }
        self.marks(&paint, rect, s);
        self.hud(&paint, rect, vi, s, step);
        if self.quad && self.focus_view == vi {
            paint.rect_stroke(rect, 0.0, Stroke::new(1.0, rgb(255, 170, 0)), egui::StrokeKind::Inside);
        }
    }

    /// The hairs of every mesh that carries fur, as lines: as many as Display Density asks for.
    fn hair_parts(&mut self, parts: &mut Vec<Part>, recipe: u64, dots: u64, wire: bool) {
        use std::hash::{Hash, Hasher};
        let l: Vec<u32> = self.scene.items.iter().filter(|i| crate::hair::hairy(&self.scene, i) && self.scene.shown(i.id)).map(|i| i.id).collect();
        for id in l {
            let Some((m, d)) = self.seen(id) else { continue };
            let world = self.scene.world(id);
            let mut h = std::hash::DefaultHasher::new();
            (Arc::as_ptr(&m) as usize, Arc::as_ptr(&d) as usize, recipe, dots).hash(&mut h);
            // Hair hangs down, so turning the item changes it.
            (Mat3::from_mat4(world).to_cols_array()).map(f32::to_bits).hash(&mut h);
            let key = h.finish();
            let slot = 0x4000_0000 + id;
            let wait = self.comb.defer && self.combing();
            if self.geo.get(&slot).is_none_or(|g| g.key != key && !wait) {
                let geo = build_hair(&self.scene, &d, &m, id, world);
                self.versions += 1;
                self.geo.insert(slot, GeoCache { key, dots, version: self.versions, geo: Arc::new(geo) });
            }
            let c = &self.geo[&slot];
            if !wire {
                parts.push(Part { key: slot as u64 + 16, version: c.version, geo: c.geo.clone(), model: world, surface: false, lines: true, soft: false });
            }
        }
    }
    /// Moves the view by a stretch of the mouse.
    pub fn steer(&mut self, vi: usize, n: Nav, delta: egui::Vec2, s: &Snap) {
        let v = &mut self.views[vi];
        let k = s.pixel(v.center);
        match n {
            Nav::Orbit => {
                v.yaw -= delta.x * 0.008;
                v.pitch = (v.pitch - delta.y * 0.008).clamp(-1.55, 1.55);
            }
            Nav::Pan => v.center -= s.x * delta.x * k - s.y * delta.y * k,
            Nav::Zoom => v.dist = (v.dist * (-(delta.x - delta.y) * 0.008).exp()).clamp(1e-4, 1e6),
            Nav::Roll => v.roll += delta.x * 0.008,
        }
    }

    pub fn second_eye(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let reach = self.bounds(None).map(|(a, b)| a.length().max(b.length())).unwrap_or(1.0).max(5.0);
        let s = Snap::new(&self.views[1], Vec2::new(rect.width(), rect.height()), &self.scene, reach);
        self.paint(ui, rect, 1, &s, None);
    }

    /// The nearest visible surface below the pointer, in tool space: this mesh, or the others.
    fn ground_hit(&mut self, s: &Snap, at: Vec2, own: bool) -> Option<Vec3> {
        let me = self.active();
        let mut ids: Vec<u32> = self.scene.items.iter().map(|i| i.id).filter(|i| self.scene.shown(*i)).collect();
        ids.retain(|i| (Some(*i) == me) == own);
        let mut best: Option<(f32, Vec3)> = None;
        for i in ids {
            let w = self.scene.world(i);
            let Some((m, d)) = self.seen(i) else { continue };
            if let Some((_, p, _)) = Looker::new(&m, &d, s, w, false).surface(at) {
                let p = w.transform_point3(p);
                let r = p.distance(s.eye);
                if best.is_none_or(|b| r < b.0) {
                    best = Some((r, p));
                }
            }
        }
        best.map(|b| self.tool_space().inverse().transform_point3(b.1))
    }
    /// Where a clicked point goes.
    fn pen_point(&mut self, s: &Snap, at: Vec2) -> Option<Vec3> {
        let t = self.sess.as_ref()?;
        let (k, last, held) = (t.kind, t.pts.last().copied(), t.land.is_some());
        let space = self.tool_space();
        if k == Kind::Tack {
            // Only what stays in place counts, not the part that is on its way.
            let (o, d) = s.ray(at, space);
            return t.land.as_ref()?.bvh.hit(o, d, 0.0, f32::INFINITY, false).map(|h| o + d * h.t);
        }
        if k.on_surface() && k != Kind::MeshPaint || k.is_measure() {
            // Close to a point or an edge of the mesh, that is where it lands.
            let id = self.active()?;
            let (d, m) = (self.disp(id)?, self.scene.mesh()?.clone());
            let l = Looker::new(&m, &d, s, space, false);
            if let Some(v) = l.vert(at, 9.0) {
                return Some(m.pos[v as usize]);
            }
            if k == Kind::Weld {
                return None;
            }
            if k != Kind::TopoPen
                && let Some(e) = l.edge(at, 9.0)
            {
                let (a, b) = (m.pos[e.0 as usize], m.pos[e.1 as usize]);
                let i = s.info(space);
                let ((p, za), (q, zb)) = (i.project(a), i.project(b));
                // The share on screen, put right for the perspective.
                let x = ((at - p).dot(q - p) / (q - p).length_squared().max(1e-9)).clamp(0.0, 1.0);
                let x = x * za / (zb + (za - zb) * x).max(1e-9);
                return Some(a.lerp(b, x));
            }
        }
        if k.on_surface() || k.is_measure() || held {
            let own = matches!(k, Kind::EdgeSlice | Kind::MeshPaint);
            if let Some(p) = self.ground_hit(s, at, own).or_else(|| if own { None } else { self.ground_hit(s, at, true) }) {
                return Some(p);
            }
            if own {
                return None;
            }
        }
        // Later points stay on the level of the last one.
        let o = last.filter(|_| !k.is_measure()).map(|p| space.transform_point3(p)).unwrap_or(Vec3::ZERO);
        let mut q = on_plane(s.ray(at, Mat4::IDENTITY), o, Vec3::AXES[work_axis(s)])?;
        if self.snap {
            let step = App::unit_scale(s.pixel(q));
            q = (q / step).round() * step;
        }
        Some(space.inverse().transform_point3(q))
    }
    fn press_pen(&mut self, s: &Snap, at: Vec2, shift: bool, handle: Option<Handle>) {
        let Some(t) = self.sess.clone() else { return };
        let k = t.kind;
        let view = s.info(self.tool_space());
        if shift && t.applied || k == Kind::Tack {
            self.rebase();
        }
        let old = if shift { None } else { handle };
        if let Some(Handle::Point(i)) = old {
            if i == 0 && t.pts.len() > 2 && t.params.has("closed") && !t.params.b("closed") {
                self.begin();
                self.sess.as_mut().unwrap().params.set("closed", 1.0);
                return self.refresh();
            }
            if !k.is_measure() {
                self.begin();
            }
            let hit = t.pts.get(i).copied();
            self.drag = Drag::Haul { handle: old, start: at, last: at, p0: t.params, f0: self.falloff.clone(), turn: 0.0, moved: false, hit, fresh: false, began: !k.is_measure() };
            return;
        }
        let Some(p) = self.pen_point(s, at) else {
            return self.say(match k {
                Kind::Weld => "Click a vertex of the mesh",
                Kind::EdgeSlice | Kind::MeshPaint => "Click on the surface of the mesh",
                Kind::Tack => "Click on a surface the part can be set down on",
                _ => "The view shows the work plane edge-on; turn the view a little",
            });
        };
        if k.is_measure() {
            let t = self.sess.as_mut().unwrap();
            if t.pts.len() >= if k == Kind::Ruler { 2 } else { 3 } {
                t.pts.clear();
            }
        } else {
            self.begin();
        }
        let t = self.sess.as_mut().unwrap();
        t.view = view;
        t.pts.push(p);
        // The vertex that was clicked can still be dragged away.
        t.only = if k == Kind::TopoPen { t.base.pos.iter().position(|q| *q == p).map(|i| vec![i as u32]) } else { None };
        let (n, p0) = (t.pts.len(), t.params.clone());
        self.refresh();
        self.drag =
            Drag::Haul { handle: Some(Handle::Point(n - 1)), start: at, last: at, p0, f0: self.falloff.clone(), turn: 0.0, moved: false, hit: Some(p), fresh: true, began: !k.is_measure() };
    }
    fn haul_pen(&mut self, s: &Snap, handle: Option<Handle>, from: Option<Vec3>, at: Vec2, ctrl: bool, fresh: bool) {
        let (Some(Handle::Point(i)), Some(o)) = (handle, from) else { return };
        let Some(t) = self.sess.clone() else { return };
        if t.kind.is_sketch() {
            let far = t.pts.last().map(|p| t.view.project(*p).0.distance(at)).unwrap_or(99.0);
            if far >= 5.0
                && let Some(p) = self.pen_point(s, at)
            {
                if t.kind == Kind::Tack {
                    self.sess.as_mut().unwrap().pts.clear();
                }
                self.sess.as_mut().unwrap().pts.push(p);
                self.refresh();
            }
            return;
        }
        let space = self.tool_space();
        if fresh
            && t.kind == Kind::TopoPen
            && let Some(v) = t.only.as_ref().and_then(|v| v.first().copied())
        {
            // Pulling a vertex moves it over the background instead of starting a polygon.
            let Some(p) = self.ground_hit(s, at, false).or_else(|| on_plane(s.ray(at, space), o, Mat3::from_mat4(space).inverse() * s.dir)) else { return };
            let t = self.sess.as_mut().unwrap();
            t.pts.truncate(i);
            Arc::make_mut(&mut t.base).pos[v as usize] = p;
            return self.refresh();
        }
        let p = if t.land.is_some() || t.kind.on_surface() || t.kind.is_measure() {
            self.pen_point(s, at)
        } else {
            let n = Vec3::AXES[work_axis(s)];
            let n = if n.dot(s.dir).abs() < 0.17 { s.dir } else { n };
            on_plane(s.ray(at, Mat4::IDENTITY), space.transform_point3(o), n).map(|p| space.inverse().transform_point3(p))
        };
        let Some(mut p) = p else { return };
        if ctrl {
            let d = p - o;
            let a = (0..3).max_by(|a, b| d[*a].abs().total_cmp(&d[*b].abs())).unwrap();
            p = o + Vec3::AXES[a] * d[a];
        }
        if let Some(t) = &mut self.sess
            && i < t.pts.len()
        {
            t.pts[i] = p;
        }
        self.refresh();
    }

    /// What the ruler or the protractor shows.
    pub fn measure(&self, p: &[Vec3]) -> Option<String> {
        let w = self.tool_space();
        let p: Vec<Vec3> = p.iter().map(|p| w.transform_point3(*p)).collect();
        match (self.sess.as_ref()?.kind, &p[..]) {
            (Kind::Ruler, [a, b]) => {
                let d = (*b - *a).abs();
                Some(format!("{}   (X {}, Y {}, Z {})", crate::ui::length(a.distance(*b)), crate::ui::length(d.x), crate::ui::length(d.y), crate::ui::length(d.z)))
            }
            (Kind::Protractor, [a, b, c]) => Some(format!("{:.2} degrees", (*a - *b).angle_between(*c - *b).to_degrees())),
            _ => None,
        }
    }
    /// Lengths written into the view.
    fn marks(&self, paint: &egui::Painter, rect: Rect, s: &Snap) {
        let font = egui::FontId::proportional(13.0);
        let to = |p: Vec2| Pos2::new(rect.left() + p.x, rect.top() + p.y);
        let write = |p: Pos2, t: String, c: Color32| {
            let g = paint.layout_no_wrap(t, font.clone(), c);
            let r = Rect::from_center_size(p, g.size());
            paint.rect_filled(r.expand(3.0), 3.0, Color32::from_black_alpha(170));
            paint.galley(r.min, g, c);
        };
        if let Some(t) = self.sess.as_ref().filter(|t| t.kind.is_measure())
            && let Some(l) = self.measure(&t.pts)
        {
            let i = s.info(self.tool_space());
            let at = if t.kind == Kind::Ruler { (t.pts[0] + t.pts[1]) * 0.5 } else { t.pts[1] };
            write(to(i.project(at).0) - egui::vec2(0.0, 18.0), l, HOT);
        }
        if !self.dims {
            return;
        }
        let Some(m) = self.scene.mesh() else { return };
        let mode = if self.item_mode() { Mode::Poly } else { self.mode };
        let Some((a, b)) = m.bounds(&m.work_verts(mode)) else { return };
        let i = s.info(self.model());
        let w = self.model();
        for k in 0..3 {
            let (mut p, mut q) = (a, a);
            q[k] = b[k];
            // Along the front lower edges of the box around it.
            if k != 2 {
                (p.z, q.z) = (b.z, b.z);
            } else {
                (p.x, q.x) = (b.x, b.x);
            }
            let ((x, u), (y, v)) = (i.project(p), i.project(q));
            if u <= 0.0 || v <= 0.0 {
                continue;
            }
            paint.line_segment([to(x), to(y)], Stroke::new(1.5, AXIS[k]));
            write(to((x + y) * 0.5), crate::ui::length(w.transform_point3(p).distance(w.transform_point3(q))), AXIS[k].lerp_to_gamma(Color32::WHITE, 0.4));
        }
    }
}

/// The way the selected items travel, with a dot for every frame. What they hang on stands still for this.
fn ways(app: &App, g: &mut Geo) {
    let k = &app.desk.deck;
    if !(k.path || k.chart) {
        return;
    }
    let (a, b) = app.scene.time.view();
    let n = (b - a).round().clamp(1.0, 2000.0) as i32;
    for i in app.scene.sel.iter().filter_map(|i| app.scene.get(*i)).filter(|i| i.keys.iter().any(|k| k.chan < 3)) {
        let up = i.parent.map(|p| app.scene.world(p)).unwrap_or(Mat4::IDENTITY);
        let at = |f: f32| up.transform_point3(Vec3::from_array(std::array::from_fn(|c| i.keys.iter().find(|k| k.chan as usize == c).map_or(i.pos[c], |k| k.at(f)))));
        let pts: Vec<Vec3> = (0..=n).map(|f| at(a + f as f32)).collect();
        if k.path {
            pts.windows(2).for_each(|w| g.line(w[0], w[1], [0.95, 0.75, 0.2], 1.4));
        }
        for (f, p) in pts.iter().enumerate() {
            let t = a + f as f32;
            let key = i.keys.iter().any(|k| k.chan < 3 && k.keys.iter().any(|k| (k.t - t).abs() < 0.5));
            if key || k.chart {
                g.point(*p, if key { [1.0, 1.0, 1.0] } else { [0.3, 0.85, 0.5] }, if key { 6.0 } else { 3.0 });
            }
        }
    }
}
