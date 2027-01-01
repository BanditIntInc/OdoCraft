//! Hair and fur: the settings of a fur layer, how hairs grow from a surface, how they follow the
//! curves that guide them, and the tools that make and change such guides.
//!
//! Names and starting values come from the original. How exactly a hair
//! bends, kinks and curls is worked out here; those formulas are estimates.
use crate::curve;
use crate::disp::Disp;
use crate::mesh::*;
use crate::scene::{Item, Scene, What};
use crate::shade::{self, Recipe, Spot};
use crate::tools::*;
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};

// ---------------------------------------------------------------- settings by name

/// Settings as they are saved: a number for every name. Names follow the file format of the original.
pub type Saved = BTreeMap<String, f32>;
pub fn saved(p: &Params) -> Saved {
    p.0.iter().map(|a| (a.key.to_string(), p.f(a.key) + if let Val::B(true) = a.val { 1.0 } else { 0.0 } + if let Val::C(c) = a.val { c as f32 } else { 0.0 })).collect()
}
pub fn load(p: &mut Params, s: &Saved) {
    s.iter().for_each(|(k, v)| p.set(k, *v));
}
/// A colour is kept as three numbers.
pub fn color(k: [&'static str; 3], l: &'static str, c: [f32; 3]) -> Vec<Attr> {
    (0..3).map(|i| num(k[i], if i == 0 { l } else { "" }, c[i], 0.0, 1000.0)).collect()
}
pub fn part(key: &'static str, label: &'static str, v: f32, max: f32) -> Attr {
    Attr { min: 0.0, max, ..pct(key, label, v) }
}

/// The layer that makes hair grow.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(from = "FurFile", into = "FurFile")]
pub struct Fur {
    pub p: Params,
    /// Weight maps that make the hair shorter and thinner.
    pub length_map: String,
    pub density_map: String,
}
#[derive(Serialize, Deserialize)]
struct FurFile {
    #[serde(default)]
    set: Saved,
    #[serde(default)]
    length_map: String,
    #[serde(default)]
    density_map: String,
}
impl From<FurFile> for Fur {
    fn from(f: FurFile) -> Fur {
        let mut o = Fur { length_map: f.length_map, density_map: f.density_map, ..Fur::default() };
        load(&mut o.p, &f.set);
        o
    }
}
impl From<Fur> for FurFile {
    fn from(f: Fur) -> FurFile {
        FurFile { set: saved(&f.p), length_map: f.length_map, density_map: f.density_map }
    }
}
pub const GUIDES: &[&str] = &["None", "Clump", "Direction", "Direction + Length", "Shape", "Range"];
pub const GUIDE_WORDS: [&str; 6] = ["none", "clump", "normal", "dirlen", "shape", "range"];
impl Default for Fur {
    fn default() -> Fur {
        let more = |a: Attr, min: f32, max: f32| Attr { min, max, ..a };
        let mut v = vec![
            more(dist("dist", "Spacing", 0.005), 1e-5, 1e3),
            dmin("length", "Length", 0.05, 0.0),
            pick("widthMode", "Width Sizing Mode", 0, &["Relative", "Absolute"]),
            part("width", "Relative Width", 0.5, 100.0),
            dmin("widthAbs", "Absolute Width", 0.0025, 0.0),
            part("taper", "Taper", 1.0, 1.0),
            part("flex", "Flex", 0.5, 10.0),
            part("rootBend", "Root Bend", 0.0, 2.0),
            pick("bendDirection", "Bend Direction", 0, &["Down", "Normal"]),
            part("growthJitter", "Growth Jitter", 0.25, 1.0),
            part("posJitter", "Position Jitter", 0.5, 1.0),
            part("nrmJitter", "Direction Jitter", 0.25, 10.0),
            part("sclJitter", "Size Jitter", 0.5, 1.0),
            dist("yOffset", "Offset", 0.0),
            pick("type", "Type", 1, &["Strips", "Cylinders"]),
            int("maxSegment", "Max Segments", 8, 1, 64),
            part("density", "Density", 1.0, 100.0),
            part("display", "Display Density", 0.1, 1.0),
            more(ang("stripRot", "Strip Random Rotation", 0.0), 0.0, 360.0),
            yes("furOnly", "Remove Base Surface", false),
            int("seed", "Random Seed", 1234, 0, 1_000_000),
        ];
        v.extend([
            pick("guides", "Guides", 0, GUIDES),
            dmin("guideRange", "Guide Range", 0.1, 0.0),
            part("guideLength", "Guide Length", 1.0, 100.0),
            part("guideBlend", "Guide Blend Amount", 0.0, 1.0),
            more(ang("angle", "Guide Blend Angle", 45.0), 0.0, 180.0),
            part("clumps", "Clumps", 0.0, 1.0),
            dmin("clumpSize", "Clump Range", 0.05, 1e-5),
            pick("curlMode", "Curl Type", 0, &["Curls", "Waves"]),
            num("curls", "Curls", 0.0, 0.0, 200.0),
            part("curlRad", "Curl Radius", 1.0, 100.0),
        ]);
        v.extend([
            part("kinkAmp", "Kink Root Amplitude", 0.0, 100.0),
            part("kinkAmpTip", "Kink Tip Amplitude", 0.0, 100.0),
            part("kinkScl", "Kink Scale", 1.0, 1000.0),
            part("kinkYScl", "Kink Length Scale", 1.0, 1000.0),
            part("kinkOff", "Kink Offset", 0.0, 1000.0),
            part("frizAmp", "Frizz Root Amplitude", 0.0, 100.0),
            part("frizAmpTip", "Frizz Tip Amplitude", 0.0, 100.0),
            part("frizScl", "Frizz Scale", 1.0, 1000.0),
            part("frizOff", "Frizz Offset", 0.0, 1000.0),
            part("strays", "Strays", 0.01, 1.0),
            part("straysAmp", "Strays Strength", 1.0, 100.0),
            yes("glColorOverride", "GL Color Override", false),
        ]);
        v.extend(color(["glColor.R", "glColor.G", "glColor.B"], "GL Color", [0.8; 3]));
        Fur { p: Params(v), length_map: String::new(), density_map: String::new() }
    }
}
/// The form of the layer: titles, and the settings below each.
pub const SHEET: [(&str, &[&str]); 5] = [
    ("Fur", &["dist", "length", "widthMode", "width", "widthAbs", "taper", "-", "flex", "rootBend", "bendDirection", "-", "growthJitter", "posJitter", "nrmJitter", "sclJitter", "yOffset", "seed"]),
    ("Geometry", &["type", "maxSegment", "density", "display", "stripRot", "furOnly"]),
    ("Guides and Clumps", &["guides", "guideRange", "guideLength", "guideBlend", "angle", "-", "clumps", "clumpSize", "-", "curlMode", "curls", "curlRad"]),
    ("Kink and Frizz", &["kinkAmp", "kinkAmpTip", "kinkScl", "kinkYScl", "kinkOff", "-", "frizAmp", "frizAmpTip", "frizScl", "frizOff", "-", "strays", "straysAmp"]),
    ("GL", &["glColorOverride", "glColor.R"]),
];
pub const PRESETS: [&str; 4] = ["Grass", "Short Fur", "Long Hairs", "Feathers"];
impl Fur {
    /// Ready-made settings. The names are those of the original, the numbers are our own.
    pub fn preset(k: usize) -> Fur {
        let mut f = Fur::default();
        let l: &[(&str, f32)] = match k {
            0 => &[("dist", 0.012), ("length", 0.09), ("type", 0.0), ("width", 0.45), ("flex", 0.6), ("growthJitter", 0.5), ("nrmJitter", 0.45), ("stripRot", 180.0), ("maxSegment", 5.0)],
            1 => &[("dist", 0.004), ("length", 0.022), ("width", 0.4), ("flex", 0.5), ("rootBend", 0.35), ("nrmJitter", 0.2), ("clumps", 0.35), ("clumpSize", 0.03), ("maxSegment", 5.0)],
            2 => &[("dist", 0.005), ("length", 0.35), ("width", 0.3), ("flex", 1.6), ("nrmJitter", 0.2), ("clumps", 0.5), ("clumpSize", 0.05), ("frizAmpTip", 0.25), ("maxSegment", 16.0), ("guides", 3.0)],
            _ => &[("dist", 0.05), ("length", 0.12), ("type", 0.0), ("width", 0.9), ("flex", 0.3), ("rootBend", 0.7), ("nrmJitter", 0.1), ("taper", 0.6), ("maxSegment", 6.0)],
        };
        l.iter().for_each(|(k, v)| f.p.set(k, *v));
        f
    }
}

// ---------------------------------------------------------------- growing

/// Even random numbers from a few whole ones.
pub fn chance(a: u32, b: u32, c: u32) -> f32 {
    let mut h = a.wrapping_mul(0x8da6_b343) ^ b.wrapping_mul(0xd816_3841) ^ c.wrapping_mul(0xcb1a_b31f);
    for k in [0x7feb_352du32, 0x846c_a68b] {
        h ^= h >> 15;
        h = h.wrapping_mul(k);
    }
    ((h ^ h >> 16) >> 8) as f32 / 16_777_216.0
}

pub struct Hair {
    pub pts: Vec<Vec3>,
    /// Half the width at the root.
    pub thick: f32,
    /// Across the strip.
    pub side: Vec3,
    /// The surface at the root.
    pub n: Vec3,
    pub uv: Vec2,
    pub poly: u32,
    pub item_at: Vec3,
}
impl Hair {
    /// Half the width at a share of the length.
    pub fn wide(&self, t: f32, taper: f32) -> f32 {
        self.thick * (1.0 - taper * t)
    }
}
/// A curve that hairs follow, cut into even parts.
struct Guide {
    pts: Vec<Vec3>,
    n: Vec3,
}

/// The value that marks a guide's points: its colour, and below zero when it is hidden.
pub const LOOK: &str = "Guide Look";
pub fn pack(c: [f32; 3]) -> f32 {
    let q = c.map(|x| (x.clamp(0.0, 1.0) * 255.0).round());
    1.0 + q[0] * 65536.0 + q[1] * 256.0 + q[2]
}
pub fn unpack(v: f32) -> Option<[f32; 3]> {
    let k = v.abs() as u32;
    (k > 1).then(|| [(k - 1) >> 16 & 255, (k - 1) >> 8 & 255, (k - 1) & 255].map(|x| x as f32 / 255.0))
}
/// Colour and visibility of a curve in the view.
pub fn look(m: &Mesh, c: &Curve) -> (Option<[f32; 3]>, bool) {
    let v = m.map(LOOK).and_then(|k| k.val.get(*c.v.first()? as usize)).copied().unwrap_or(0.0);
    (unpack(v), v < 0.0)
}
/// Open curves are guides when they begin on the surface.
pub fn is_guide(c: &Curve) -> bool {
    !c.closed && c.v.len() > 1
}

fn guides(m: &Mesh, d: &Disp, parts: usize) -> Vec<Guide> {
    let near = m.bounds_all().map(|(a, b)| (b - a).length() * 0.02).unwrap_or(0.0).max(1e-4);
    let l: Vec<&Curve> = m.curves.iter().filter(|c| is_guide(c)).collect();
    if l.is_empty() || d.tris.is_empty() {
        return vec![];
    }
    l.into_iter()
        .filter_map(|c| {
            let p = curve::even(&curve::sample(m, c, 8), parts + 1);
            let (_, t, _) = d.bvh().closest(p[0], near)?;
            Some(Guide { n: d.nrm[t as usize].iter().sum::<Vec3>().normalize_or(Vec3::Y), pts: p })
        })
        .collect()
}

/// What the textures say at the root of a hair.
fn asked(r: &Recipe, s: &Spot, pics: &[crate::scene::Picture]) -> Option<shade::Surf> {
    (r.fur.contains(&true)).then(|| r.at(s, pics))
}

pub struct Grow<'a> {
    pub m: &'a Mesh,
    pub d: &'a Disp,
    pub fur: &'a Fur,
    /// The recipe of every polygon that carries this fur.
    pub on: &'a [Option<u16>],
    pub recipes: &'a [Recipe],
    pub pics: &'a [crate::scene::Picture],
    pub world: Mat4,
    /// Share of the hairs to make.
    pub share: f32,
    pub most: usize,
}
impl Grow<'_> {
    /// All hairs of one layer, in the space of the item.
    pub fn hairs(&self) -> Vec<Hair> {
        let (m, d, p) = (self.m, self.d, &self.fur.p);
        let f = |k: &str| p.f(k);
        let gap = f("dist").max(1e-5);
        let rate = f("density") * self.share / (gap * gap);
        let area: Vec<f32> = (0..d.tris.len())
            .map(|i| {
                if self.on[d.poly[i] as usize].is_none() {
                    return 0.0;
                }
                let t = d.tris[i].map(|v| d.pos[v as usize]);
                (t[1] - t[0]).cross(t[2] - t[0]).length() * 0.5
            })
            .collect();
        let all: f32 = area.iter().sum::<f32>() * rate;
        if all <= 0.0 || !all.is_finite() {
            return vec![];
        }
        // Too many hairs become fewer and thicker ones, so that the coat stays as full as it was.
        let keep = (self.most as f32 / all).min(1.0);
        let stout = if self.share < 1.0 { 1.0 } else { keep.powf(-0.5).min(4.0) };
        let rate = rate * keep;
        let seed = p.i("seed") as u32;
        let segs = p.u("maxSegment").max(1);
        let mode = p.u("guides");
        let lead = if mode > 0 { guides(m, d, segs) } else { vec![] };
        let down = (Mat3::from_mat4(self.world).inverse() * -Vec3::Y).normalize_or(-Vec3::Y);
        let maps = [&self.fur.length_map, &self.fur.density_map].map(|n| if n.is_empty() { None } else { m.map(n).map(|k| &k.val) });
        let cage: Map<u32, u32> = if maps.iter().any(|m| m.is_some()) { d.vert.iter().enumerate().map(|(i, v)| (*v, i as u32)).collect() } else { Map::default() };
        let pinned = |k: usize, v: u32, poly: u32, q: Vec3| -> f32 {
            let Some(l) = maps[k] else { return 1.0 };
            let far = |v: &u32| m.pos[*v as usize].distance_squared(q);
            cage.get(&v).copied().or_else(|| m.polys[poly as usize].v.iter().copied().min_by(|a, b| far(a).total_cmp(&far(b)))).and_then(|v| l.get(v as usize)).copied().unwrap_or(0.0)
        };
        let width = if p.u("widthMode") == 1 { f("widthAbs") } else { f("width") * gap } * 0.5 * stout;
        let (length, grow, jit, size) = (f("length"), f("growthJitter"), f("nrmJitter"), f("sclJitter"));
        let (flex, root, off, place) = (f("flex"), f("rootBend"), f("yOffset"), f("posJitter"));
        let (range, longer, mix, apart) = (f("guideRange").max(1e-6), f("guideLength"), f("guideBlend"), f("angle").to_radians().cos());
        let (clump, clump_size, curls, curl_rad, wave) = (f("clumps"), f("clumpSize").max(1e-5), f("curls"), f("curlRad"), p.u("curlMode") == 1);
        let (strays, stray) = (f("strays"), f("straysAmp"));
        let kink = [f("kinkAmp"), f("kinkAmpTip"), f("kinkScl").max(1e-3), f("kinkYScl").max(1e-3), f("kinkOff")];
        let friz = [f("frizAmp"), f("frizAmpTip"), f("frizScl").max(1e-3), 1.0, f("frizOff")];
        let spin = f("stripRot").to_radians();
        let turn = Mat3::from_mat4(self.world).inverse().transpose();

        let one = |t: usize| -> Vec<Hair> {
            let want = area[t] * rate;
            let tk = t as u32 ^ seed.wrapping_mul(0x9e37_79b9);
            let n = (want + chance(tk, 1, 0)) as usize;
            if n == 0 {
                return vec![];
            }
            let (q, nr) = (d.tris[t].map(|v| d.pos[v as usize]), d.nrm[t]);
            let uv = d.uv.get(t).copied().unwrap_or([Vec2::NAN; 3]);
            let poly = d.poly[t];
            let recipe = &self.recipes[self.on[poly as usize].unwrap() as usize];
            // The way the texture runs across this triangle.
            let (e1, e2, d1, d2) = (q[1] - q[0], q[2] - q[0], uv[1] - uv[0], uv[2] - uv[0]);
            let along = ((e1 * d2.y - e2 * d1.y) * d1.perp_dot(d2).signum()).normalize_or_zero();
            let start = [chance(tk, 2, 0), chance(tk, 3, 0)];
            let mut out = Vec::with_capacity(n);
            for i in 0..n as u32 {
                let r = |k: u32| chance(tk, i.wrapping_add(1), k + 10);
                // Evenly spread places, shaken by the jitter.
                let shake = place * 1.6 / (n as f32).sqrt();
                let mut a = (start[0] + (i as f32 * 0.754_877_7) + (r(0) - 0.5) * shake).rem_euclid(1.0);
                let mut b = (start[1] + (i as f32 * 0.569_840_3) + (r(1) - 0.5) * shake).rem_euclid(1.0);
                if a + b > 1.0 {
                    (a, b) = (1.0 - a, 1.0 - b);
                }
                let w = [1.0 - a - b, a, b];
                let at = q[0] * w[0] + q[1] * w[1] + q[2] * w[2];
                let nn = (nr[0] * w[0] + nr[1] * w[1] + nr[2] * w[2]).normalize_or(Vec3::Y);
                let u = uv[0] * w[0] + uv[1] * w[1] + uv[2] * w[2];
                let soft = |k: usize| (0..3).map(|c| pinned(k, d.tris[t][c], poly, q[c]) * w[c]).sum::<f32>();
                let spot = Spot { world: self.world.transform_point3(at), local: at, n: nn, up: (turn * nn).normalize_or_zero().y, uv: u, cos: 1.0, dist: 0.0 };
                let tex = asked(recipe, &spot, self.pics);
                let thin = tex.as_ref().map_or(1.0, |s| s.0[shade::FD]) * if maps[1].is_some() { soft(1) } else { 1.0 };
                if r(2) >= thin {
                    continue;
                }
                let long = length * (1.0 - grow * r(3)) * tex.as_ref().map_or(1.0, |s| s.0[shade::FL].max(0.0)) * if maps[0].is_some() { soft(0).max(0.0) } else { 1.0 };
                if long <= 1e-7 {
                    continue;
                }
                // ---- the way it leaves the surface
                let (x, y) = if along == Vec3::ZERO { nn.any_orthonormal_pair() } else { let x = along.reject_from_normalized(nn).normalize_or(nn.any_orthonormal_vector()); (x, nn.cross(x)) };
                let astray = r(4) < strays;
                let wild = jit * r(5).sqrt() * if astray { 1.0 + 2.0 * stray } else { 1.0 };
                let (s, c) = (r(6) * TAU).sin_cos();
                let mut dir = nn;
                let mut long = long;
                if let Some(t) = &tex {
                    let wv = |k: usize| t.v3(k) * 2.0 - 1.0;
                    if recipe.fur[2] {
                        let v = wv(shade::FT);
                        dir = (x * v.x + y * v.y + nn * v.z.max(0.02)).normalize_or(nn);
                    }
                    if recipe.fur[3] {
                        let v = wv(shade::FV);
                        dir = (x * v.x + y * v.y + nn * v.z.max(0.02)).normalize_or(nn);
                        long *= v.length().min(1.0);
                    }
                }
                dir = (dir + (x * c + y * s) * wild).normalize_or(nn);
                let fallen = if p.u("bendDirection") == 0 { down } else { dir.reject_from_normalized(nn).normalize_or(x) };
                if root > 0.0 {
                    let to = fallen.reject_from_normalized(nn).normalize_or(x);
                    dir = (dir * (root * PI * 0.5).cos().max(0.0) + to * (root * PI * 0.5).sin() + nn * 0.02).normalize_or(nn);
                }
                let base = at + nn * off;
                let step = long / segs as f32;
                let mut pts = Vec::with_capacity(segs + 1);
                pts.push(base);
                // ---- the nearest guides
                let mut near: Vec<(f32, &Guide)> = vec![];
                if !astray || stray <= 0.0 {
                    for g in &lead {
                        let l = g.pts[0].distance(at);
                        if l < range {
                            let k = near.partition_point(|n| n.0 < l);
                            if k < 3 {
                                near.insert(k, (l, g));
                                near.truncate(3);
                            }
                        }
                    }
                }
                // Guides that run another way only mix in as far as the blend allows.
                let way = |g: &Guide| (*g.pts.last().unwrap() - g.pts[0]).normalize_or(g.n);
                let sum: f32 = near.iter().map(|n| n.0).sum();
                let mut mixed: Vec<(f32, &Guide, Quat)> = near
                    .iter()
                    .enumerate()
                    .map(|(k, (l, g))| {
                        let w = if near.len() < 2 || sum <= 0.0 { 1.0 } else { 1.0 - l / sum };
                        let fits = k == 0 || way(near[0].1).dot(way(g)) >= apart;
                        (if fits { w } else { w * mix }, *g, Quat::from_rotation_arc(g.n, nn))
                    })
                    .collect();
                let whole: f32 = mixed.iter().map(|m| m.0).sum::<f32>().max(1e-9);
                mixed.iter_mut().for_each(|m| m.0 /= whole);
                let led = mode > 1 && !mixed.is_empty();
                let hold = if mode == 5 { 1.0 - near.first().map_or(1.0, |n| n.0 / range) } else { 1.0 };
                for k in 0..segs {
                    let share = (k as f32 + 0.5) / segs as f32;
                    let free = (dir + fallen.lerp(down, 0.5).normalize_or(down) * flex * share * 1.5).normalize_or(dir) * step;
                    let v = if led {
                        let to: Vec3 = mixed.iter().map(|(w, g, q)| (if mode == 4 { Quat::IDENTITY } else { *q }) * (g.pts[k + 1] - g.pts[k]) * *w).sum();
                        let like = mixed.iter().map(|(w, g, _)| g.pts[k].distance(g.pts[k + 1]) * w).sum::<f32>() * longer * (long / length.max(1e-9));
                        let size = if mode == 2 || mode == 5 { step } else { like };
                        let lean = (x * c + y * s) * wild * 0.25;
                        free.lerp((to.normalize_or(dir) + lean).normalize_or(dir) * size, hold)
                    } else {
                        free
                    };
                    let last = *pts.last().unwrap();
                    pts.push(last + v);
                }
                // ---- tufts
                if clump > 0.0 && !astray {
                    let near_guide = if mode == 1 { near.first().map(|n| n.1) } else { None };
                    let middle = near_guide.map(|g| g.pts[0]).unwrap_or_else(|| tuft(at, clump_size, seed));
                    let gap = (middle - at).reject_from_normalized(nn);
                    let fits = if near_guide.is_some() { 1.0 } else { (1.0 - gap.length() / clump_size * 0.5).clamp(0.0, 1.0) };
                    for (k, q) in pts.iter_mut().enumerate().skip(1) {
                        let t = k as f32 / segs as f32;
                        let pull = clump * fits * (1.0 - (1.0 - t) * (1.0 - t));
                        *q = match near_guide {
                            Some(g) => q.lerp(g.pts[k], pull),
                            None => *q + gap * pull,
                        };
                    }
                }
                // ---- curls, kinks and frizz move the points across the hair
                let (cx, cy) = dir.any_orthonormal_pair();
                let phase = r(7) * if clump > 0.0 { 0.6 } else { TAU };
                let noise = |t: f32, k: f32| {
                    let q = Vec3::new(at.x, at.y, at.z) / (gap * 8.0 * k);
                    (shade::hills(q + Vec3::Y * t), shade::hills(q + Vec3::new(37.2, t, 11.7)))
                };
                if curls > 0.0 || kink[0].max(kink[1]) > 0.0 || friz[0].max(friz[1]) > 0.0 {
                    let radius = curl_rad * (long / curls.max(1.0) * 0.25).min(long * 0.12);
                    for (k, q) in pts.iter_mut().enumerate().skip(1) {
                        let t = k as f32 / segs as f32;
                        let mut o = Vec2::ZERO;
                        if curls > 0.0 {
                            let a = t * curls * TAU + phase;
                            let first = Vec2::new(phase.cos(), phase.sin());
                            let e = (Vec2::new(a.cos(), if wave { first.y } else { a.sin() }) - first) * radius;
                            o += e * (t * 3.0).min(1.0);
                        }
                        let amp = |v: &[f32; 5]| (v[0] + (v[1] - v[0]) * t) * long * 0.2 * (t * 4.0).min(1.0);
                        if kink[0].max(kink[1]) > 0.0 {
                            let (a, b) = noise(t * 3.0 / kink[3] + kink[4], kink[2]);
                            o += Vec2::new(a, b) * amp(&kink);
                        }
                        if friz[0].max(friz[1]) > 0.0 {
                            let (a, b) = (shade::hills(Vec3::new(r(8) * 97.0, t * 12.0 / friz[2] + friz[4], 3.3)), shade::hills(Vec3::new(r(9) * 97.0, t * 12.0 / friz[2] + friz[4], 8.1)));
                            o += Vec2::new(a, b) * amp(&friz);
                        }
                        *q += cx * o.x + cy * o.y;
                    }
                }
                let tip = (pts[segs] - base).normalize_or(nn);
                let side = tip.cross(nn).normalize_or(x);
                let side = Quat::from_axis_angle(tip, (r(11) - 0.5) * spin) * side;
                out.push(Hair { thick: width * (1.0 - size * r(12)), pts, side, n: nn, uv: u, poly, item_at: at });
            }
            out
        };
        let l: Vec<Vec<Hair>> = (0..d.tris.len()).into_par_iter().filter(|t| area[*t] > 0.0).map(one).collect();
        l.into_iter().flatten().collect()
    }
}
/// The middle of the tuft a place belongs to.
fn tuft(p: Vec3, size: f32, seed: u32) -> Vec3 {
    let c = (p / size).floor().as_ivec3();
    let mut best = (f32::MAX, p);
    for k in 0..27 {
        let i = c + glam::IVec3::new(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1);
        let r = |n: u32| chance(i.x as u32 ^ seed, i.y as u32, (i.z as u32).wrapping_mul(7) ^ n << 28);
        let q = (i.as_vec3() + Vec3::new(r(1), r(2), r(3))) * size;
        let l = q.distance_squared(p);
        if l < best.0 {
            best = (l, q);
        }
    }
    best.1
}

/// Which fur layers the polygons of a mesh carry: (layer, recipe of each polygon).
pub fn coats(s: &Scene, book: &mut shade::Book, item: u32, m: &Mesh) -> Vec<(u32, Vec<Option<u16>>)> {
    let mut out: Vec<(u32, Vec<Option<u16>>)> = vec![];
    if !s.layers.iter().any(|l| matches!(l.kind, shade::Kind::Fur(_))) {
        return out;
    }
    for p in 0..m.polys.len() {
        let Some(id) = book.fur(item, m, p) else { continue };
        let r = book.find(item, m, p);
        let k = out.iter().position(|o| o.0 == id).unwrap_or_else(|| {
            out.push((id, vec![None; m.polys.len()]));
            out.len() - 1
        });
        out[k].1[p] = Some(r);
    }
    out
}

/// Triangles of a hair with their directions: a flat strip, or a tube with three sides.
pub fn solid(h: &Hair, tube: bool, taper: f32, mut put: impl FnMut([Vec3; 3], [Vec3; 3])) {
    // Parts that run straight on need no cut between them.
    let all = h.pts.len() - 1;
    let way = |a: usize, b: usize| (h.pts[b] - h.pts[a]).normalize_or(h.n);
    let mut cuts = vec![0];
    for k in 1..all {
        if way(*cuts.last().unwrap(), k).dot(way(k, k + 1)) < 0.992 {
            cuts.push(k);
        }
    }
    cuts.push(all);
    let n = cuts.len() - 1;
    let sides = if tube { 3 } else { 1 };
    let ring = |k: usize| -> [(Vec3, Vec3); 3] {
        let d = way(cuts[k.saturating_sub(1)], cuts[(k + 1).min(n)]);
        let k = cuts[k];
        let x = h.side.reject_from_normalized(d).normalize_or(d.any_orthonormal_vector());
        let y = d.cross(x);
        let w = h.wide(k as f32 / all as f32, taper);
        if tube {
            [0.0f32, 2.094_395, 4.188_79].map(|a| {
                let o = x * a.cos() + y * a.sin();
                (h.pts[k] + o * w, o)
            })
        } else {
            // Strips look a little rounded.
            [(h.pts[k] - x * w, (y - x * 0.5).normalize_or(y)), (h.pts[k] + x * w, (y + x * 0.5).normalize_or(y)), (h.pts[k], y)]
        }
    };
    let mut a = ring(0);
    for k in 1..=n {
        let b = ring(k);
        for s in 0..sides {
            let t = if tube { (s + 1) % 3 } else { 1 };
            put([a[s].0, a[t].0, b[t].0], [a[s].1, a[t].1, b[t].1]);
            if taper < 1.0 || k < n {
                put([a[s].0, b[t].0, b[s].0], [a[s].1, b[t].1, b[s].1]);
            }
        }
        a = b;
    }
}

// ---------------------------------------------------------------- tools for guides

pub const MAKE_MODES: &[&str] = &["Normal", "View", "Gravity"];
pub const EDIT_MODES: &[&str] = &["Relax", "Straighten", "Bend", "Curls", "Waves"];
pub fn defaults(k: Kind) -> Vec<Attr> {
    match k {
        Kind::GuideMake => vec![
            pick("way", "Mode", 0, MAKE_MODES),
            int("segs", "Segments", 6, 1, 64),
            int("count", "Maximum Hairs", 120, 1, 2000),
            dmin("len", "Length", 0.1, 1e-5),
            part("mix", "Bend Amount", 0.3, 1.0),
            yes("collide", "Collide with Base Surface", true),
            dmin("by", "Collide Radius", 0.002, 0.0),
        ],
        Kind::GuideEdit => vec![
            pick("way", "Mode", 0, EDIT_MODES),
            int("iter", "Iterations", 4, 1, 200),
            part("strength", "Amplitude", 0.5, 4.0),
            dmin("width", "Radius", 0.01, 0.0),
            num("round", "Frequency", 3.0, 0.0, 100.0),
            part("mix", "Falloff", 1.0, 4.0),
            part("rand", "Bias", 0.5, 1.0),
        ],
        _ => vec![yes("align", "Align to Surface", true), ang("angle", "Rotation", 0.0), Attr { min: 0.01, max: 100.0, ..pct("size", "Size", 1.0) }],
    }
}
/// Guides with a selected point, or all of them.
pub fn chosen(m: &Mesh) -> Vec<usize> {
    let f = m.vert_flags(&m.sel_v);
    let all: Vec<usize> = (0..m.curves.len()).filter(|i| is_guide(&m.curves[*i])).collect();
    let l: Vec<usize> = all.iter().copied().filter(|i| m.curves[*i].v.iter().any(|v| f[*v as usize])).collect();
    if l.is_empty() { all.into_iter().filter(|i| !look(m, &m.curves[*i]).1).collect() } else { l }
}
/// Keeps every step of a guide as long as it was and the root where it is.
pub fn keep_steps(old: &[Vec3], new: &mut [Vec3]) {
    new[0] = old[0];
    for k in 1..old.len() {
        let l = old[k].distance(old[k - 1]);
        let d = (new[k] - new[k - 1]).normalize_or((old[k] - old[k - 1]).normalize_or(Vec3::Y));
        new[k] = new[k - 1] + d * l;
    }
}
/// Lifts points out of a surface. The root stays.
pub fn lift_out(d: &Disp, pts: &mut [Vec3], by: f32) {
    if d.tris.is_empty() {
        return;
    }
    for q in pts.iter_mut().skip(1) {
        if let Some((_, t, c)) = d.bvh().closest(*q, f32::INFINITY) {
            let n = d.nrm[t as usize].iter().sum::<Vec3>().normalize_or(Vec3::Y);
            let h = (*q - c).dot(n);
            // Only just below the surface: farther in is the other side of a thin body.
            if h < by {
                *q += n * (by - h);
            }
        }
    }
}
pub fn run(k: Kind, m: &mut Mesh, p: &Params, cx: &Cx) -> Result<(), String> {
    let d = Disp::build(m, 2, &[180.0; 64]);
    if d.tris.is_empty() {
        return Err("Guides need a mesh with polygons to stand on".into());
    }
    let gravity = (Mat3::from_mat4(cx.home).inverse() * -Vec3::Y).normalize_or(-Vec3::Y);
    if k == Kind::GuideMake {
        let on = m.poly_flags(&m.work_polys());
        let roots = spread(&d, |t| on[d.poly[t] as usize], p.u("count"));
        let (n, len, bend) = (p.u("segs"), p.f("len"), p.f("mix"));
        for (at, nn) in roots {
            let to = match p.u("way") {
                0 => nn,
                1 => cx.view.dir(),
                _ => gravity,
            };
            let mut pts = vec![at];
            for s in 0..n {
                let t = (s as f32 + 0.5) / n as f32;
                let d = (nn * (1.0 - bend * t) + to * bend * t * 2.0).normalize_or(nn);
                let last = *pts.last().unwrap();
                pts.push(last + d * len / n as f32);
            }
            if p.b("collide") {
                lift_out(&d, &mut pts, p.f("by"));
            }
            curve::add(m, &pts, Line::Curve, false);
        }
        return Ok(());
    }
    let l = chosen(m);
    if l.is_empty() {
        return Err("There are no guides yet. Make some with Create Guides".into());
    }
    for i in l {
        let v = m.curves[i].v.clone();
        let old: Vec<Vec3> = v.iter().map(|v| m.pos[*v as usize]).collect();
        let n = old.len();
        let mut new = old.clone();
        if k == Kind::GuideTack {
            let Some((_, t, c)) = d.bvh().closest(old[0], f32::INFINITY) else { continue };
            let up = d.nrm[t as usize].iter().sum::<Vec3>().normalize_or(Vec3::Y);
            let way = (old[1] - old[0]).normalize_or(up);
            let q = Quat::from_axis_angle(up, p.f("angle").to_radians()) * if p.b("align") { Quat::from_rotation_arc(way, up) } else { Quat::IDENTITY };
            new.iter_mut().zip(&old).for_each(|(n, o)| *n = c + q * (*o - old[0]) * p.f("size"));
        } else {
            let (amp, fall, freq, radius) = (p.f("strength"), p.f("mix"), p.f("round"), p.f("width"));
            let share = |k: usize| k as f32 / (n - 1) as f32;
            let w = |k: usize| share(k).powf(fall * 2.0 * (1.0 - p.f("rand")).max(0.01));
            let whole = (old[n - 1] - old[0]).normalize_or(Vec3::Y);
            let all: f32 = old.windows(2).map(|w| w[0].distance(w[1])).sum();
            let (x, y) = whole.any_orthonormal_pair();
            match p.u("way") {
                0 => {
                    for _ in 0..p.u("iter") {
                        let was = new.clone();
                        for k in 1..n - 1 {
                            new[k] = was[k].lerp((was[k - 1] + was[k + 1]) * 0.5, amp.min(1.0));
                        }
                    }
                    keep_steps(&old, &mut new);
                }
                1 => {
                    for k in 1..n {
                        let l: f32 = old[..=k].windows(2).map(|w| w[0].distance(w[1])).sum();
                        new[k] = old[k].lerp(old[0] + whole * l, amp.min(1.0));
                    }
                    keep_steps(&old, &mut new);
                }
                2 => {
                    for k in 1..n {
                        let d = (old[k] - old[k - 1]).normalize_or(whole);
                        new[k] = new[k - 1] + (d + gravity * amp * w(k) * 2.0).normalize_or(d);
                    }
                    keep_steps(&old, &mut new);
                }
                e => {
                    for k in 1..n {
                        let a = share(k) * freq * TAU;
                        let o = if e == 3 { x * (a.cos() - 1.0) + y * a.sin() } else { x * a.sin() };
                        new[k] = old[k] + o * radius * amp * 2.0 * w(k).min(1.0);
                    }
                    let _ = all;
                }
            }
        }
        for (v, q) in v.iter().zip(new) {
            m.pos[*v as usize] = q;
        }
    }
    Ok(())
}
/// Places spread evenly over the triangles that take part, with the direction there.
pub fn spread(d: &Disp, on: impl Fn(usize) -> bool, count: usize) -> Vec<(Vec3, Vec3)> {
    let mut sum = vec![];
    let mut all = 0.0;
    for t in 0..d.tris.len() {
        let q = d.tris[t].map(|v| d.pos[v as usize]);
        all += if on(t) { (q[1] - q[0]).cross(q[2] - q[0]).length() * 0.5 } else { 0.0 };
        sum.push(all);
    }
    if all <= 0.0 {
        return vec![];
    }
    let many = count * if count > 500 { 4 } else { 12 };
    let cand: Vec<(Vec3, Vec3)> = (0..many as u32)
        .map(|i| {
            let x = (i as f32 + chance(i, 7, 1)) / many as f32 * all;
            let t = sum.partition_point(|s| *s < x).min(sum.len() - 1);
            let (mut a, mut b) = (chance(i, 7, 2), chance(i, 7, 3));
            if a + b > 1.0 {
                (a, b) = (1.0 - a, 1.0 - b);
            }
            let (q, n) = (d.tris[t].map(|v| d.pos[v as usize]), d.nrm[t]);
            (q[0] * (1.0 - a - b) + q[1] * a + q[2] * b, (n[0] * (1.0 - a - b) + n[1] * a + n[2] * b).normalize_or(Vec3::Y))
        })
        .collect();
    // Always the place that is farthest from those taken so far.
    let mut far = vec![f32::MAX; cand.len()];
    let mut out: Vec<(Vec3, Vec3)> = Vec::with_capacity(count);
    let mut next = 0;
    while out.len() < count {
        let c = cand[next];
        out.push(c);
        let mut best = (-1.0, 0);
        for (k, f) in far.iter_mut().enumerate() {
            *f = f.min(cand[k].0.distance_squared(c.0));
            if *f > best.0 {
                best = (*f, k);
            }
        }
        if best.0 <= 0.0 {
            break;
        }
        next = best.1;
    }
    out
}

/// Does this item show a mesh that could carry hair?
pub fn hairy(s: &Scene, i: &Item) -> bool {
    matches!(i.what, What::Mesh(_) | What::Instance(_) | What::Replica(..)) && s.layers.iter().any(|l| l.on && matches!(l.kind, shade::Kind::Fur(_)))
}
