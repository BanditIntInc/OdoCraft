//! Brushes: shaping the mesh, painting textures, painting weights.
use crate::app::*;
use crate::disp::Disp;
use crate::mesh::*;
use crate::tools::Unit;
use crate::ui::*;
use crate::view::*;
use eframe::egui::{self, Color32, Ui, vec2};
use glam::{Mat3, Vec2, Vec3};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Brush {
    Push,
    Carve,
    Inflate,
    Clay,
    Smooth,
    Flatten,
    Pinch,
    Smudge,
    Move,
    Spin,
    Scar,
    Fold,
    Emboss,
    Attenuate,
    Mask,
    SmoothMask,
    ScaleMask,
    Weight,
    SmoothWeight,
    ScaleWeight,
    Paint,
    Airbrush,
    Eraser,
    Clone,
    Smear,
    Blur,
    Sharpen,
    Fill,
    Line,
    Lasso,
    Radial,
    Gradient,
    // ---- guides of hair, then loose points
    Blow,
    Comb,
    Curl,
    Separate,
    Stretch,
    RootPuff,
    SmoothGuides,
    MoveGuides,
    SketchGuides,
    GrainSmooth,
    Smudge2,
    Move2,
    Gather,
    GatherLine,
    Whirl,
    Level,
    Size,
    Dissolve,
    GrainPaint,
}
impl Brush {
    pub const ALL: [Brush; 51] = {
        use Brush::*;
        [Push, Carve, Inflate, Clay, Smooth, Flatten, Pinch, Smudge, Move, Spin, Scar, Fold, Emboss, Attenuate, Mask, SmoothMask, ScaleMask, Weight, SmoothWeight, ScaleWeight, Paint, Airbrush, Eraser, Clone, Smear, Blur, Sharpen, Fill, Line, Lasso, Radial, Gradient, Blow, Comb, Curl, Separate, Stretch, RootPuff, SmoothGuides, MoveGuides, SketchGuides, GrainSmooth, Smudge2, Move2, Gather, GatherLine, Whirl, Level, Size, Dissolve, GrainPaint]
    };
    pub fn label(self) -> &'static str {
        match self {
            Brush::Paint => "Paintbrush",
            Brush::Smear => "Smudge Paint",
            Brush::Weight => "Weight",
            Brush::Mask => "Mask",
            Brush::Push => "Push",
            Brush::Carve => "Carve",
            Brush::Inflate => "Inflate",
            Brush::Clay => "Clay",
            Brush::Smooth => "Smooth",
            Brush::Flatten => "Flatten",
            Brush::Pinch => "Pinch",
            Brush::Smudge => "Smudge",
            Brush::Move => "Move",
            Brush::Spin => "Spin",
            Brush::Scar => "Scar",
            Brush::Airbrush => "Airbrush",
            Brush::Eraser => "Eraser",
            Brush::Blur => "Blur",
            Brush::Sharpen => "Sharpen",
            Brush::Fill => "Fill",
            Brush::Gradient => "Gradient",
            Brush::Fold => "Fold",
            Brush::Emboss => "Emboss",
            Brush::Attenuate => "Attenuate",
            Brush::SmoothMask => "Smooth Mask",
            Brush::ScaleMask => "Scale Mask",
            Brush::SmoothWeight => "Smooth Weight",
            Brush::ScaleWeight => "Scale Weight",
            Brush::Clone => "Clone",
            Brush::Line => "Paint Line",
            Brush::Lasso => "Paint Lasso",
            Brush::Radial => "Radial Gradient",
            Brush::Blow => "Blow",
            Brush::Comb => "Comb",
            Brush::Curl => "Curl",
            Brush::Separate => "Separate",
            Brush::Stretch => "Stretch",
            Brush::RootPuff => "Root Puff",
            Brush::SmoothGuides => "Smooth Guides",
            Brush::MoveGuides => "Move Guides",
            Brush::SketchGuides => "Sketch Guides",
            Brush::GrainSmooth => "Smooth Particles",
            Brush::Smudge2 => "Smudge Particles",
            Brush::Move2 => "Move Particles",
            Brush::Gather => "Pinch Particles",
            Brush::GatherLine => "Tangent Pinch",
            Brush::Whirl => "Spin Particles",
            Brush::Level => "Flatten Particles",
            Brush::Size => "Size",
            Brush::Dissolve => "Dissolve",
            Brush::GrainPaint => "Particle Paint",
        }
    }
    pub fn on_picture(self) -> bool {
        (Brush::Paint as usize..=Brush::Gradient as usize).contains(&(self as usize))
    }
    pub fn on_weights(self) -> bool {
        (Brush::Mask as usize..=Brush::ScaleWeight as usize).contains(&(self as usize))
    }
    /// Works on the mask and not on the chosen weight map.
    pub fn on_mask(self) -> bool {
        matches!(self, Brush::Mask | Brush::SmoothMask | Brush::ScaleMask)
    }
    /// Draws a line on the screen first and paints when the button is let go.
    pub fn waits(self) -> bool {
        matches!(self, Brush::Line | Brush::Lasso | Brush::Radial | Brush::Gradient)
    }
}
pub const MASK: &str = "Mask";

pub struct Paint {
    pub brush: Option<Brush>,
    /// Radius on screen in pixels.
    pub size: f32,
    pub strength: f32,
    pub hard: f32,
    pub color: [f32; 3],
    pub second: [f32; 3],
    pub map: String,
    pub value: f32,
    pub tex_size: u32,
    /// Where the Clone brush copies from: picture and dot.
    from: Option<(usize, [i32; 2])>,
    stroke: Option<Stroke>,
}
impl Default for Paint {
    fn default() -> Self {
        Paint { brush: None, size: 40.0, strength: 0.5, hard: 0.3, color: [0.85, 0.2, 0.12], second: [1.0; 3], map: "Weight".into(), value: 1.0, tex_size: 1024, from: None, stroke: None }
    }
}
/// What has to be remembered from pressing the button until letting go.
struct Stroke {
    at: Vec2,
    /// Last place on the surface.
    last: Vec3,
    start: Vec3,
    topo: Option<Arc<Topo>>,
    /// Points held by the Move brush: index, place at the beginning, share.
    held: Vec<(u32, Vec3, f32)>,
    /// Dots touched so far: their first colour and the strongest cover.
    dots: Map<u32, ([u8; 4], f32)>,
    smear: Option<Vec3>,
    image: usize,
    /// The way the button went, on the screen.
    path: Vec<Vec2>,
    /// Mesh points before the stroke.
    first: Vec<Vec3>,
    /// For Clone: the picture before the stroke and the way to what is copied.
    copy: Option<(Arc<Vec<u8>>, [i32; 2])>,
}

pub fn fall(t: f32, hard: f32) -> f32 {
    let t = ((1.0 - t) / (1.0 - hard).max(1e-3)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One touch of a shaping brush. `n` is the direction of the surface, `d` the way the brush moved.
#[allow(clippy::too_many_arguments)]
pub fn dab(m: &mut Mesh, t: &Topo, b: Brush, c: Vec3, n: Vec3, r: f32, d: Vec3, k: f32, hard: f32) {
    let mask = m.maps.iter().find(|x| x.name == MASK).map(|x| x.val.clone());
    let near: Vec<(u32, f32)> = (0..m.pos.len() as u32)
        .filter_map(|v| {
            let w = fall(m.pos[v as usize].distance(c) / r, hard);
            let w = w * mask.as_ref().map_or(1.0, |m| 1.0 - m[v as usize].clamp(0.0, 1.0));
            (w > 0.0).then_some((v, w))
        })
        .collect();
    if near.is_empty() {
        return;
    }
    let normal = |m: &Mesh, v: u32| t.vpolys[v as usize].iter().map(|p| m.normal(*p as usize)).sum::<Vec3>().normalize_or(n);
    let step = r * 0.08 * k;
    let old = m.pos.clone();
    let total: f32 = near.iter().map(|x| x.1).sum();
    let mid: Vec3 = near.iter().map(|(v, w)| old[*v as usize] * *w).sum::<Vec3>() / total;
    for &(v, w) in &near {
        let i = v as usize;
        let q = old[i];
        m.pos[i] = match b {
            Brush::Push => q + n * step * w,
            Brush::Carve => q - n * step * w,
            Brush::Inflate => q + normal(m, v) * step * w,
            Brush::Clay => {
                // Fills up to a plane a little above the surface and leaves higher parts alone.
                let h = (mid + n * r * 0.12 * k.signum() - q).dot(n);
                if h * k > 0.0 { q + n * h * w * k.abs() * 0.5 } else { q }
            }
            Brush::Smooth => {
                let l = &t.vverts[i];
                if l.is_empty() { q } else { q.lerp(l.iter().map(|x| old[*x as usize]).sum::<Vec3>() / l.len() as f32, (w * k.abs()).min(1.0)) }
            }
            Brush::Flatten => q - n * (q - mid).dot(n) * (w * k.abs()).min(1.0) * k.signum(),
            Brush::Pinch => {
                let s = (c - q).reject_from_normalized(n);
                q + s * w * k * 0.25
            }
            Brush::Smudge => q + d * w * k.abs().min(1.0),
            Brush::Spin => c + glam::Quat::from_axis_angle(n, w * k * 0.15) * (q - c),
            // Draws the surface together into a crease along the stroke.
            Brush::Fold => {
                let s = (c - q).reject_from_normalized(n);
                q + s * w * k.abs() * 0.3 - n * step * w * w * 1.4
            }
            // Bumps and dents fade where they are; points do not slide sideways. The other way round they grow.
            Brush::Attenuate => {
                let l = &t.vverts[i];
                if l.is_empty() {
                    q
                } else {
                    let n = normal(m, v);
                    let h = (l.iter().map(|x| old[*x as usize]).sum::<Vec3>() / l.len() as f32 - q).dot(n);
                    q + n * (h * (w * k).clamp(-0.5, 1.0))
                }
            }
            // A sharp furrow along the stroke with raised rims.
            Brush::Scar => {
                let t = q.distance(c) / r;
                let cut = if t < 0.35 { -(1.0 - t / 0.35) } else { 0.35 * ((t - 0.35) / 0.65 * std::f32::consts::PI).sin() };
                q + n * cut * step * 1.6 * if mask.is_some() { w.min(1.0) } else { 1.0 }
            }
            _ => q,
        };
    }
}

/// Visits every dot of a picture that a triangle covers, and the ones just beside it.
fn dots(uv: [Vec2; 3], p: [Vec3; 3], w: i32, h: i32, mut f: impl FnMut(u32, Vec3)) {
    let q = uv.map(|u| Vec2::new(u.x * w as f32, (1.0 - u.y) * h as f32));
    let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
    if !area.is_finite() || area.abs() < 1e-9 {
        return;
    }
    let (lo, hi) = (q[0].min(q[1]).min(q[2]) - 1.5, q[0].max(q[1]).max(q[2]) + 1.5);
    if (hi - lo).max_element() > 40000.0 {
        return;
    }
    // One dot beyond the rim avoids light seams.
    let len = |a: usize, b: usize| (q[a] - q[b]).length();
    let slack = [len(1, 2), len(2, 0), len(0, 1)].map(|l| -1.4 * l / area.abs());
    for y in lo.y.floor() as i32..=hi.y.ceil() as i32 {
        for x in lo.x.floor() as i32..=hi.x.ceil() as i32 {
            let c = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let a = (q[1] - c).perp_dot(q[2] - c) / area;
            let b = (q[2] - c).perp_dot(q[0] - c) / area;
            let g = 1.0 - a - b;
            if a < slack[0] || b < slack[1] || g < slack[2] {
                continue;
            }
            f((y.rem_euclid(h) * w + x.rem_euclid(w)) as u32, p[0] * a + p[1] * b + p[2] * g);
        }
    }
}

fn rgb(p: &[u8], i: u32) -> Vec3 {
    let i = i as usize * 4;
    Vec3::new(p[i] as f32, p[i + 1] as f32, p[i + 2] as f32) / 255.0
}
fn put(p: &mut [u8], i: u32, c: Vec3) {
    let i = i as usize * 4;
    let c = c.clamp(Vec3::ZERO, Vec3::ONE) * 255.0 + 0.5;
    (p[i], p[i + 1], p[i + 2], p[i + 3]) = (c.x as u8, c.y as u8, c.z as u8, 255);
}

impl App {
    pub fn painting(&self) -> bool {
        self.paint.brush.is_some() && self.sess.is_none()
    }
    /// The picture that paint on a material goes to: the one chosen in the shader tree, or the one that colours it.
    pub fn ink_of(&self, k: usize) -> Option<usize> {
        let chosen = self.picked.last().filter(|_| self.focus == Focus::Layer).and_then(|l| self.scene.layer(*l)).and_then(|l| match l.kind {
            crate::shade::Kind::Image { pic, .. } if self.scene.layer_mat(l.id) == Some(k) => pic,
            _ => None,
        });
        chosen.or_else(|| self.scene.tex_of(k))
    }
    /// Colour of the material below the paint, as the picture stores it.
    fn ground(&self, image: usize) -> Vec3 {
        let Some(k) = (0..self.scene.materials.len()).find(|k| self.scene.tex_of(*k) == Some(image)) else {
            // A picture that leads hair: nothing painted means straight up.
            return if self.scene.layers.iter().any(|l| l.effect == "furLength" && matches!(l.kind, crate::shade::Kind::Image { pic, .. } if pic == Some(image))) { Vec3::ONE } else { Vec3::new(0.5, 0.5, 1.0) };
        };
        let m = &self.scene.materials[k];
        Vec3::from_array(m.diff_col.map(|c| crate::render::encode(c) as f32 / 255.0))
    }

    /// The button went down over the surface. False when it missed.
    pub fn brush_down(&mut self, s: &Snap, at: Vec2, ctrl: bool, shift: bool) -> bool {
        let (Some(b), Some(id)) = (self.paint.brush, self.active()) else { return false };
        if b.on_hair() || b.on_grains() {
            return self.comb_down(s, at, ctrl, shift);
        }
        let space = self.scene.world(id);
        let (Some(d), Some(m)) = (self.disp(id), self.scene.mesh().cloned()) else { return false };
        let Some((poly, hit, _)) = Looker::new(&m, &d, s, space, false).surface(at) else { return false };
        if b == Brush::Clone {
            let i = self.ink_of(m.polys[poly as usize].mat as usize);
            let dot = i.and_then(|i| self.dot_at(&d, &m, hit, i));
            let (Some(i), Some(dot)) = (i, dot) else {
                self.warn("There is no painted picture here to copy from");
                return true;
            };
            if ctrl {
                self.paint.from = Some((i, dot));
                self.say("The Clone brush copies from here now");
                return true;
            }
            if self.paint.from.is_none_or(|f| f.0 != i) {
                self.warn(crate::ui::key_names("Hold Ctrl and click the place to copy from first"));
                return true;
            }
        }
        self.remember(b.label());
        let mut image = 0;
        if b.on_picture() {
            let k = m.polys[poly as usize].mat as usize;
            if self.mat_now() != Some(k) && self.ink_of(k) == self.scene.tex_of(k) {
                self.focus_mat(k);
            }
            if self.ink_of(k).is_none() || !m.polys.iter().any(|p| p.uvs().is_some()) {
                // The first stroke brings its own picture and texture map along.
                let steps = self.hist.undo.len();
                if self.ink_of(k).is_none() {
                    self.new_texture(self.paint.tex_size);
                }
                self.need_uv();
                self.hist.undo.truncate(steps);
            }
            let Some(i) = self.ink_of(k) else { return false };
            image = i;
        } else if b.on_weights() {
            let n = self.map_name(b);
            let mut m = (*m).clone();
            m.map_mut(&n);
            self.scene.set_mesh(id, m);
        }
        let m = self.scene.mesh().unwrap().clone();
        let mut held = vec![];
        if b == Brush::Move {
            let r = self.brush_size(s, hit);
            let mask = m.maps.iter().find(|x| x.name == MASK);
            held = (0..m.pos.len() as u32)
                .map(|v| (v, m.pos[v as usize], fall(m.pos[v as usize].distance(hit) / r, self.paint.hard) * mask.map_or(1.0, |k| 1.0 - k.val[v as usize])))
                .filter(|x| x.2 > 0.0)
                .collect();
        }
        let copy = self.paint.from.filter(|f| b == Brush::Clone && f.0 == image).and_then(|f| {
            let to = self.dot_at(&d, &m, hit, image)?;
            Some((self.scene.images[image].px.clone(), [f.1[0] - to[0], f.1[1] - to[1]]))
        });
        let topo = (!b.on_picture()).then(|| Arc::new(m.topo()));
        self.paint.stroke = Some(Stroke { at, last: hit, start: hit, topo, held, dots: Map::default(), smear: None, image, path: vec![at], first: if b == Brush::Emboss { m.pos.clone() } else { vec![] }, copy });
        match b {
            Brush::Fill => self.flood(None),
            Brush::Move => {}
            b if b.waits() => {}
            _ => self.touch(s, at, ctrl, shift),
        }
        true
    }
    fn map_name(&self, b: Brush) -> String {
        if b.on_mask() { MASK.into() } else { self.paint.map.clone() }
    }
    fn brush_size(&self, s: &Snap, p: Vec3) -> f32 {
        let w = self.model();
        s.pixel(w.transform_point3(p)) * self.paint.size / Mat3::from_mat4(w).determinant().abs().cbrt().max(1e-9)
    }
    pub fn brush_move(&mut self, s: &Snap, at: Vec2, ctrl: bool, shift: bool) {
        let Some(b) = self.paint.brush else { return };
        if self.combing() {
            return self.comb_move(s, at, ctrl, shift);
        }
        let Some(k) = &self.paint.stroke else { return };
        let from = k.at;
        if b == Brush::Move {
            let (start, held) = (k.start, k.held.clone());
            let space = self.model();
            let n = (Mat3::from_mat4(space).inverse() * s.dir).normalize_or_zero();
            let (Some(p), Some(id)) = (on_plane(s.ray(at, space), start, n), self.active()) else { return };
            let mut m = (**self.scene.mesh().unwrap()).clone();
            let sym = self.sym;
            for (v, q, w) in held {
                let mut d = (p - start) * w;
                if let Some(a) = sym
                    && q[a] * start[a] < 0.0
                {
                    d[a] = -d[a];
                }
                m.pos[v as usize] = q + d;
            }
            return self.scene.set_mesh(id, m);
        }
        if b == Brush::Fill || b.waits() {
            if let Some(k) = &mut self.paint.stroke {
                if b != Brush::Lasso {
                    k.path.truncate(1);
                }
                if k.path.last().is_some_and(|p| p.distance(at) > 1.0) {
                    k.path.push(at);
                }
            }
            return;
        }
        // Fast strokes are filled up with touches in between.
        let gap = (self.paint.size * 0.22).max(1.5);
        let n = ((at.distance(from) / gap) as usize).min(24);
        for i in 1..=n {
            self.touch(s, from.lerp(at, i as f32 / n as f32), ctrl, shift);
        }
        if n > 0
            && let Some(k) = &mut self.paint.stroke
        {
            k.at = at;
        }
    }
    pub fn brush_up(&mut self, s: &Snap, at: Vec2) {
        if self.combing() {
            return self.comb_up(s);
        }
        match self.paint.brush {
            Some(Brush::Line) => {
                let Some(from) = self.paint.stroke.as_ref().map(|k| k.at) else { return };
                let n = ((at.distance(from) / (self.paint.size * 0.22).max(1.5)) as usize).clamp(1, 400);
                (0..=n).for_each(|i| self.touch(s, from.lerp(at, i as f32 / n as f32), false, false));
            }
            Some(Brush::Lasso) => self.lasso(s),
            _ => {}
        }
        if matches!(self.paint.brush, Some(Brush::Gradient | Brush::Radial))
            && let Some(start) = self.paint.stroke.as_ref().map(|k| k.start)
        {
            let space = self.model();
            let n = (Mat3::from_mat4(space).inverse() * s.dir).normalize_or_zero();
            if let Some(p) = on_plane(s.ray(at, space), start, n).filter(|p| p.distance(start) > 1e-6) {
                self.flood(Some((start, p)));
            }
        }
        self.paint.stroke = None;
    }

    /// Colours whole polygons: one colour, or fading from place to place.
    fn flood(&mut self, fade: Option<(Vec3, Vec3)>) {
        let Some(id) = self.active() else { return };
        let (Some(d), Some(m), Some(k)) = (self.disp(id), self.scene.mesh().cloned(), &self.paint.stroke) else { return };
        let (image, round) = (k.image, self.paint.brush == Some(Brush::Radial));
        let on = m.poly_flags(&m.work_polys());
        let (a, b) = (Vec3::from(self.paint.color), Vec3::from(self.paint.second));
        let mats: Vec<bool> = (0..self.scene.materials.len()).map(|k| self.ink_of(k) == Some(image)).collect();
        let i = &mut self.scene.images[image];
        let (w, h) = (i.w as i32, i.h as i32);
        let px = Arc::make_mut(&mut i.px);
        for (t, uv) in d.uv.iter().enumerate() {
            let p = d.poly[t] as usize;
            if on[p] && mats[m.polys[p].mat as usize] {
                dots(*uv, d.tris[t].map(|v| d.pos[v as usize]), w, h, |i, q| {
                    let c = match fade {
                        None => a,
                        Some((s, e)) if round => a.lerp(b, (q.distance(s) / e.distance(s)).min(1.0)),
                        Some((s, e)) => a.lerp(b, ((q - s).dot(e - s) / (e - s).length_squared()).clamp(0.0, 1.0)),
                    };
                    put(px, i, c);
                });
            }
        }
    }

    /// The dot of a picture that belongs to a place on the surface.
    fn dot_at(&self, d: &Disp, m: &Mesh, c: Vec3, image: usize) -> Option<[i32; 2]> {
        let i = self.scene.images.get(image)?;
        let (_, t, q) = d.bvh().closest(c, f32::INFINITY)?;
        let t = t as usize;
        if self.ink_of(m.polys[d.poly[t] as usize].mat as usize) != Some(image) {
            return None;
        }
        let uv = d.uv.get(t)?;
        let p = d.tris[t].map(|v| d.pos[v as usize]);
        let n = (p[1] - p[0]).cross(p[2] - p[0]);
        let part = |a: Vec3, b: Vec3| (a - q).cross(b - q).dot(n) / n.length_squared();
        let u = uv[0] * part(p[1], p[2]) + uv[1] * part(p[2], p[0]) + uv[2] * part(p[0], p[1]);
        u.is_finite().then(|| [(u.x * i.w as f32).floor() as i32, ((1.0 - u.y) * i.h as f32).floor() as i32])
    }
    /// Colours what lies inside the line drawn on the screen and can be seen.
    fn lasso(&mut self, s: &Snap) {
        let Some(id) = self.active() else { return };
        let (Some(d), Some(m), Some(k)) = (self.disp(id), self.scene.mesh().cloned(), &self.paint.stroke) else { return };
        let (image, line) = (k.image, k.path.clone());
        if line.len() < 3 {
            return;
        }
        let space = self.scene.world(id);
        let info = s.info(space);
        let eye = Looker::new(&m, &d, s, space, false);
        let (lo, hi) = line.iter().fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p)));
        let inside = |p: Vec2| {
            p.cmpge(lo).all()
                && p.cmple(hi).all()
                && (0..line.len())
                    .filter(|i| {
                        let (a, b) = (line[*i], line[(i + 1) % line.len()]);
                        (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x
                    })
                    .count()
                    % 2
                    == 1
        };
        let mats: Vec<bool> = (0..self.scene.materials.len()).map(|k| self.ink_of(k) == Some(image)).collect();
        let (color, power) = (Vec3::from(self.paint.color), self.paint.strength);
        let i = &mut self.scene.images[image];
        let (w, h) = (i.w as i32, i.h as i32);
        let mut hit: Map<u32, ()> = Map::default();
        for (t, uv) in d.uv.iter().enumerate() {
            let p = d.tris[t].map(|v| d.pos[v as usize]);
            if !mats[m.polys[d.poly[t] as usize].mat as usize] {
                continue;
            }
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            dots(*uv, p, w, h, |i, q| {
                let (at, deep) = info.project(q);
                if deep > 0.0 && inside(at) && s.ray(at, space).1.dot(n) < 0.0 && eye.visible(q) {
                    hit.insert(i, ());
                }
            });
        }
        let px = Arc::make_mut(&mut i.px);
        hit.keys().for_each(|i| {
            let c = rgb(px, *i).lerp(color, power);
            put(px, *i, c);
        });
    }
    /// The line that a brush which waits has drawn so far.
    pub fn paint_line(&self) -> Vec<Vec2> {
        let Some(k) = self.paint.stroke.as_ref().filter(|_| self.paint.brush.is_some_and(|b| b.waits())) else { return vec![] };
        let mut l = k.path.clone();
        if self.paint.brush == Some(Brush::Lasso) && l.len() > 2 {
            l.push(l[0]);
        }
        l
    }

    /// One touch of the brush below a point of the screen.
    fn touch(&mut self, s: &Snap, at: Vec2, ctrl: bool, shift: bool) {
        let (Some(b), Some(id)) = (self.paint.brush, self.active()) else { return };
        let space = self.scene.world(id);
        let (Some(d), Some(m)) = (self.disp(id), self.scene.mesh().cloned()) else { return };
        let Some((poly, hit, _)) = Looker::new(&m, &d, s, space, false).surface(at) else { return };
        let r = self.brush_size(s, hit);
        let look = (Mat3::from_mat4(space).inverse() * s.dir).normalize_or_zero();
        let Some(k) = &mut self.paint.stroke else { return };
        let went = hit - std::mem::replace(&mut k.last, hit);
        let sides: Vec<Option<usize>> = if self.sym.is_some() && b != Brush::Clone { vec![None, self.sym] } else { vec![None] };
        let flip = |mut v: Vec3, a: Option<usize>| {
            if let Some(a) = a {
                v[a] = -v[a];
            }
            v
        };
        let (power, hard) = (self.paint.strength, self.paint.hard);
        if b.on_picture() {
            for a in sides {
                self.color_dab(&d, &m, b, flip(hit, a), r, flip(look, a));
            }
            return;
        }
        let topo = k.topo.clone().unwrap();
        let first = k.first.clone();
        let mut n = (*m).clone();
        for a in sides {
            let c = flip(hit, a);
            if b.on_weights() {
                let to = if ctrl { 0.0 } else { self.paint.value };
                let name = self.map_name(b);
                let old = n.map(&name).map(|k| k.val.clone()).unwrap_or_default();
                let pos = n.pos.clone();
                let map = n.map_mut(&name);
                for (v, p) in pos.iter().enumerate() {
                    let w = fall(p.distance(c) / r, hard) * power;
                    if w > 0.0 {
                        let near = &topo.vverts[v];
                        let to = if b == Brush::ScaleMask || b == Brush::ScaleWeight { map.val[v] * if ctrl { 1.3 } else { 0.7 } } else { to };
                        let even = shift || matches!(b, Brush::SmoothMask | Brush::SmoothWeight);
                        let to = if even && !near.is_empty() { near.iter().map(|x| old[*x as usize]).sum::<f32>() / near.len() as f32 } else { to };
                        map.val[v] += (to - map.val[v]) * w.min(1.0);
                    }
                }
                continue;
            }
            // Averaged over the brush, so that single polygons do not steer it.
            let near: Vec3 = (0..m.polys.len()).filter(|p| m.poly_center(*p).distance(c) < r).map(|p| m.normal(p) * m.area(p)).sum();
            let up = near.normalize_or(flip(m.normal(poly as usize), a));
            let sign = if ctrl { -1.0 } else { 1.0 };
            if b == Brush::Emboss && !shift && first.len() == n.pos.len() {
                // Every place rises by the same height at most, however often the stroke passes.
                let mask = n.map(MASK).map(|k| k.val.clone());
                let high = r * 0.3 * power;
                for (v, q) in first.iter().enumerate() {
                    let w = fall(q.distance(c) / r, hard.max(0.5)) * mask.as_ref().map_or(1.0, |k| 1.0 - k[v].clamp(0.0, 1.0));
                    let was = (n.pos[v] - *q).dot(up) * sign;
                    if w > 0.0 && w * high > was {
                        n.pos[v] += up * (w * high - was) * sign;
                    }
                }
                continue;
            }
            dab(&mut n, &topo, if shift { Brush::Smooth } else { b }, c, up, r, flip(went, a), power * sign, hard);
        }
        if n.pos.iter().all(|p| p.is_finite()) {
            self.scene.set_mesh(id, n);
        }
    }

    fn color_dab(&mut self, d: &Disp, m: &Mesh, b: Brush, c: Vec3, r: f32, look: Vec3) {
        let image = self.paint.stroke.as_ref().unwrap().image;
        let ground = self.ground(image);
        let mats: Vec<bool> = (0..self.scene.materials.len()).map(|k| self.ink_of(k) == Some(image)).collect();
        let Some(pic) = self.scene.images.get_mut(image) else { return };
        let (w, h) = (pic.w as i32, pic.h as i32);
        let mut near = vec![];
        d.bvh().touching(c - r, c + r, &mut near);
        let mut cover: Map<u32, f32> = Map::default();
        for t in near {
            let t = t as usize;
            let p = d.tris[t].map(|v| d.pos[v as usize]);
            // Paint only lands on the side that faces the hand.
            if !mats[m.polys[d.poly[t] as usize].mat as usize] || d.uv.is_empty() || (p[1] - p[0]).cross(p[2] - p[0]).dot(look) > 0.0 {
                continue;
            }
            dots(d.uv[t], p, w, h, |i, q| {
                let k = fall(q.distance(c) / r, self.paint.hard);
                if k > 0.0 {
                    let e = cover.entry(i).or_default();
                    *e = e.max(k);
                }
            });
        }
        if cover.is_empty() {
            return;
        }
        let k = self.paint.stroke.as_mut().unwrap();
        let power = self.paint.strength;
        let color = if b == Brush::Eraser { ground } else { Vec3::from(self.paint.color) };
        let old = pic.px.clone();
        let px = Arc::make_mut(&mut pic.px);
        let around = |i: u32| {
            let (x, y) = (i as i32 % w, i as i32 / w);
            let mut s = Vec3::ZERO;
            for (a, b) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (0, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                s += rgb(&old, ((y + b).rem_euclid(h) * w + (x + a).rem_euclid(w)) as u32);
            }
            s / 9.0
        };
        let sum: f32 = cover.values().sum();
        let mean = cover.iter().map(|(i, w)| rgb(&old, *i) * *w).sum::<Vec3>() / sum;
        let drag = k.smear.unwrap_or(mean);
        for (i, f) in &cover {
            let c = rgb(&old, *i);
            let new = match b {
                Brush::Airbrush => c.lerp(color, f * power * 0.25),
                Brush::Smear => c.lerp(drag, f * power),
                Brush::Blur => c.lerp(around(*i), (f * power * 1.5).min(1.0)),
                Brush::Clone => {
                    let Some((from, by)) = &k.copy else { break };
                    let (x, y) = (*i as i32 % w + by[0], *i as i32 / w + by[1]);
                    let e = k.dots.entry(*i).or_insert(([0; 4], 0.0));
                    e.1 = e.1.max(f * power * 2.0).min(1.0);
                    rgb(from, *i).lerp(rgb(from, (y.rem_euclid(h) * w + x.rem_euclid(w)) as u32), e.1)
                }
                Brush::Sharpen => c + (c - around(*i)) * f * power,
                _ => {
                    // Going over the same spot twice in one stroke does not make it darker.
                    let j = *i as usize * 4;
                    let e = k.dots.entry(*i).or_insert(([old[j], old[j + 1], old[j + 2], old[j + 3]], 0.0));
                    e.1 = e.1.max(f * power * 2.0).min(1.0);
                    (Vec3::new(e.0[0] as f32, e.0[1] as f32, e.0[2] as f32) / 255.0).lerp(color, e.1)
                }
            };
            put(px, *i, new);
        }
        k.smear = Some(drag.lerp(mean, 0.3));
    }

    pub fn brush_panel(&mut self, ui: &mut Ui) {
        use crate::shelf::LeftTab;
        let list: Vec<Brush> = Brush::ALL
            .into_iter()
            .filter(|b| match self.left {
                LeftTab::Paint => b.on_picture(),
                LeftTab::Weights => b.on_weights(),
                LeftTab::Hair => b.on_hair(),
                LeftTab::Particle => b.on_grains(),
                _ => !b.on_picture() && !b.on_weights() && !b.on_hair() && !b.on_grains(),
            })
            .collect();
        let title = match self.left {
            LeftTab::Paint => "Paint Tools",
            LeftTab::Weights => "Weight Tools",
            LeftTab::Hair => "Hair Brushes",
            LeftTab::Particle => "Particle Brushes",
            _ => "Sculpt Brushes",
        };
        if section(ui, title) {
            ui.spacing_mut().item_spacing.y = 4.0;
            let (look, h) = if self.names { (Look3::Both, 26.0) } else { (Look3::Picture, 34.0) };
            let mut rest = &list[..];
            for k in if self.names { vec![2; list.len().div_ceil(2)] } else { rows(list.len()) } {
                let (now, later) = rest.split_at(k.min(rest.len()));
                rest = later;
                let l: Vec<(String, bool)> = now.iter().map(|b| (format!("~{}", b.label()), self.paint.brush == Some(*b))).collect();
                for (r, b) in joined(ui, &l, look, h).into_iter().zip(now) {
                    if r.on_hover_text(b.label()).clicked() {
                        self.drop_tool();
                        self.paint.brush = if self.paint.brush == Some(*b) { None } else { Some(*b) };
                    }
                }
            }
        }
        heading(ui, "Brush");
        let p = &mut self.paint;
        num_row(ui, "Radius (pixels)", &mut p.size, Unit::Num, 1.0, 1000.0);
        num_row(ui, "Strength", &mut p.strength, Unit::Pct, 0.0, 1.0);
        num_row(ui, "Hardness", &mut p.hard, Unit::Pct, 0.0, 0.98);
        match self.left {
            LeftTab::Paint => {
                color_row(ui, "Color", &mut p.color);
                color_row(ui, "Second Color", &mut p.second);
                row(ui, "New Texture Size", |ui, w| {
                    egui::ComboBox::from_id_salt("texsize").width(w).selected_text(p.tex_size.to_string()).show_ui(ui, |ui| {
                        for s in [512, 1024, 2048, 4096] {
                            ui.selectable_value(&mut p.tex_size, s, s.to_string());
                        }
                    });
                });
                let k = self.tex_mat();
                let name = self.scene.tex_of(k).and_then(|t| self.scene.images.get(t)).map(|i| format!("{} ({} x {})", i.name, i.w, i.h));
                heading(ui, &format!("Texture: {}", self.scene.materials[k].name));
                note(ui, name.as_deref().unwrap_or("None yet; the first stroke makes one"));
                ui.horizontal(|ui| {
                    use crate::cmds::Ext;
                    if ui.button("New").clicked() {
                        self.new_texture(self.paint.tex_size);
                    }
                    for (n, c) in [("Load...", Ext::TexLoad), ("Save...", Ext::TexSave), ("Remove", Ext::TexClear)] {
                        if ui.button(n).clicked() {
                            self.run(Cmd::X(c));
                        }
                    }
                });
                note(ui, "Paint straight onto the model. Gradients: drag from the first to the second color. Paint Line and Paint Lasso color when you let go. Clone: Ctrl-click the place to copy from, then paint. Fill colors the selected polygons, or everything.");
            }
            LeftTab::Weights => {
                num_row(ui, "Value", &mut p.value, Unit::Pct, 0.0, 1.0);
                row(ui, "Map", |ui, w| field(ui, w, |ui| ui.add_sized([w, 19.0], egui::TextEdit::singleline(&mut p.map))));
                let l: Vec<String> = self.scene.mesh().map(|m| crate::wool::plain_maps(m)).unwrap_or_default();
                if !l.is_empty() {
                    heading(ui, "Weight Maps");
                }
                for (i, n) in l.iter().enumerate() {
                    let on = self.paint.map == *n;
                    let (r, resp) = list_row(ui, i, on);
                    let shown = n
                        .strip_prefix(crate::anim::BONE)
                        .and_then(|j| j.parse().ok())
                        .and_then(|j: u32| self.scene.get(j))
                        .map(|i| format!("Joint: {}", i.name))
                        .unwrap_or(n.clone());
                    ui.painter().text(r.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, shown, egui::FontId::proportional(11.5), if on { ACCENT } else { Color32::BLACK });
                    if resp.on_hover_text("Click to paint this map, right-click to remove it").clicked() {
                        self.paint.map = n.clone();
                        self.paint.brush = Some(if n == MASK { Brush::Mask } else { Brush::Weight });
                    } else if ui.input(|i| i.pointer.secondary_clicked() && i.pointer.latest_pos().is_some_and(|p| r.contains(p))) {
                        let n = n.clone();
                        self.edit("Remove Weight Map", |m, _| {
                            m.maps.retain(|k| k.name != n);
                            Ok(())
                        });
                    }
                }
                note(ui, "Masked parts are left alone by the sculpt brushes. Ctrl paints zero, Shift evens out.");
            }
            LeftTab::Hair => {
                self.comb_form(ui, "comb");
                note(ui, "The brushes move the curves that guide the hair; their roots stay. Shift smooths, Ctrl works the other way round.");
            }
            LeftTab::Particle => note(ui, "These brushes move loose points of the mesh. Particles To Mesh makes such points from particles, Particle Paint sets new ones."),
            _ => note(ui, "Drag over the model. Ctrl works the other way round, Shift smooths. [ and ] change the size. More polygons give finer results (D)."),
        }
        ui.add_space(4.0);
    }
    /// The map that colours the surface right now.
    pub fn shown_map(&self) -> Option<String> {
        self.paint.brush.filter(|b| b.on_weights()).map(|b| self.map_name(b))
    }
}
pub fn note(ui: &mut Ui, t: &str) {
    ui.label(egui::RichText::new(crate::ui::key_names(t)).color(hex(0x9a9a9a)).size(11.0));
}

/// Pictures belong to the scene; this keeps the borrow short for tests.
#[cfg(test)]
pub fn texel(p: &crate::scene::Picture, x: u32, y: u32) -> Vec3 {
    rgb(&p.px, y * p.w + x)
}
