//! The document: items, materials, lighting and undo.
use crate::anim::{Link, Track};
use crate::mesh::*;
use crate::tools::euler;
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Material {
    pub name: String,
    pub diff_col: [f32; 3],
    pub diff_amt: f32,
    pub spec_col: [f32; 3],
    pub spec_amt: f32,
    pub rough: f32,
    pub refl_col: [f32; 3],
    pub refl_amt: f32,
    pub fresnel: f32,
    pub tran_col: [f32; 3],
    pub tran_amt: f32,
    pub ior: f32,
    pub lum_col: [f32; 3],
    pub lum: f32,
    pub smooth: f32,
    pub diff_rough: f32,
    /// How much stronger the shine gets at flat angles.
    pub spec_fres: f32,
    pub tran_rough: f32,
    pub coat: f32,
    pub dissolve: f32,
    /// Reflections get as rough as the shine.
    pub blurry: bool,
    /// Height of bumps in metres.
    pub bump: f32,
    /// Picture for the diffuse colour. Only on the way in: `settle` turns it into a layer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tex: Option<usize>,
}
impl Default for Material {
    fn default() -> Self {
        Material {
            name: "Material".into(),
            diff_col: [1.0; 3],
            diff_amt: 0.8,
            spec_col: [1.0; 3],
            spec_amt: 0.2,
            rough: 0.4,
            refl_col: [1.0; 3],
            refl_amt: 0.0,
            fresnel: 0.0,
            tran_col: [1.0; 3],
            tran_amt: 0.0,
            ior: 1.0,
            lum_col: [1.0; 3],
            lum: 0.0,
            smooth: 40.0,
            diff_rough: 0.0,
            spec_fres: 0.0,
            tran_rough: 0.0,
            coat: 0.0,
            dissolve: 0.0,
            blurry: false,
            bump: 0.005,
            tex: None,
        }
    }
}
impl Material {
    pub fn base(&self) -> Vec3 {
        Vec3::from(self.diff_col) * self.diff_amt
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Camera {
    /// Metres, like the film size.
    pub focal: f32,
    pub film: [f32; 2],
    pub focus: f32,
    pub fstop: f32,
    pub dof: bool,
}
impl Default for Camera {
    fn default() -> Self {
        Camera { focal: 0.05, film: [0.036, 0.024], focus: 4.0, fstop: 4.0, dof: false }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Light {
    pub point: bool,
    pub color: [f32; 3],
    pub power: f32,
    /// Spread angle in degrees for sunlight, radius in metres for point lights.
    pub soft: f32,
}
impl Default for Light {
    fn default() -> Self {
        Light { point: false, color: [1.0; 3], power: 3.0, soft: 0.0 }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub enum What {
    Mesh(#[serde(with = "mesh_io")] Arc<Mesh>),
    Camera(Camera),
    Light(Light),
    Group,
    /// Shows the mesh of another item in its own place.
    Instance(u32),
    /// A bone; it reaches to the bones below it.
    Joint,
    /// Shows the mesh of another item many times over, at places in this item's own space.
    Replica(u32, #[serde(with = "spots")] Arc<Vec<Mat4>>),
    /// Something that makes, moves or changes particles.
    Grains(Box<crate::grains::Grain>),
}

/// Largest picture kept, in bytes of dots: 16384 by 16384 at four bytes each.
pub const PICTURE_BYTES: usize = 1 << 30;
/// Bytes of the dots of a picture of this size, or None when it is too large to hold.
pub fn dot_bytes(w: u32, h: u32) -> Option<usize> {
    (w as usize).checked_mul(h as usize)?.checked_mul(4).filter(|b| *b <= PICTURE_BYTES)
}
/// A picture that lies on surfaces. Four bytes per dot, top row first.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Picture {
    pub name: String,
    pub w: u32,
    pub h: u32,
    #[serde(with = "dots")]
    pub px: Arc<Vec<u8>>,
}
impl Picture {
    pub fn plain(name: &str, size: u32, c: [u8; 3]) -> Picture {
        let px = [c[0], c[1], c[2], 255].repeat((size * size) as usize);
        Picture { name: name.into(), w: size, h: size, px: px.into() }
    }
    /// Whether the dots are exactly as many as the size asks for, and not too many.
    pub fn sized(&self) -> bool {
        dot_bytes(self.w, self.h) == Some(self.px.len())
    }
    /// Colour and opacity at a texture position, blended between the dots around it.
    pub fn dot(&self, u: glam::Vec2) -> (Vec3, f32) {
        let (w, h) = (self.w as i32, self.h as i32);
        if w == 0 || h == 0 || !u.is_finite() {
            return (Vec3::ONE, 1.0);
        }
        let q = glam::Vec2::new(u.x * w as f32 - 0.5, (1.0 - u.y) * h as f32 - 0.5);
        let f = q.floor();
        let t = q - f;
        let c = |x: i32, y: i32| {
            let i = (y.rem_euclid(h) as usize * self.w as usize + x.rem_euclid(w) as usize) * 4;
            glam::Vec4::new(self.px[i] as f32, self.px[i + 1] as f32, self.px[i + 2] as f32, self.px[i + 3] as f32) / 255.0
        };
        let (x, y) = (f.x as i32, f.y as i32);
        let v = c(x, y).lerp(c(x + 1, y), t.x).lerp(c(x, y + 1).lerp(c(x + 1, y + 1), t.x), t.y);
        (v.truncate(), v.w)
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Time {
    pub start: f32,
    pub end: f32,
    pub fps: f32,
    pub now: f32,
    /// The part the ruler shows and playing repeats; none is everything.
    pub span: Option<(f32, f32)>,
}
impl Time {
    pub fn view(&self) -> (f32, f32) {
        self.span.map(|(a, b)| (a.max(self.start), b.min(self.end))).filter(|s| s.0 < s.1).unwrap_or((self.start, self.end))
    }
}
impl Default for Time {
    fn default() -> Self {
        Time { start: 0.0, end: 150.0, fps: 24.0, now: 0.0, span: None }
    }
}
/// Stored places of items: (item, its nine transform numbers).
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Pose {
    pub name: String,
    pub items: Vec<(u32, [f32; 9])>,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Item {
    pub id: u32,
    pub name: String,
    pub what: What,
    pub pos: Vec3,
    pub rot: Vec3,
    pub scl: Vec3,
    pub parent: Option<u32>,
    pub visible: bool,
    pub level: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<Track>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cons: Vec<Link>,
    /// Bones and where each one was when the mesh was bound.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skin: Vec<(u32, Mat4)>,
    /// How far along a linked path, from 0 to 1.
    #[serde(default)]
    pub along: f32,
    /// What a mesh does in a fusion: 0 nothing, 1 forms the body, 2 is cut out, 3 keeps what it shares.
    #[serde(default, skip_serializing_if = "none")]
    pub role: u8,
    /// This mesh is made of others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fuse: Option<Fuse>,
    /// Stands on particles: copies of a replicator, or the points of a mesh.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<crate::grains::Feed>,
    /// A remark of the person.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}
fn none(v: &u8) -> bool {
    *v == 0
}
/// A mesh that follows the meshes it is made of.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Fuse {
    pub of: Vec<u32>,
    /// Radius of the seams, in metres.
    pub round: f32,
    /// Parts along the longest side.
    pub detail: u32,
    /// The sources as they were when the mesh was made.
    #[serde(skip)]
    pub seen: u64,
}
impl Item {
    pub fn local(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scl, euler(self.rot), self.pos)
    }
    pub fn mesh(&self) -> Option<&Arc<Mesh>> {
        if let What::Mesh(m) = &self.what { Some(m) } else { None }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Env {
    pub gradient: bool,
    pub zenith: [f32; 3],
    pub sky: [f32; 3],
    pub ground: [f32; 3],
    pub nadir: [f32; 3],
    pub sky_exp: f32,
    pub ground_exp: f32,
    pub power: f32,
    pub visible: bool,
}
impl Default for Env {
    fn default() -> Self {
        Env {
            gradient: false,
            zenith: [0.2193, 0.2193, 0.231],
            sky: [0.34; 3],
            ground: [0.34; 3],
            nadir: [0.03; 3],
            sky_exp: 4.0,
            ground_exp: 4.0,
            power: 1.03,
            visible: true,
        }
    }
}
impl Env {
    /// Colour in a direction, before the intensity.
    pub fn color(&self, d: Vec3) -> Vec3 {
        let c = |a: [f32; 3]| Vec3::from(a);
        if !self.gradient {
            c(self.zenith)
        } else if d.y >= 0.0 {
            c(self.sky).lerp(c(self.zenith), 1.0 - (1.0 - d.y).powf(self.sky_exp))
        } else {
            c(self.ground).lerp(c(self.nadir), 1.0 - (1.0 + d.y).powf(self.ground_exp))
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct RenderSet {
    pub w: u32,
    pub h: u32,
    pub samples: u32,
    pub bounces: u32,
    pub indirect: bool,
}
impl Default for RenderSet {
    fn default() -> Self {
        RenderSet { w: 1280, h: 720, samples: 128, bounces: 4, indirect: true }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Scene {
    pub items: Vec<Item>,
    pub materials: Vec<Material>,
    pub env: Env,
    pub render: RenderSet,
    pub sel: Vec<u32>,
    pub next: u32,
    #[serde(default)]
    pub images: Vec<Picture>,
    #[serde(default)]
    pub time: Time,
    #[serde(default)]
    pub poses: Vec<Pose>,
    /// The shader tree, lower layers first.
    #[serde(default)]
    pub layers: Vec<crate::shade::Layer>,
    /// How many materials were given their layers so far.
    #[serde(default)]
    pub layered: usize,
    /// The camera finished pictures are taken with; none is the first one.
    #[serde(default)]
    pub cam: Option<u32>,
    /// Where particles are right now; worked out, not saved.
    #[serde(skip)]
    pub dust: crate::grains::Dust,
}
impl Scene {
    pub fn main_cam(&self) -> Option<u32> {
        let is = |i: &&Item| matches!(i.what, What::Camera(_));
        self.cam.and_then(|c| self.get(c)).filter(is).or_else(|| self.items.iter().find(is)).map(|i| i.id)
    }
    pub fn empty() -> Self {
        Scene {
            items: vec![],
            materials: vec![Material { name: "Base Material".into(), ..Default::default() }],
            env: Env::default(),
            render: RenderSet::default(),
            sel: vec![],
            next: 1,
            images: vec![],
            time: Time::default(),
            poses: vec![],
            layers: vec![],
            layered: 0,
            cam: None,
            dust: Default::default(),
        }
    }
    /// What File > New gives: an empty mesh, a camera and a sun.
    pub fn start() -> Self {
        let mut s = Scene::empty();
        let m = s.add("Mesh", What::Mesh(Default::default()));
        let c = s.add("Camera", What::Camera(Camera::default()));
        let l = s.add("Directional Light", What::Light(Light::default()));
        let c = s.get_mut(c).unwrap();
        c.pos = Vec3::new(0.0, 0.75, 4.0);
        c.rot = Vec3::new(-5.0, 0.0, 0.0);
        let l = s.get_mut(l).unwrap();
        l.pos = Vec3::new(-2.0, 2.0, 2.0);
        l.rot = Vec3::new(-30.0, -45.0, 0.0);
        s.sel = vec![m];
        s.settle();
        s
    }
    pub fn add(&mut self, name: &str, what: What) -> u32 {
        let id = self.next;
        self.next += 1;
        self.items.push(Item {
            id,
            name: self.free_name(name),
            what,
            pos: Vec3::ZERO,
            rot: Vec3::ZERO,
            scl: Vec3::ONE,
            parent: None,
            visible: true,
            level: 2,
            keys: vec![],
            cons: vec![],
            skin: vec![],
            along: 0.0,
            role: 0,
            fuse: None,
            feed: None,
            notes: String::new(),
        });
        id
    }
    pub fn free_name(&self, name: &str) -> String {
        let taken = |n: &str| self.items.iter().any(|i| i.name == n);
        if !taken(name) {
            return name.into();
        }
        (2..).map(|k| format!("{name} ({k})")).find(|n| !taken(n)).unwrap()
    }
    pub fn get(&self, id: u32) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }
    pub fn get_mut(&mut self, id: u32) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }
    /// The mesh that component edits work on.
    pub fn active(&self) -> Option<u32> {
        let is = |id: &u32| self.get(*id).is_some_and(|i| i.mesh().is_some());
        self.sel.iter().rev().copied().find(|i| is(i)).or_else(|| self.items.iter().find(|i| i.mesh().is_some()).map(|i| i.id))
    }
    pub fn mesh(&self) -> Option<&Arc<Mesh>> {
        self.get(self.active()?)?.mesh()
    }
    /// The mesh an item shows, its own or the one it copies, and the smoothing level.
    pub fn shape(&self, id: u32) -> Option<(Arc<Mesh>, u32)> {
        let i = self.get(id)?;
        match &i.what {
            What::Mesh(m) => Some((m.clone(), i.level)),
            What::Instance(of) => {
                let o = self.get(*of)?;
                // Damaged files could point round in a circle.
                if matches!(o.what, What::Instance(_)) { None } else { self.shape(*of) }
            }
            What::Replica(of, at) => {
                let o = self.get(*of)?;
                Some((spread(o.mesh()?, at), o.level))
            }
            _ => None,
        }
    }
    pub fn set_mesh(&mut self, id: u32, m: Mesh) {
        if let Some(i) = self.get_mut(id) {
            i.what = What::Mesh(Arc::new(m));
        }
    }
    /// Puts an item to a place in the scene, whatever it hangs on.
    pub fn put(&mut self, id: u32, world: Mat4) {
        let up = self.get(id).and_then(|i| i.parent).map(|p| self.world(p)).unwrap_or(Mat4::IDENTITY);
        let (scl, q, pos) = (up.inverse() * world).to_scale_rotation_translation();
        if let Some(i) = self.get_mut(id)
            && pos.is_finite()
            && scl.is_finite()
        {
            (i.pos, i.rot, i.scl) = (pos, crate::tools::to_euler(q), scl);
        }
    }
    pub fn world(&self, id: u32) -> Mat4 {
        let mut m = Mat4::IDENTITY;
        let mut at = Some(id);
        // The limit guards against damaged files with circular parents.
        for _ in 0..64 {
            let Some(i) = at.and_then(|a| self.get(a)) else { break };
            m = i.local() * m;
            at = i.parent;
        }
        m
    }
    pub fn shown(&self, id: u32) -> bool {
        let mut at = Some(id);
        for _ in 0..64 {
            let Some(i) = at.and_then(|a| self.get(a)) else { break };
            if !i.visible {
                return false;
            }
            at = i.parent;
        }
        true
    }
    pub fn is_under(&self, id: u32, top: u32) -> bool {
        let mut at = Some(id);
        for _ in 0..64 {
            match at {
                Some(a) if a == top => return true,
                Some(a) => at = self.get(a).and_then(|i| i.parent),
                None => return false,
            }
        }
        true
    }
    pub fn delete_items(&mut self, ids: &[u32]) {
        for id in ids {
            // Replicators turn into plain meshes when their original goes, and hand their places on when they go.
            if let Some(i) = self.get(*id).cloned() {
                for k in self.items.iter_mut() {
                    match (&k.what, &i.what) {
                        (What::Replica(o, at), What::Mesh(m)) if o == id => (k.what, k.level) = (What::Mesh(spread(m, at)), i.level),
                        (What::Instance(o), What::Replica(..)) if o == id => k.what = i.what.clone(),
                        _ => {}
                    }
                }
            }
            // Copies outlive the item they were made from: the first one takes over its mesh.
            if let Some((m, l)) = self.get(*id).and_then(|i| Some((i.mesh()?.clone(), i.level))) {
                let mut heir = None;
                for i in self.items.iter_mut().filter(|i| !ids.contains(&i.id)) {
                    if matches!(i.what, What::Instance(o) if o == *id) {
                        match heir {
                            None => {
                                i.what = What::Mesh(m.clone());
                                i.level = l;
                                heir = Some(i.id);
                            }
                            Some(h) => i.what = What::Instance(h),
                        }
                    }
                }
            }
            let up = self.get(*id).and_then(|i| i.parent);
            self.items.iter_mut().filter(|i| i.parent == Some(*id)).for_each(|i| i.parent = up);
            self.items.retain(|i| i.id != *id);
        }
        self.sel.retain(|s| self.items.iter().any(|i| i.id == *s));
        let have: Vec<u32> = self.items.iter().map(|i| i.id).collect();
        self.items.iter_mut().for_each(|i| i.cons.retain(|c| have.contains(&c.to)));
        for i in &mut self.items {
            if let What::Grains(g) = &mut i.what {
                g.of = g.of.filter(|o| have.contains(o));
                g.sim = g.sim.filter(|o| have.contains(o));
            }
            i.feed = i.feed.take().filter(|f| have.contains(&f.from));
        }
    }
}

/// Undo: every step stores the whole document, which is cheap because meshes are shared.
pub struct History<T: Clone> {
    pub undo: Vec<(String, T)>,
    pub redo: Vec<(String, T)>,
}
impl<T: Clone> Default for History<T> {
    fn default() -> Self {
        History { undo: vec![], redo: vec![] }
    }
}
impl<T: Clone> History<T> {
    pub fn push(&mut self, name: &str, now: T) {
        self.undo.push((name.into(), now));
        self.redo.clear();
        if self.undo.len() > 400 {
            self.undo.remove(0);
        }
    }
    pub fn back(&mut self, now: T) -> Option<(String, T)> {
        let (n, s) = self.undo.pop()?;
        self.redo.push((n.clone(), now));
        Some((n, s))
    }
    pub fn forward(&mut self, now: T) -> Option<(String, T)> {
        let (n, s) = self.redo.pop()?;
        self.undo.push((n.clone(), now));
        Some((n, s))
    }
}

/// Pictures are stored as PNG written in letters.
mod dots {
    use super::*;
    use serde::{Deserializer, Serializer, de::Error};
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    pub fn serialize<S: Serializer>(px: &Arc<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        // The shape is not known here, so the dots go in as one long row of a square-ish sheet.
        let n = px.len() / 4;
        let w = (n as f64).sqrt().ceil().max(1.0) as usize;
        let mut full = px.to_vec();
        full.resize(w * n.div_ceil(w).max(1) * 4, 0);
        let png = crate::io::png_bytes(w, full.len() / 4 / w, &full).map_err(serde::ser::Error::custom)?;
        let mut o = String::with_capacity(png.len() * 4 / 3 + 4);
        for c in png.chunks(3) {
            let v = (c[0] as u32) << 16 | (c.get(1).copied().unwrap_or(0) as u32) << 8 | c.get(2).copied().unwrap_or(0) as u32;
            (0..=c.len()).for_each(|i| o.push(ABC[(v >> (18 - 6 * i) & 63) as usize] as char));
        }
        (px.len(), o).serialize(s)
    }
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Arc<Vec<u8>>, D::Error> {
        let (n, t) = <(usize, String)>::deserialize(d)?;
        let v: Vec<u32> = t.bytes().filter_map(|b| ABC.iter().position(|a| *a == b)).map(|p| p as u32).collect();
        let mut png = vec![];
        for c in v.chunks(4) {
            let x = (0..4).fold(0, |a, i| a << 6 | c.get(i).copied().unwrap_or(0));
            (1..c.len()).for_each(|i| png.push((x >> (24 - 8 * i)) as u8));
        }
        let (_, _, mut px) = crate::io::read_png(&png).map_err(D::Error::custom)?;
        // The sheet is padded to whole rows, so the declared length only ever cuts it short.
        if n > px.len() {
            return Err(D::Error::custom("the picture data is damaged"));
        }
        px.truncate(n);
        Ok(px.into())
    }
}

/// Compact form of a mesh inside a saved scene.
mod spots {
    use super::*;
    use serde::{Deserializer, Serializer};
    pub fn serialize<S: Serializer>(l: &Arc<Vec<Mat4>>, s: S) -> Result<S::Ok, S::Error> {
        l.as_ref().serialize(s)
    }
    pub fn deserialize<'a, D: Deserializer<'a>>(d: D) -> Result<Arc<Vec<Mat4>>, D::Error> {
        Vec::deserialize(d).map(Arc::new)
    }
}
/// How many places of a replicator fit the polygon limit when its source has this many polygons.
pub fn places_kept(places: usize, polys: usize) -> usize {
    places.min(crate::dup::LIMIT / polys.max(1))
}
/// Room for one more weight map of `n` points: the kept maps stay within a fixed number of values, and names are not repeated.
pub fn room_for_map(maps: &[VMap], name: &str, n: usize) -> bool {
    const WEIGHT_VALUES: usize = 1 << 26;
    (maps.len() + 1) * n <= WEIGHT_VALUES && !maps.iter().any(|k| k.name == name)
}
/// A mesh repeated at many places. The last result of every list of places is kept until something changes.
pub fn spread(m: &Arc<Mesh>, at: &Arc<Vec<Mat4>>) -> Arc<Mesh> {
    type Kept = (Arc<Mesh>, Arc<Vec<Mat4>>, Arc<Mesh>);
    static KEPT: std::sync::Mutex<Vec<Kept>> = std::sync::Mutex::new(vec![]);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = kept.iter().find(|k| Arc::ptr_eq(&k.0, m) && Arc::ptr_eq(&k.1, at)) {
        return k.2.clone();
    }
    let mut src = (**m).clone();
    src.clear_sel();
    let mut o = Mesh::default();
    for t in at.iter().take(places_kept(at.len(), m.polys.len())) {
        let mut c = src.clone();
        c.pos.iter_mut().for_each(|p| *p = t.transform_point3(*p));
        if t.determinant() < 0.0 {
            c.polys.iter_mut().for_each(|p| p.v.reverse());
        }
        o.append(&c);
    }
    let o = Arc::new(o);
    // Places nobody uses any more go, and so does the result for the mesh as it was.
    kept.retain(|k| Arc::strong_count(&k.1) > 1 && !Arc::ptr_eq(&k.1, at));
    kept.push((m.clone(), at.clone(), o.clone()));
    o
}

mod mesh_io {
    use super::*;
    use serde::{Deserializer, Serializer, de::Error};
    #[derive(Serialize, Deserialize)]
    struct Saved {
        points: Vec<[f32; 3]>,
        /// Corner count, material, flags (1 subdivision, 2 hidden), corners...
        polygons: Vec<u32>,
        creases: Vec<(u32, u32, f32)>,
        /// Two numbers per corner of every polygon with flag 4.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        uv: Vec<f32>,
        /// (part, selection set bits) per polygon, when any is set.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        parts: Vec<(u16, u32)>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        curves: Vec<Curve>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        maps: Vec<VMap>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sets: Vec<SelSet>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        names: Vec<String>,
    }
    pub fn serialize<S: Serializer>(m: &Arc<Mesh>, s: S) -> Result<S::Ok, S::Error> {
        let mut polygons = vec![];
        let mut uv = vec![];
        for p in &m.polys {
            let t = p.uvs();
            polygons.extend([p.v.len() as u32, p.mat as u32, p.subd as u32 | (p.hidden as u32) << 1 | (t.is_some() as u32) << 2]);
            polygons.extend(&p.v);
            uv.extend(t.into_iter().flatten().flat_map(|t| [t.x, t.y]));
        }
        let mut parts: Vec<(u16, u32)> = m.polys.iter().map(|p| (p.part, p.tag)).collect();
        if parts.iter().all(|p| *p == (0, 0)) {
            parts.clear();
        }
        let n = m.pos.len();
        let maps = m.maps.iter().map(|k| VMap { name: k.name.clone(), val: (0..n).map(|i| k.val.get(i).copied().filter(|x| x.is_finite()).unwrap_or(0.0)).collect() }).collect();
        let mut creases: Vec<(u32, u32, f32)> = m.crease.iter().map(|(e, w)| (e.0, e.1, *w)).collect();
        creases.sort_by_key(|c| (c.0, c.1));
        Saved { points: m.pos.iter().map(|p| p.to_array()).collect(), polygons, creases, uv, parts, curves: m.curves.clone(), maps, sets: m.sets.clone(), names: m.parts.clone() }.serialize(s)
    }
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Arc<Mesh>, D::Error> {
        let s = Saved::deserialize(d)?;
        let bad = || D::Error::custom("the mesh data is damaged");
        let mut m = Mesh { pos: s.points.iter().map(|p| Vec3::from(*p)).collect(), ..Default::default() };
        let n = m.pos.len() as u32;
        let mut i = 0;
        let mut t = s.uv.as_chunks::<2>().0.iter().map(|t| glam::Vec2::from(*t));
        while i < s.polygons.len() {
            let h = s.polygons.get(i..i + 3).ok_or_else(bad)?;
            let v = s.polygons.get(i + 3..i + 3 + h[0] as usize).ok_or_else(bad)?.to_vec();
            if v.iter().any(|v| *v >= n) {
                return Err(bad());
            }
            let mut p = Poly { v, mat: h[1] as u16, subd: h[2] & 1 > 0, hidden: h[2] & 2 > 0, ..Default::default() };
            if h[2] & 4 > 0 {
                let l: Vec<glam::Vec2> = t.by_ref().take(p.v.len()).collect();
                p.set_uvs(&l);
            }
            m.polys.push(p);
            i += 3 + h[0] as usize;
        }
        m.crease = s.creases.into_iter().filter(|c| c.0 < n && c.1 < n).map(|c| (ek(c.0, c.1), c.2)).collect();
        for (p, k) in m.polys.iter_mut().zip(s.parts) {
            (p.part, p.tag) = k;
        }
        m.curves = s.curves.into_iter().filter(|c| c.v.len() > 1 && c.v.iter().all(|v| *v < n)).collect();
        for k in s.maps {
            if room_for_map(&m.maps, &k.name, n as usize) {
                m.maps.push(k);
            }
        }
        m.parts = s.names;
        m.maps.iter_mut().for_each(|k| k.val.resize(n as usize, 0.0));
        m.sets = s.sets.into_iter().filter(|c| c.v.iter().all(|v| *v < n) && c.bit < 32).collect();
        Ok(Arc::new(m))
    }
}
