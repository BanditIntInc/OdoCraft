//! Movement over time: keys, links between items, and bones that bend a mesh.
use crate::mesh::*;
use crate::scene::*;
use crate::tools::to_euler;
use glam::{Mat3, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Key {
    /// Frame number.
    pub t: f32,
    pub v: f32,
    /// 0 smooth, 1 linear, 2 stepped
    pub ease: u8,
}
pub const EASES: [&str; 3] = ["Smooth", "Linear", "Stepped"];
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Track {
    pub chan: u8,
    pub keys: Vec<Key>,
}
/// The settings of an item that can change over time.
pub const CHANS: [&str; 11] =
    ["Position X", "Position Y", "Position Z", "Rotation X", "Rotation Y", "Rotation Z", "Scale X", "Scale Y", "Scale Z", "Path Position", "Radiance / Focal Length"];

impl Track {
    pub fn at(&self, t: f32) -> f32 {
        let k = &self.keys;
        let i = k.partition_point(|k| k.t <= t);
        if k.is_empty() {
            return 0.0;
        }
        if i == 0 {
            return k[0].v;
        }
        if i == k.len() {
            return k[i - 1].v;
        }
        let (a, b) = (k[i - 1], k[i]);
        let l = (b.t - a.t).max(1e-6);
        let x = (t - a.t) / l;
        match a.ease {
            2 => a.v,
            1 => a.v + (b.v - a.v) * x,
            _ => {
                // Turning points stay turning points: the curve never swings past a key.
                let slope = |j: usize| {
                    if j == 0 || j + 1 >= k.len() {
                        return 0.0;
                    }
                    let (p, q, r) = (k[j - 1], k[j], k[j + 1]);
                    let (s, u) = ((q.v - p.v) / (q.t - p.t).max(1e-6), (r.v - q.v) / (r.t - q.t).max(1e-6));
                    if s * u <= 0.0 { 0.0 } else { ((s + u) * 0.5).clamp(-3.0 * s.abs().min(u.abs()), 3.0 * s.abs().min(u.abs())) }
                };
                let (m, n) = (slope(i - 1) * l, slope(i) * l);
                let (x2, x3) = (x * x, x * x * x);
                a.v * (2.0 * x3 - 3.0 * x2 + 1.0) + m * (x3 - 2.0 * x2 + x) + b.v * (3.0 * x2 - 2.0 * x3) + n * (x3 - x2)
            }
        }
    }
    pub fn put(&mut self, t: f32, v: f32, ease: u8) {
        match self.keys.iter_mut().find(|k| (k.t - t).abs() < 1e-3) {
            Some(k) => k.v = v,
            None => {
                let i = self.keys.partition_point(|k| k.t < t);
                self.keys.insert(i, Key { t, v, ease });
            }
        }
    }
}

impl Item {
    pub fn chan(&self, c: u8) -> f32 {
        match (c, &self.what) {
            (0..=2, _) => self.pos[c as usize],
            (3..=5, _) => self.rot[c as usize - 3],
            (6..=8, _) => self.scl[c as usize - 6],
            (9, _) => self.along,
            (_, What::Light(l)) => l.power,
            (_, What::Camera(k)) => k.focal,
            (_, What::Grains(g)) => g.p.f("rate"),
            _ => 0.0,
        }
    }
    pub fn set_chan(&mut self, c: u8, v: f32) {
        if !v.is_finite() {
            return;
        }
        match (c, &mut self.what) {
            (0..=2, _) => self.pos[c as usize] = v,
            (3..=5, _) => self.rot[c as usize - 3] = v,
            (6..=8, _) => self.scl[c as usize - 6] = v,
            (9, _) => self.along = v,
            (_, What::Light(l)) => l.power = v.max(0.0),
            (_, What::Camera(k)) => k.focal = v.max(1e-4),
            (_, What::Grains(g)) => g.p.set("rate", v),
            _ => {}
        }
    }
    /// Is there a key at this frame?
    pub fn has_key(&self, c: u8, t: f32) -> bool {
        self.keys.iter().any(|k| k.chan == c && k.keys.iter().any(|k| (k.t - t).abs() < 0.5))
    }
    /// Keys that set themselves: 0 never, 1 only where there are keys already, 2 always.
    pub fn auto(&mut self, t: f32, chans: std::ops::Range<u8>, ease: u8, how: u8) {
        match how {
            0 => {}
            1 => {
                let l: Vec<u8> = self.keys.iter().filter(|k| chans.contains(&k.chan)).map(|k| k.chan).collect();
                l.into_iter().for_each(|c| self.key(t, c..c + 1, ease));
            }
            _ => self.key(t, chans, ease),
        }
    }
    pub fn key(&mut self, t: f32, chans: std::ops::Range<u8>, ease: u8) {
        for c in chans {
            let v = self.chan(c);
            let i = self.keys.iter().position(|k| k.chan == c).unwrap_or_else(|| {
                self.keys.push(Track { chan: c, keys: vec![] });
                self.keys.len() - 1
            });
            self.keys[i].put(t, v, ease);
        }
    }
}

// ---------------------------------------------------------------- links

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum LinkKind {
    Position,
    Rotation,
    Scale,
    /// Looks at the other item.
    Aim,
    /// Travels along a curve of the other item.
    Path,
}
impl LinkKind {
    pub const ALL: [(LinkKind, &'static str); 5] =
        [(LinkKind::Position, "Position"), (LinkKind::Rotation, "Rotation"), (LinkKind::Scale, "Scale"), (LinkKind::Aim, "Direction"), (LinkKind::Path, "Path")];
    pub fn label(self) -> &'static str {
        LinkKind::ALL.iter().find(|k| k.0 == self).unwrap().1
    }
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Link {
    pub kind: LinkKind,
    pub to: u32,
    /// Distance or turn kept from the moment the link was made.
    pub off: Vec3,
    pub on: bool,
}

pub fn axes(m: Mat4) -> Mat3 {
    let m = Mat3::from_mat4(m);
    Mat3::from_cols(m.x_axis.normalize_or(Vec3::X), m.y_axis.normalize_or(Vec3::Y), m.z_axis.normalize_or(Vec3::Z))
}

impl Scene {
    /// Puts every item where its keys say it is at a moment.
    pub fn go_to(&mut self, t: f32) {
        self.key_to(t);
        self.follow();
        self.settle_dust();
    }
    pub fn key_to(&mut self, t: f32) {
        self.time.now = t;
        for i in &mut self.items {
            for k in std::mem::take(&mut i.keys) {
                if !k.keys.is_empty() {
                    i.set_chan(k.chan, k.at(t));
                    i.keys.push(k);
                }
            }
        }
    }
    /// Lets linked items follow their partners.
    pub fn follow(&mut self) {
        for n in 0..self.items.len() {
            let (id, up, along) = (self.items[n].id, self.items[n].parent, self.items[n].along);
            for l in self.items[n].cons.clone().into_iter().filter(|l| l.on) {
                if l.to == id || self.get(l.to).is_none() || self.is_under(l.to, id) {
                    continue;
                }
                let target = self.world(l.to);
                let base = up.map(|u| self.world(u)).unwrap_or(Mat4::IDENTITY);
                let back = base.inverse();
                match l.kind {
                    LinkKind::Position => {
                        // A parent that is flat has no inverse; the item then stays where it was.
                        let p = back.transform_point3(target.w_axis.truncate() + l.off);
                        if p.is_finite() {
                            self.items[n].pos = p;
                        }
                    }
                    LinkKind::Rotation => {
                        let q = Quat::from_mat3(&(axes(base).transpose() * axes(target)));
                        self.items[n].rot = to_euler(q) + l.off;
                    }
                    LinkKind::Scale => self.items[n].scl = self.get(l.to).unwrap().scl * l.off,
                    LinkKind::Aim => {
                        let at = self.world(id).w_axis.truncate();
                        let d = (target.w_axis.truncate() - at).normalize_or_zero();
                        if d != Vec3::ZERO {
                            // Cameras and lights look along their own -Z; upright is kept.
                            let z = -d;
                            let x = Vec3::Y.cross(z).normalize_or(Vec3::X);
                            let m = Mat3::from_cols(x, z.cross(x), z);
                            self.items[n].rot = to_euler(Quat::from_mat3(&(axes(base).transpose() * m)));
                        }
                    }
                    LinkKind::Path => {
                        let Some(m) = self.shape(l.to).map(|s| s.0.clone()) else { continue };
                        let Some(c) = m.curves.first() else { continue };
                        let p: Vec<Vec3> = crate::curve::sample(&m, c, 24).into_iter().map(|p| target.transform_point3(p)).collect();
                        let (p, d) = crate::curve::at(&p, along);
                        let q = back.transform_point3(p + l.off);
                        if q.is_finite() {
                            self.items[n].pos = q;
                        }
                        if !self.items[n].cons.iter().any(|c| c.on && c.kind == LinkKind::Aim) {
                            let x = Vec3::Y.cross(-d).normalize_or(Vec3::X);
                            let m = Mat3::from_cols(x, (-d).cross(x), -d);
                            self.items[n].rot = to_euler(Quat::from_mat3(&(axes(base).transpose() * m)));
                        }
                    }
                }
            }
        }
    }
    pub fn link(&mut self, id: u32, to: u32, kind: LinkKind) {
        let (a, b) = (self.world(id), self.world(to));
        let off = match kind {
            LinkKind::Position => (a.w_axis - b.w_axis).truncate(),
            LinkKind::Rotation => {
                let up = self.get(id).and_then(|i| i.parent).map(|u| self.world(u)).unwrap_or(Mat4::IDENTITY);
                self.get(id).unwrap().rot - to_euler(Quat::from_mat3(&(axes(up).transpose() * axes(b))))
            }
            LinkKind::Scale => {
                let (s, t) = (self.get(id).unwrap().scl, self.get(to).unwrap().scl);
                Vec3::from_array(std::array::from_fn(|i| if t[i].abs() > 1e-9 { s[i] / t[i] } else { 1.0 }))
            }
            _ => Vec3::ZERO,
        };
        let i = self.get_mut(id).unwrap();
        i.cons.retain(|c| c.kind != kind);
        i.cons.push(Link { kind, to, off, on: true });
        self.follow();
    }

    // ------------------------------------------------------------ bones
    /// Ties a mesh to bones; every point follows the nearest ones.
    pub fn bind(&mut self, id: u32, joints: &[u32]) -> Result<(), String> {
        let Some(m) = self.get(id).and_then(|i| i.mesh()).cloned() else { return Err("Select a mesh to bind".into()) };
        if joints.is_empty() {
            return Err("Make a skeleton first".into());
        }
        let w = self.world(id);
        let bones: Vec<(u32, Vec<(Vec3, Vec3)>)> = joints
            .iter()
            .map(|j| {
                let a = self.world(*j).w_axis.truncate();
                let kids: Vec<(Vec3, Vec3)> =
                    self.items.iter().filter(|i| i.parent == Some(*j) && matches!(i.what, What::Joint)).map(|i| (a, self.world(i.id).w_axis.truncate())).collect();
                (*j, if kids.is_empty() { vec![(a, a)] } else { kids })
            })
            .collect();
        let mut m = (*m).clone();
        m.maps.retain(|k| !k.name.starts_with(BONE));
        let n = m.pos.len();
        let mut val = vec![vec![0f32; n]; bones.len()];
        for v in 0..n {
            let p = w.transform_point3(m.pos[v]);
            let mut l: Vec<(f32, usize)> = bones
                .iter()
                .enumerate()
                .map(|(k, b)| {
                    let d = b.1.iter().map(|(a, b)| {
                        let d = *b - *a;
                        p.distance(*a + d * ((p - *a).dot(d) / d.length_squared().max(1e-20)).clamp(0.0, 1.0))
                    });
                    (d.fold(f32::INFINITY, f32::min), k)
                })
                .collect();
            l.sort_by(|a, b| a.0.total_cmp(&b.0));
            l.truncate(3);
            let near = l[0].0.max(1e-6);
            let sum: f32 = l.iter().map(|x| (near / x.0.max(1e-6)).powi(4)).sum();
            l.iter().for_each(|x| val[x.1][v] = (near / x.0.max(1e-6)).powi(4) / sum);
        }
        // Soften the change from bone to bone over the surface.
        let t = m.topo();
        for _ in 0..3 {
            for k in &mut val {
                let old = k.clone();
                (0..n).filter(|v| !t.vverts[*v].is_empty()).for_each(|v| k[v] = old[v] * 0.5 + t.vverts[v].iter().map(|w| old[*w as usize]).sum::<f32>() * 0.5 / t.vverts[v].len() as f32);
            }
        }
        for ((j, _), val) in bones.iter().zip(val) {
            m.maps.push(VMap { name: format!("{BONE}{j}"), val });
        }
        let skin = joints.iter().map(|j| (*j, self.world(*j).inverse() * w)).collect();
        let i = self.get_mut(id).unwrap();
        i.what = What::Mesh(m.into());
        i.skin = skin;
        Ok(())
    }
    /// Where the bones carry the points of a mesh right now, or nothing when it is at rest.
    pub fn bent(&self, id: u32) -> Option<Mesh> {
        let i = self.get(id)?;
        let m = i.mesh()?;
        if i.skin.is_empty() {
            return None;
        }
        let home = self.world(id).inverse();
        let turn: Vec<(Mat4, &VMap)> =
            i.skin.iter().filter(|s| self.get(s.0).is_some()).filter_map(|(j, b)| Some((home * self.world(*j) * *b, m.map(&format!("{BONE}{j}"))?))).collect();
        if turn.iter().all(|t| t.0.abs_diff_eq(Mat4::IDENTITY, 1e-5)) {
            return None;
        }
        let mut o = (**m).clone();
        for (v, p) in o.pos.iter_mut().enumerate() {
            let (mut s, mut w) = (Vec3::ZERO, 0.0);
            for (t, k) in &turn {
                let x = k.val.get(v).copied().unwrap_or(0.0);
                if x > 0.0 {
                    s += t.transform_point3(*p) * x;
                    w += x;
                }
            }
            if w > 1e-6 {
                *p = s / w;
            }
        }
        Some(o)
    }
}
pub const BONE: &str = "Bone ";
