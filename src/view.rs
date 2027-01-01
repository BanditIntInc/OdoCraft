//! Cameras of the 3D view and finding what is under the pointer.
use crate::disp::Disp;
use crate::mesh::*;
use crate::scene::{Camera, Scene, What};
use crate::tools::ViewInfo;
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Look {
    Perspective,
    Camera,
    Top,
    Bottom,
    Front,
    Back,
    Right,
    Left,
}
impl Look {
    pub const ALL: [(Look, &'static str); 8] = [
        (Look::Perspective, "Perspective"),
        (Look::Camera, "Camera"),
        (Look::Top, "Top"),
        (Look::Bottom, "Bottom"),
        (Look::Front, "Front"),
        (Look::Back, "Back"),
        (Look::Right, "Right"),
        (Look::Left, "Left"),
    ];
    pub fn label(self) -> &'static str {
        Look::ALL.iter().find(|l| l.0 == self).unwrap().1
    }
    pub fn flat(self) -> bool {
        !matches!(self, Look::Perspective | Look::Camera)
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style {
    Solid,
    Default,
    Shaded,
    Wire,
}
impl Style {
    pub const ALL: [(Style, &'static str); 4] = [(Style::Wire, "Wireframe"), (Style::Solid, "Solid"), (Style::Shaded, "Shaded"), (Style::Default, "Default")];
    pub fn label(self) -> &'static str {
        Style::ALL.iter().find(|l| l.0 == self).unwrap().1
    }
}

/// Vertical opening angle of the free perspective view.
pub const FOV: f32 = 0.6;

#[derive(Clone, Debug)]
pub struct View {
    pub look: Look,
    pub center: Vec3,
    pub dist: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    pub style: Style,
    pub wire: bool,
    pub grid: bool,
    /// Cameras, lights and joints are drawn.
    pub helpers: bool,
    /// The text in the corner.
    pub info: bool,
    /// The small buttons above the view are folded away.
    pub fold: bool,
    /// The work plane lies across this axis; none picks it by the view.
    pub plane: Option<usize>,
    /// Sideways step of the eye, for a picture per eye.
    pub eye: f32,
}
/// How far the eye stands from the middle at first, in metres.
pub const START: f32 = 20.0;
impl View {
    pub fn new(look: Look) -> View {
        View { look, center: Vec3::ZERO, dist: START, yaw: 0.456, pitch: -0.28, roll: 0.0, style: Style::Solid, wire: true, grid: true, helpers: true, info: true, fold: false, plane: None, eye: 0.0 }
    }
    pub fn turn(&self) -> Quat {
        use std::f32::consts::{FRAC_PI_2, PI};
        match self.look {
            Look::Perspective | Look::Camera => {
                Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch) * Quat::from_rotation_z(self.roll)
            }
            Look::Top => Quat::from_rotation_x(-FRAC_PI_2),
            Look::Bottom => Quat::from_rotation_x(FRAC_PI_2),
            Look::Front => Quat::IDENTITY,
            Look::Back => Quat::from_rotation_y(PI),
            Look::Right => Quat::from_rotation_y(FRAC_PI_2),
            Look::Left => Quat::from_rotation_y(-FRAC_PI_2),
        }
    }
}

/// A view at one moment: matrices, size and handy conversions. All in world space.
#[derive(Clone, Copy, Debug)]
pub struct Snap {
    pub view: Mat4,
    pub proj: Mat4,
    pub size: Vec2,
    pub eye: Vec3,
    pub flat: bool,
    pub x: Vec3,
    pub y: Vec3,
    pub dir: Vec3,
    pub plane: Option<usize>,
}
impl Snap {
    pub fn new(v: &View, size: Vec2, scene: &Scene, reach: f32) -> Snap {
        let mut s = Snap::plain(v, size, scene, reach);
        s.plane = v.plane;
        if v.eye != 0.0 {
            let d = s.x * v.eye;
            s.eye += d;
            s.view *= Mat4::from_translation(-d);
        }
        s
    }
    fn plain(v: &View, size: Vec2, scene: &Scene, reach: f32) -> Snap {
        let size = size.max(Vec2::splat(8.0));
        let asp = size.x / size.y;
        if v.look == Look::Camera
            && let Some((id, c)) = scene.main_cam().and_then(|i| scene.get(i)).and_then(|i| if let What::Camera(c) = &i.what { Some((i.id, c)) } else { None })
        {
            let w = scene.world(id);
            let m = Mat3::from_mat4(w);
            let m = Mat3::from_cols(m.x_axis.normalize(), m.y_axis.normalize(), m.z_axis.normalize());
            let eye = w.w_axis.truncate();
            return Snap::make(eye, m, camera_fov(c, scene, asp), asp, size, false, 0.01, reach.max(10.0) * 4.0);
        }
        let m = Mat3::from_quat(v.turn());
        if v.look.flat() {
            let far = reach.max(v.dist) * 8.0;
            let eye = v.center + m.z_axis * far * 0.5;
            let h = v.dist * (FOV * 0.5).tan();
            let mut s = Snap::make(eye, m, FOV, asp, size, true, 0.0, far);
            s.proj = ortho(h * asp, h, 0.0, far);
            return s;
        }
        let eye = v.center + m.z_axis * v.dist;
        let far = (v.dist + reach) * 3.0;
        // A tight near plane keeps lines crisp on surfaces.
        let near = (v.dist * 0.02).max(far * 2e-5);
        Snap::make(eye, m, FOV, asp, size, false, near, far)
    }
    #[allow(clippy::too_many_arguments)]
    fn make(eye: Vec3, m: Mat3, fov: f32, asp: f32, size: Vec2, flat: bool, near: f32, far: f32) -> Snap {
        let view = Mat4::from_mat3(m.transpose()) * Mat4::from_translation(-eye);
        let proj = if flat { Mat4::IDENTITY } else { persp(fov, asp, near, far) };
        Snap { view, proj, size, eye, flat, x: m.x_axis, y: m.y_axis, dir: -m.z_axis, plane: None }
    }
    pub fn info(&self, model: Mat4) -> ViewInfo {
        ViewInfo { mvp: self.proj * self.view * model, size: self.size }
    }
    /// Ray through a pixel, in the space of `model`.
    pub fn ray(&self, p: Vec2, model: Mat4) -> (Vec3, Vec3) {
        let n = Vec2::new(p.x / self.size.x * 2.0 - 1.0, 1.0 - p.y / self.size.y * 2.0);
        let (o, d) = if self.flat {
            let (w, h) = (1.0 / self.proj.x_axis.x, 1.0 / self.proj.y_axis.y);
            (self.eye + self.x * n.x * w + self.y * n.y * h, self.dir)
        } else {
            let d = self.dir + self.x * (n.x / self.proj.x_axis.x) + self.y * (n.y / self.proj.y_axis.y);
            (self.eye, d.normalize())
        };
        let i = model.inverse();
        (i.transform_point3(o), i.transform_vector3(d))
    }
    /// World length of one pixel at a point.
    pub fn pixel(&self, at: Vec3) -> f32 {
        let h = 2.0 / self.proj.y_axis.y / self.size.y;
        if self.flat { h } else { h * (at - self.eye).dot(self.dir).max(1e-6) }
    }
}
fn camera_fov(c: &Camera, s: &Scene, asp: f32) -> f32 {
    // The whole picture must fit into the view.
    let pic = s.render.w as f32 / s.render.h.max(1) as f32;
    let h = c.film[0] / pic;
    let h = if asp < pic { h * pic / asp } else { h };
    2.0 * (h * 0.5 / c.focal.max(1e-5)).atan()
}
fn persp(fov: f32, asp: f32, n: f32, f: f32) -> Mat4 {
    let k = 1.0 / (fov * 0.5).tan();
    Mat4::from_cols_array(&[k / asp, 0., 0., 0., 0., k, 0., 0., 0., 0., (f + n) / (n - f), -1., 0., 0., 2.0 * f * n / (n - f), 0.])
}
fn ortho(w: f32, h: f32, n: f32, f: f32) -> Mat4 {
    Mat4::from_cols_array(&[1. / w, 0., 0., 0., 0., 1. / h, 0., 0., 0., 0., -2. / (f - n), 0., 0., 0., -(f + n) / (f - n), 1.])
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    Vert(u32),
    Edge(E),
    Poly(u32),
}

fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
    (p.distance(a + d * t), t)
}
pub fn dist_to_line(p: Vec2, pts: &[Vec2]) -> f32 {
    pts.windows(2).map(|w| seg_dist(p, w[0], w[1]).0).fold(f32::INFINITY, f32::min)
}

/// Looks through one mesh from one view.
pub struct Looker<'a> {
    pub m: &'a Mesh,
    pub d: &'a Disp,
    pub s: &'a Snap,
    pub model: Mat4,
    /// Wireframe: nothing hides anything.
    pub open: bool,
    info: ViewInfo,
}
impl<'a> Looker<'a> {
    pub fn new(m: &'a Mesh, d: &'a Disp, s: &'a Snap, model: Mat4, open: bool) -> Self {
        Looker { m, d, s, model, open, info: s.info(model) }
    }
    pub fn surface(&self, p: Vec2) -> Option<(u32, Vec3, f32)> {
        let (o, d) = self.s.ray(p, self.model);
        let h = self.d.bvh().hit(o, d, 0.0, f32::INFINITY, false)?;
        Some((self.d.poly[h.tri as usize], o + d * h.t, h.t))
    }
    pub fn visible(&self, q: Vec3) -> bool {
        if self.open {
            return true;
        }
        let (p, w) = self.info.project(q);
        if w <= 0.0 {
            return false;
        }
        let (o, d) = self.s.ray(p, self.model);
        let t = (q - o).dot(d) / d.length_squared();
        self.d.bvh().hit(o, d, 0.0, t * (1.0 - 1e-3) - 1e-6, true).is_none()
    }
    pub fn vert(&self, p: Vec2, reach: f32) -> Option<u32> {
        let mut near: Vec<(f32, f32, u32)> = vec![];
        for v in 0..self.m.pos.len() as u32 {
            if self.d.hidden[v as usize] {
                continue;
            }
            let (q, w) = self.info.project(self.d.at(v));
            let r = q.distance(p);
            if w > 0.0 && r <= reach {
                near.push((r, w, v));
            }
        }
        near.sort_by(|a, b| (a.0 + a.1 * 1e-3).total_cmp(&(b.0 + b.1 * 1e-3)));
        near.into_iter().take(40).find(|n| self.visible(self.d.at(n.2))).map(|n| n.2)
    }
    pub fn edge(&self, p: Vec2, reach: f32) -> Option<E> {
        let mut near: Vec<(f32, Vec3, E)> = vec![];
        for (e, l) in &self.d.lines {
            let mut best = (reach, Vec3::ZERO);
            let mut a = self.info.project(self.d.pos[l[0] as usize]);
            for w in l.windows(2) {
                let b = self.info.project(self.d.pos[w[1] as usize]);
                if a.1 > 0.0 && b.1 > 0.0 {
                    let (r, t) = seg_dist(p, a.0, b.0);
                    if r < best.0 {
                        // Undo the perspective so the point really lies under the pointer.
                        let k = t / b.1 / ((1.0 - t) / a.1 + t / b.1);
                        best = (r, self.d.pos[w[0] as usize].lerp(self.d.pos[w[1] as usize], k));
                    }
                }
                a = b;
            }
            if best.0 < reach {
                near.push((best.0, best.1, *e));
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter().take(40).find(|n| self.visible(n.1)).map(|n| n.2)
    }
    pub fn pick(&self, mode: Mode, p: Vec2) -> Option<Pick> {
        match mode.comp() {
            Mode::Vert => self.vert(p, 14.0).map(Pick::Vert),
            Mode::Edge => self.edge(p, 11.0).map(Pick::Edge),
            _ => self.surface(p).map(|h| Pick::Poly(h.0)),
        }
    }
    /// The part closest to the pointer, near or far.
    pub fn nearest(&self, mode: Mode, p: Vec2) -> Option<Pick> {
        let far = f32::INFINITY;
        match mode.comp() {
            Mode::Vert => self.vert(p, far).map(Pick::Vert),
            Mode::Edge => self.edge(p, far).map(Pick::Edge),
            _ => self.surface(p).map(|h| h.0).or_else(|| {
                // Beside the mesh: the polygon at the closest edge that can be seen.
                let e = self.edge(p, far)?;
                let l = |k: usize| self.m.polys[k].v.contains(&e.0) && self.m.polys[k].v.contains(&e.1) && !self.m.polys[k].hidden;
                let all: Vec<usize> = (0..self.m.polys.len()).filter(|k| l(*k)).collect();
                all.iter().copied().find(|k| self.visible(self.m.poly_center(*k))).or(all.first().copied()).map(|k| k as u32)
            }).map(Pick::Poly),
        }
    }
    /// Everything inside a drawn outline.
    pub fn lasso(&self, mode: Mode, line: &[Vec2], through: bool) -> Vec<Pick> {
        use rayon::prelude::*;
        let inside = |p: Vec2| {
            let mut c = false;
            for i in 0..line.len() {
                let (a, b) = (line[i], line[(i + 1) % line.len()]);
                if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
                    c = !c;
                }
            }
            c
        };
        let ok = |q: Vec3| {
            let (p, w) = self.info.project(q);
            w > 0.0 && inside(p)
        };
        let seen = |q: Vec3| through || self.visible(q);
        match mode.comp() {
            Mode::Vert => (0..self.m.pos.len() as u32)
                .into_par_iter()
                .filter(|v| !self.d.hidden[*v as usize] && ok(self.d.at(*v)) && seen(self.d.at(*v)))
                .map(Pick::Vert)
                .collect(),
            Mode::Edge => self
                .d
                .lines
                .par_iter()
                .filter(|(_, l)| {
                    let (a, b) = (self.d.pos[l[0] as usize], self.d.pos[*l.last().unwrap() as usize]);
                    let mid = if l.len() > 2 { self.d.pos[l[l.len() / 2] as usize] } else { (a + b) * 0.5 };
                    ok(a) && ok(b) && seen(mid)
                })
                .map(|(e, _)| Pick::Edge(*e))
                .collect(),
            _ => {
                // A polygon counts when its middle is inside.
                let mut sum = vec![(Vec3::ZERO, 0f32); self.m.polys.len()];
                for (i, t) in self.d.tris.iter().enumerate() {
                    let q = t.map(|v| self.d.pos[v as usize]);
                    let a = (q[1] - q[0]).cross(q[2] - q[0]).length().max(1e-20);
                    let s = &mut sum[self.d.poly[i] as usize];
                    s.0 += (q[0] + q[1] + q[2]) / 3.0 * a;
                    s.1 += a;
                }
                sum.par_iter()
                    .enumerate()
                    .filter(|(_, s)| s.1 > 0.0 && ok(s.0 / s.1))
                    .filter(|(i, s)| {
                        // Curved polygons do not contain their middle, so look for the polygon itself.
                        seen(s.0 / s.1) || {
                            let (p, _) = self.info.project(s.0 / s.1);
                            self.surface(p).is_some_and(|h| h.0 == *i as u32)
                        }
                    })
                    .map(|(i, _)| Pick::Poly(i as u32))
                    .collect()
            }
        }
    }
}

/// Where along an axis the pointer ray passes closest.
pub fn along_axis(ray: (Vec3, Vec3), at: Vec3, axis: Vec3) -> Option<f32> {
    let (o, d) = (ray.0, ray.1.normalize_or_zero());
    let a = axis.normalize_or_zero();
    let b = a.dot(d);
    let den = 1.0 - b * b;
    if den < 1e-4 {
        return None;
    }
    let w = at - o;
    Some((b * d.dot(w) - a.dot(w)) / den)
}
pub fn on_plane(ray: (Vec3, Vec3), at: Vec3, n: Vec3) -> Option<Vec3> {
    let k = ray.1.dot(n);
    if k.abs() < 1e-4 * ray.1.length() {
        return None;
    }
    let t = (at - ray.0).dot(n) / k;
    (t > 0.0).then(|| ray.0 + ray.1 * t)
}
