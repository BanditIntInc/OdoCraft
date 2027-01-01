//! Brushes that work on what sticks out of a surface: the curves that guide hair, and loose points
//! that stand for particles. They act on everything within the circle on the screen.
use crate::app::*;
use crate::disp::Disp;
use crate::hair;
use crate::mesh::*;
use crate::paint::{Brush, fall};
use crate::view::*;
use glam::{Mat3, Quat, Vec2, Vec3};
use std::sync::Arc;

/// Maps of loose points: how large, and how faded the particle is.
pub const SIZE: &str = "Particle Size";
pub const FADE: &str = "Particle Dissolve";

/// Settings of the hair brushes, and what a stroke remembers.
#[derive(Clone)]
pub struct Comb {
    /// How quickly a brush takes hold from the root towards the tip.
    pub tip: f32,
    pub defer: bool,
    pub back: bool,
    pub collide: bool,
    pub offset: f32,
    pub color: [f32; 3],
    /// Curves that particles turn into follow along when the time moves.
    pub auto: bool,
    stroke: Option<Stroke>,
}
impl Default for Comb {
    fn default() -> Comb {
        Comb { tip: 1.75, defer: false, back: false, collide: false, offset: 0.0, color: [0.95, 0.75, 0.3], auto: false, stroke: None }
    }
}
#[derive(Clone)]
struct Stroke {
    from: Vec2,
    at: Vec2,
    /// The mesh as it was, and the share of every point, for the brush that holds on.
    base: Arc<Mesh>,
    held: Vec<(u32, f32)>,
    /// A line drawn so far, as places on the screen, and where it begins on the surface.
    line: Vec<Vec2>,
    root: Vec3,
    step: u32,
}

impl Brush {
    pub fn on_hair(self) -> bool {
        (Brush::Blow as usize..=Brush::SketchGuides as usize).contains(&(self as usize))
    }
    pub fn on_grains(self) -> bool {
        self as usize >= Brush::GrainSmooth as usize
    }
}
/// Points that belong to no polygon and no curve.
pub fn loose(m: &Mesh) -> Vec<u32> {
    let mut used = vec![false; m.pos.len()];
    m.polys.iter().flat_map(|p| &p.v).chain(m.curves.iter().flat_map(|c| &c.v)).for_each(|v| used[*v as usize] = true);
    (0..m.pos.len() as u32).filter(|v| !used[*v as usize]).collect()
}

/// Lifts a guide out of the surface and keeps it as long as it was.
fn settle(d: &Disp, old: &[Vec3], new: &mut [Vec3], by: f32, keep: bool) {
    for _ in 0..if keep { 4 } else { 1 } {
        hair::lift_out(d, new, by);
        if keep {
            hair::keep_steps(old, new);
        }
    }
}
/// Everything a touch needs to know about the view.
struct Touch<'a> {
    s: &'a Snap,
    space: glam::Mat4,
    at: Vec2,
    went: Vec2,
    size: f32,
    hard: f32,
    power: f32,
}
impl Touch<'_> {
    fn back(&self) -> Mat3 {
        Mat3::from_mat4(self.space).inverse()
    }
    /// A way on the screen, in the space of the mesh, as it looks at a point.
    fn way(&self, p: Vec3, d: Vec2) -> Vec3 {
        self.back() * ((self.s.x * d.x - self.s.y * d.y) * self.s.pixel(self.space.transform_point3(p)))
    }
}

/// One touch of a hair brush.
fn guides(m: &mut Mesh, d: &Disp, b: Brush, t: &Touch, c: &Comb) -> bool {
    let info = t.s.info(t.space);
    let look = (t.back() * t.s.dir).normalize_or_zero();
    struct One {
        v: Vec<u32>,
        old: Vec<Vec3>,
        w: Vec<f32>,
        up: Vec3,
    }
    let mut l: Vec<One> = vec![];
    for k in m.curves.iter().filter(|k| hair::is_guide(k) && !hair::look(m, k).1) {
        let old: Vec<Vec3> = k.v.iter().map(|v| m.pos[*v as usize]).collect();
        let p: Vec<(Vec2, f32)> = old.iter().map(|q| info.project(*q)).collect();
        if p.iter().any(|q| q.1 <= 0.0) {
            continue;
        }
        let n = old.len();
        // Between two points the line itself counts.
        let near: Vec<f32> = p.windows(2).map(|q| dist_to_line(t.at, &[q[0].0, q[1].0])).collect();
        let w: Vec<f32> = (0..n)
            .map(|i| {
                let r = near[i.saturating_sub(1)].min(near[i.min(n - 2)]).max(p[i].0.distance(t.at) * 0.35);
                let share = (i as f32 / (n - 1) as f32 * c.tip).clamp(0.0, 1.0);
                fall(r / t.size, t.hard) * if b == Brush::RootPuff { 1.0 } else { share }
            })
            .collect();
        if w.iter().all(|w| *w <= 0.0) {
            continue;
        }
        let up = if d.tris.is_empty() { None } else { d.bvh().closest(old[0], f32::INFINITY).map(|h| d.nrm[h.1 as usize].iter().sum::<Vec3>().normalize_or(Vec3::Y)) };
        let up = up.unwrap_or((old[1] - old[0]).normalize_or(Vec3::Y));
        if !c.back && up.dot(look) > 0.35 {
            continue;
        }
        l.push(One { v: k.v.clone(), old, w, up });
    }
    if l.is_empty() {
        return false;
    }
    // The common direction at every share of the length, for evening out.
    let parts = 16;
    let mut mean = vec![Vec3::ZERO; parts + 1];
    if b == Brush::SmoothGuides {
        for g in &l {
            let n = g.old.len();
            for (k, m) in mean.iter_mut().enumerate() {
                let i = (k * (n - 1) / parts).min(n - 2);
                *m += (g.old[i + 1] - g.old[i]).normalize_or_zero() * g.w[i + 1].max(0.05);
            }
        }
    }
    for g in &l {
        let n = g.old.len();
        let mut new = g.old.clone();
        let most = g.w.iter().copied().fold(0.0, f32::max);
        let steps: Vec<Vec3> = g.old.windows(2).map(|w| w[1] - w[0]).collect();
        match b {
            Brush::Comb => (1..n).for_each(|i| new[i] += t.way(g.old[i], t.went) * g.w[i] * (t.power.abs() * 2.0).min(1.0)),
            Brush::Blow => (1..n).for_each(|i| new[i] += look * t.way(g.old[i], Vec2::X).length() * t.size * 0.12 * g.w[i] * t.power),
            Brush::Separate => {
                for i in 1..n {
                    let (p, _) = info.project(g.old[i]);
                    let o = (p - t.at).normalize_or_zero();
                    new[i] += t.way(g.old[i], o * t.size * 0.08) * g.w[i] * t.power;
                }
            }
            Brush::SmoothGuides => {
                for i in 1..n {
                    let to = mean[((i - 1) * parts / (n - 1)).min(parts)].normalize_or(steps[i - 1].normalize_or(g.up));
                    let d = steps[i - 1].normalize_or(g.up);
                    new[i] = new[i - 1] + d.lerp(to, (g.w[i] * t.power.abs()).min(1.0)).normalize_or(d);
                }
            }
            Brush::Curl => {
                let axis = look;
                let mut a = 0.0;
                for i in 1..n {
                    a += g.w[i] * t.power * 0.35;
                    new[i] = new[i - 1] + Quat::from_axis_angle(axis, a) * steps[i - 1];
                }
            }
            Brush::RootPuff => {
                for i in 1..n {
                    let d = steps[i - 1].normalize_or(g.up);
                    let share = 1.0 - (i - 1) as f32 / (n - 1) as f32;
                    let e = (d + g.up * t.power * most * share * share * 0.4).normalize_or(d);
                    // It never goes below the skin.
                    new[i] = new[i - 1] + if e.dot(g.up) < 0.02 { (e - g.up * (e.dot(g.up) - 0.02)).normalize_or(d) } else { e };
                }
            }
            Brush::Stretch => {
                let k = (1.0 + t.power * most * 0.1).max(0.1);
                (1..n).for_each(|i| new[i] = g.old[0] + (g.old[i] - g.old[0]) * k);
            }
            _ => {}
        }
        if b != Brush::Stretch {
            hair::keep_steps(&g.old, &mut new);
        }
        if c.collide {
            settle(d, &g.old, &mut new, c.offset, b != Brush::Stretch);
        }
        if new.iter().all(|p| p.is_finite()) {
            g.v.iter().zip(new).for_each(|(v, q)| m.pos[*v as usize] = q);
        }
    }
    true
}

/// One touch of a brush for loose points.
fn grains(m: &mut Mesh, b: Brush, t: &Touch) -> bool {
    let info = t.s.info(t.space);
    let look = (t.back() * t.s.dir).normalize_or_zero();
    let near: Vec<(u32, f32, Vec2)> = loose(m)
        .into_iter()
        .filter_map(|v| {
            let (p, z) = info.project(m.pos[v as usize]);
            let w = if z > 0.0 { fall(p.distance(t.at) / t.size, t.hard) } else { 0.0 };
            (w > 0.0).then_some((v, w, p))
        })
        .collect();
    if near.is_empty() {
        return false;
    }
    let old = m.pos.clone();
    let sum: f32 = near.iter().map(|n| n.1).sum();
    let mid = near.iter().map(|(v, w, _)| old[*v as usize] * *w).sum::<Vec3>() / sum;
    if matches!(b, Brush::Size | Brush::Dissolve) {
        let map = m.map_mut(if b == Brush::Size { SIZE } else { FADE });
        for (v, w, _) in near {
            let x = &mut map.val[v as usize];
            // A size of zero stands for "as it came".
            *x = if b == Brush::Size { (if *x <= 0.0 { 1.0 } else { *x } * (1.0 + 0.12 * w * t.power)).clamp(0.01, 100.0) } else { (*x + 0.12 * w * t.power).clamp(0.0, 1.0) };
        }
        return true;
    }
    for (v, w, p) in &near {
        let (q, w) = (old[*v as usize], *w);
        let to = t.at - *p;
        m.pos[*v as usize] = match b {
            Brush::Smudge2 => q + t.way(q, t.went) * w * (t.power.abs() * 2.0).min(1.0),
            Brush::Gather => q + t.way(q, to) * w * t.power * 0.15,
            Brush::GatherLine => {
                // Only across the way the brush goes.
                let d = t.went.normalize_or_zero();
                q + t.way(q, to - d * to.dot(d)) * w * t.power * 0.2
            }
            Brush::Whirl => {
                let a = w * t.power * 0.15;
                let r = *p - t.at;
                q + t.way(q, Vec2::from_angle(a).rotate(r) - r)
            }
            Brush::Level => q - look * (q - mid).dot(look) * w * (t.power * 0.5).min(1.0),
            _ => {
                // Even spacing: towards the middle of the nearest few.
                let mut l: Vec<(f32, Vec3)> = near.iter().filter(|n| n.0 != *v).map(|n| (old[n.0 as usize].distance_squared(q), old[n.0 as usize])).collect();
                l.sort_by(|a, b| a.0.total_cmp(&b.0));
                l.truncate(6);
                if l.is_empty() { q } else { q.lerp(l.iter().map(|x| x.1).sum::<Vec3>() / l.len() as f32, w * t.power.abs() * 0.4) }
            }
        };
    }
    true
}

impl App {
    /// A stroke of these brushes begins. They need no surface below the pointer, only the line needs one.
    pub fn comb_down(&mut self, s: &Snap, at: Vec2, ctrl: bool, shift: bool) -> bool {
        let (Some(b), Some(id)) = (self.paint.brush, self.active()) else { return false };
        let (Some(d), Some(m)) = (self.disp(id), self.scene.mesh().cloned()) else { return false };
        let space = self.scene.world(id);
        if b.on_hair() && b != Brush::SketchGuides && !m.curves.iter().any(hair::is_guide) {
            self.warn("This mesh has no guides yet. Press Create Guides or Sketch Guides first");
            return false;
        }
        if b.on_grains() && b != Brush::GrainPaint && loose(&m).is_empty() {
            self.warn("This mesh has no loose points. Press Particles To Mesh, or paint some with Particle Paint");
            return false;
        }
        let mut root = Vec3::ZERO;
        if b == Brush::SketchGuides {
            let Some((_, hit, _)) = Looker::new(&m, &d, s, space, false).surface(at) else {
                self.say("Begin on the surface of the mesh");
                return false;
            };
            root = hit;
        }
        self.remember(b.label());
        let mut held = vec![];
        if matches!(b, Brush::MoveGuides | Brush::Move2) {
            let info = s.info(space);
            let w = |v: u32, tip: f32| {
                let (p, z) = info.project(m.pos[v as usize]);
                if z > 0.0 { fall(p.distance(at) / self.paint.size, self.paint.hard) * tip } else { 0.0 }
            };
            held = if b.on_hair() {
                m.curves.iter().filter(|c| hair::is_guide(c) && !hair::look(&m, c).1).flat_map(|c| c.v.iter().enumerate().map(|(i, v)| (*v, w(*v, (i as f32 / (c.v.len() - 1) as f32 * self.comb.tip).min(1.0))))).filter(|x| x.1 > 0.0).collect()
            } else {
                loose(&m).into_iter().map(|v| (v, w(v, 1.0))).filter(|x| x.1 > 0.0).collect()
            };
        }
        self.comb.stroke = Some(Stroke { from: at, at, base: m, held, line: vec![at], root, step: 0 });
        if !matches!(b, Brush::MoveGuides | Brush::Move2 | Brush::SketchGuides) {
            self.comb_touch(s, at, Vec2::ZERO, ctrl, shift);
        }
        true
    }
    fn comb_touch(&mut self, s: &Snap, at: Vec2, went: Vec2, ctrl: bool, shift: bool) {
        let (Some(b), Some(id)) = (self.paint.brush, self.active()) else { return };
        let (Some(d), Some(mesh)) = (self.disp(id), self.scene.mesh().cloned()) else { return };
        let b = match (shift, b) {
            (true, b) if b.on_hair() => Brush::SmoothGuides,
            (true, b) if b != Brush::GrainPaint => Brush::GrainSmooth,
            _ => b,
        };
        let p = &self.paint;
        let t = Touch { s, space: self.scene.world(id), at, went, size: p.size, hard: p.hard, power: if ctrl { -p.strength } else { p.strength } };
        let mut m = (*mesh).clone();
        let any = if b == Brush::GrainPaint {
            self.sow(s, at, &mut m, &d, id);
            true
        } else if b.on_grains() {
            grains(&mut m, b, &t)
        } else {
            guides(&mut m, &d, b, &t, &self.comb)
        };
        if any {
            self.scene.set_mesh(id, m);
        }
    }
    /// Scatters new points within the circle, on the surface where there is one.
    fn sow(&mut self, s: &Snap, at: Vec2, m: &mut Mesh, d: &Disp, id: u32) {
        let space = self.scene.world(id);
        let Some(k) = &mut self.comb.stroke else { return };
        let many = (self.paint.strength * 8.0).ceil().max(1.0) as u32;
        let first = k.step;
        k.step += many;
        let l = Looker::new(&k.base, d, s, space, false);
        for i in first..first + many {
            let (a, r) = (hair::chance(i, 3, m.pos.len() as u32) * std::f32::consts::TAU, hair::chance(i, 4, m.pos.len() as u32).sqrt());
            let q = at + Vec2::from_angle(a) * r * self.paint.size;
            let p = match l.surface(q) {
                Some((_, p, _)) => Some(p),
                None if d.tris.is_empty() => on_plane(s.ray(q, glam::Mat4::IDENTITY), Vec3::ZERO, Vec3::AXES[crate::viewport::work_axis(s)]).map(|p| space.inverse().transform_point3(p)),
                _ => None,
            };
            if let Some(p) = p.filter(|p| p.is_finite()) {
                m.add_vert(p);
            }
        }
    }
    pub fn comb_move(&mut self, s: &Snap, at: Vec2, ctrl: bool, shift: bool) {
        let (Some(b), Some(id)) = (self.paint.brush, self.active()) else { return };
        let Some(k) = &mut self.comb.stroke else { return };
        let from = std::mem::replace(&mut k.at, at);
        if b == Brush::SketchGuides {
            if k.line.last().is_none_or(|l| l.distance(at) > 4.0) {
                k.line.push(at);
            }
            return;
        }
        if matches!(b, Brush::MoveGuides | Brush::Move2) {
            let (base, held, start) = (k.base.clone(), k.held.clone(), k.from);
            let space = self.scene.world(id);
            let t = Touch { s, space, at, went: at - start, size: 1.0, hard: 0.0, power: 1.0 };
            let mut m = (*base).clone();
            held.iter().for_each(|(v, w)| m.pos[*v as usize] += t.way(base.pos[*v as usize], t.went) * *w);
            if b.on_hair() {
                let d = self.comb.collide.then(|| self.disp(id)).flatten();
                for c in base.curves.iter().filter(|c| hair::is_guide(c)) {
                    let old: Vec<Vec3> = c.v.iter().map(|v| base.pos[*v as usize]).collect();
                    let mut new: Vec<Vec3> = c.v.iter().map(|v| m.pos[*v as usize]).collect();
                    if old != new {
                        hair::keep_steps(&old, &mut new);
                        if let Some(d) = &d {
                            settle(d, &old, &mut new, self.comb.offset, true);
                        }
                        c.v.iter().zip(new).for_each(|(v, q)| m.pos[*v as usize] = q);
                    }
                }
            }
            return self.scene.set_mesh(id, m);
        }
        let gap = (self.paint.size * 0.22).max(1.5);
        // Nothing is lost when the pointer jumps.
        let n = ((at.distance(from) / gap).ceil() as usize).clamp(1, 12);
        for i in 1..=n {
            self.comb_touch(s, from.lerp(at, i as f32 / n as f32), (at - from) / n as f32, ctrl, shift);
        }
    }
    pub fn comb_up(&mut self, s: &Snap) {
        let Some(k) = self.comb.stroke.take() else { return };
        let Some(id) = self.active() else { return };
        if self.paint.brush != Some(Brush::SketchGuides) {
            return;
        }
        // The line stands in the plane of the screen that goes through its root.
        let space = self.scene.world(id);
        let n = (Mat3::from_mat4(space).inverse() * s.dir).normalize_or_zero();
        let mut pts: Vec<Vec3> = k.line.iter().filter_map(|p| on_plane(s.ray(*p, space), k.root, n)).collect();
        if let Some(p) = pts.first_mut() {
            *p = k.root;
        }
        let long: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
        if pts.len() < 2 || long <= 1e-6 {
            return self.say("Draw a line away from the surface");
        }
        let mut pts = crate::curve::even(&pts, 9);
        if self.comb.collide
            && let Some(d) = self.disp(id)
        {
            hair::lift_out(&d, &mut pts, self.comb.offset);
        }
        let mut m = (*k.base).clone();
        crate::curve::add(&mut m, &pts, Line::Curve, false);
        self.scene.set_mesh(id, m);
    }
    /// The line being drawn, for the view.
    pub fn comb_line(&self) -> &[Vec2] {
        self.comb.stroke.as_ref().filter(|_| self.paint.brush == Some(Brush::SketchGuides)).map_or(&[], |k| &k.line)
    }
    pub fn combing(&self) -> bool {
        self.comb.stroke.is_some()
    }
}
