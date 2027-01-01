//! Makes finished pictures by following light paths through the scene.
use crate::bvh::Bvh;
use crate::disp::Disp;
use crate::scene::*;
use crate::shade::{self, *};
use glam::{Mat3, Mat4, Vec3};
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};

pub struct Eye {
    pub at: Mat4,
    pub cam: Camera,
    /// 0 plain, 1 all round, 2 all round for two eyes, 3 two eyes side by side
    pub wide: u8,
    /// Distance between the eyes in metres.
    pub apart: f32,
}

/// Most hairs of one coat in a finished picture; a closer coat is drawn with fewer, thicker ones.
const HAIRS: usize = 160_000;
/// Most triangles of all coats in a picture together, for hairs with many segments.
const COAT: usize = 4_000_000;

struct Stage {
    bvh: Bvh,
    tri: Vec<[Vec3; 3]>,
    nrm: Vec<[Vec3; 3]>,
    geo: Vec<Vec3>,
    /// Recipe of each triangle, and the item it belongs to.
    mat: Vec<u16>,
    of: Vec<u32>,
    recipes: Vec<Recipe>,
    /// From the world into each item.
    back: Vec<Mat4>,
    /// (light, position, shining direction)
    lights: Vec<(Light, Vec3, Vec3)>,
    env: Env,
    sky: Recipe,
    eps: f32,
    uv: Vec<[glam::Vec2; 3]>,
    images: Vec<Picture>,
    /// Every surface throws a full shadow.
    dense: bool,
}

/// Pictures being worked on. Each holds a whole scene in triangles, so only two may do so at a time: a finished picture and
/// the live one. The rest wait, and quit when they are not wanted any more.
static BUSY: Mutex<usize> = Mutex::new(0);
static FREE: Condvar = Condvar::new();
const AT_ONCE: usize = 2;
struct Seat;
impl Seat {
    fn take(stop: &AtomicBool) -> Option<Seat> {
        let mut n = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        while !stop.load(Relaxed) {
            if *n < AT_ONCE {
                *n += 1;
                return Some(Seat);
            }
            n = FREE.wait_timeout(n, std::time::Duration::from_millis(15)).unwrap_or_else(|e| e.into_inner()).0;
        }
        None
    }
}
impl Drop for Seat {
    fn drop(&mut self) {
        *BUSY.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        FREE.notify_one();
    }
}

/// How far the nearest surface lies along a ray.
pub fn ahead(s: &Scene, o: Vec3, d: Vec3) -> Option<f32> {
    let g = Stage::build(s, &AtomicBool::new(false))?;
    g.bvh.hit(o, d, g.eps, f32::INFINITY, false).map(|h| h.t)
}
impl Stage {
    /// None when it was stopped on the way.
    fn build(s: &Scene, stop: &AtomicBool) -> Option<Stage> {
        let angles: Vec<f32> = s.materials.iter().map(|m| m.smooth).collect();
        let (mut tri, mut nrm, mut mat, mut lights) = (vec![], vec![], vec![], vec![]);
        let (mut uv, mut of, mut back) = (vec![], vec![], vec![]);
        let mut book = Book::new(s);
        let furry: usize = s.items.iter().filter(|i| s.shown(i.id) && crate::hair::hairy(s, i)).filter_map(|i| Some(crate::hair::coats(s, &mut book, i.id, &s.shape(i.id)?.0).len())).sum::<usize>().max(1);
        for i in s.items.iter().filter(|i| s.shown(i.id)) {
            if stop.load(Relaxed) {
                return None;
            }
            let w = s.world(i.id);
            match &i.what {
                What::Mesh(_) | What::Instance(_) | What::Replica(..) => {
                    let Some((m, level)) = s.shape(i.id) else { continue };
                    let bent = s.bent(i.id);
                    let d = Disp::build(bent.as_ref().unwrap_or(&m), level, &angles);
                    let n3 = Mat3::from_mat4(w).inverse().transpose();
                    let flip = Mat3::from_mat4(w).determinant() < 0.0;
                    back.push(w.inverse());
                    let shape = bent.as_ref().unwrap_or(&m);
                    let coats = crate::hair::coats(s, &mut book, i.id, &m);
                    let mut bare = vec![false; m.polys.len()];
                    for (id, on) in &coats {
                        let Some(Kind::Fur(f)) = s.layer(*id).map(|l| &l.kind) else { continue };
                        let (tube, taper) = (f.p.u("type") == 1, f.p.f("taper"));
                        let most = HAIRS.min(COAT / furry / (f.p.u("maxSegment").max(1) * if tube { 6 } else { 2 }));
                        let grow = crate::hair::Grow { m: shape, d: &d, fur: f, on, recipes: &book.recipes, pics: &s.images, world: w, share: 1.0, most };
                        let l = grow.hairs();
                        if stop.load(Relaxed) {
                            return None;
                        }
                        // Every hair gets its own piece of the lists, so they can be filled side by side.
                        let made: Vec<_> = l
                            .par_iter()
                            .map(|h| {
                                let mut out = Vec::with_capacity(h.pts.len() * 6);
                                crate::hair::solid(h, tube, taper, |p, n| {
                                    let p = p.map(|p| w.transform_point3(p));
                                    // Light falls on the coat as a whole as much as on the single hair.
                                    let n = n.map(|n| (n3 * (n + h.n * 0.6)).normalize_or_zero());
                                    out.push(if flip { ([p[0], p[2], p[1]], [n[0], n[2], n[1]]) } else { (p, n) });
                                });
                                out
                            })
                            .collect();
                        for (h, l) in l.iter().zip(made) {
                            let r = on[h.poly as usize].unwrap();
                            for (p, n) in l {
                                tri.push(p);
                                nrm.push(n);
                                uv.push([h.uv; 3]);
                                of.push(back.len() as u32 - 1);
                                mat.push(r);
                            }
                        }
                        if f.p.b("furOnly") {
                            on.iter().zip(&mut bare).for_each(|(o, b)| *b |= o.is_some());
                        }
                    }
                    for (k, t) in d.tris.iter().enumerate().filter(|(k, _)| !bare[d.poly[*k] as usize]) {
                        let mut p = t.map(|v| w.transform_point3(d.pos[v as usize]));
                        let mut n = d.nrm[k].map(|n| (n3 * n).normalize_or_zero());
                        let mut t = d.uv.get(k).copied().unwrap_or([glam::Vec2::NAN; 3]);
                        if flip {
                            p.swap(1, 2);
                            n.swap(1, 2);
                            t.swap(1, 2);
                        }
                        uv.push(t);
                        tri.push(p);
                        nrm.push(n);
                        of.push(back.len() as u32 - 1);
                        mat.push(book.find(i.id, &m, d.poly[k] as usize));
                    }
                }
                What::Light(l) => lights.push((l.clone(), w.w_axis.truncate(), w.transform_vector3(-Vec3::Z).normalize_or_zero())),
                _ => {}
            }
        }
        let geo = tri.iter().map(|t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero()).collect();
        let ext = tri.iter().flatten().fold(0f32, |a, p| a.max(p.abs().max_element()));
        let recipes = book.recipes;
        let dense = recipes.iter().all(|r| !r.holes && r.base.0[S_FLAG] > 0.5);
        if stop.load(Relaxed) {
            return None;
        }
        Some(Stage { bvh: Bvh::build(&tri), tri, nrm, geo, mat, of, recipes, back, lights, env: s.env.clone(), sky: shade::sky(s), eps: (ext * 2e-6).max(1e-5), uv, images: s.images.clone(), dense })
    }
    fn heaven(&self, d: Vec3) -> Vec3 {
        let c = self.env.color(d);
        let c = if self.sky.fixed() { c } else { self.sky.over(c, &Spot { world: d, local: d, n: d, up: d.y, uv: glam::Vec2::NAN, cos: 1.0, dist: 0.0 }, &self.images) };
        c * self.env.power
    }
    fn spot(&self, k: usize, u: f32, v: f32, p: Vec3, n: Vec3, cos: f32, dist: f32) -> Spot {
        let b = &self.back[self.of[k] as usize];
        let t = &self.uv[k];
        Spot { world: p, local: b.transform_point3(p), n: (Mat3::from_mat4(*b) * n).normalize_or(n), up: n.y, uv: t[0] * (1.0 - u - v) + t[1] * u + t[2] * v, cos, dist }
    }
    /// Is the way free?
    fn free(&self, from: Vec3, to: Vec3, far: f32) -> bool {
        if self.dense {
            return self.bvh.hit(from, to, 0.0, far, true).is_none();
        }
        let (mut from, mut far) = (from, far);
        for _ in 0..64 {
            let Some(h) = self.bvh.hit(from, to, 0.0, far, false) else { return true };
            let k = h.tri as usize;
            let r = &self.recipes[self.mat[k] as usize];
            if r.base.0[S_FLAG] > 0.5 {
                if !r.holes {
                    return false;
                }
                let s = r.at(&self.spot(k, h.u, h.v, from + to * h.t, self.geo[k], 1.0, h.t), &self.images);
                if s.0[ST] < 0.5 && s.0[DI] < 0.5 {
                    return false;
                }
            }
            let step = h.t + self.eps;
            from += to * step;
            far -= step;
        }
        false
    }
    /// Turns the surface direction by bumps and normal pictures.
    fn bend(&self, k: usize, uv: (f32, f32), r: &Recipe, m: &Surf, at: &Spot, n: Vec3) -> Vec3 {
        let (e1, e2) = (self.tri[k][1] - self.tri[k][0], self.tri[k][2] - self.tri[k][0]);
        let (a, b, c) = (e1.dot(e1), e1.dot(e2), e2.dot(e2));
        let det = a * c - b * b;
        let mut out = n;
        if r.normal && at.uv.is_finite() && det > 0.0 {
            let (d1, d2) = (self.uv[k][1] - self.uv[k][0], self.uv[k][2] - self.uv[k][0]);
            let t = (e1 * d2.y - e2 * d1.y) * d1.perp_dot(d2).signum();
            let t = (t - n * t.dot(n)).normalize_or_zero();
            let side = n.cross(t) * d1.perp_dot(d2).signum();
            let q = m.v3(NO) * 2.0 - 1.0;
            out = (t * q.x + side * q.y + n * q.z.max(0.01)).normalize_or(n);
        }
        if r.bump && m.0[BA] != 0.0 && det > 0.0 {
            let (t, s) = n.any_orthonormal_pair();
            let e = (at.dist * 4e-4).max(self.eps * 8.0);
            let slope = |d: Vec3| {
                let (x, y) = (d.dot(e1), d.dot(e2));
                let (du, dv) = ((x * c - y * b) / det, (y * a - x * b) / det);
                let q = self.spot(k, uv.0 + du * e, uv.1 + dv * e, at.world + d * e, n, at.cos, at.dist);
                (r.at(&q, &self.images).0[BU] - m.0[BU]) * m.0[BA] / e
            };
            out = (out - t * slope(t) - s * slope(s)).normalize_or(n);
        }
        out
    }
}

/// Small random number generator, one per pixel and pass.
struct Rng(u64);
impl Rng {
    fn new(x: u32, y: u32, s: u32) -> Self {
        let mut r = Rng((x as u64) << 40 ^ (y as u64) << 20 ^ (s as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        r.f();
        r.f();
        r
    }
    fn f(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / 16_777_216.0
    }
}
fn basis(n: Vec3) -> Mat3 {
    let (a, b) = n.any_orthonormal_pair();
    Mat3::from_cols(a, b, n)
}
fn hemi(n: Vec3, r: &mut Rng) -> Vec3 {
    let (a, z) = (r.f() * TAU, r.f());
    let s = z.sqrt();
    basis(n) * Vec3::new(a.cos() * s, a.sin() * s, (1.0 - z).max(0.0).sqrt())
}
fn cone(d: Vec3, half: f32, r: &mut Rng) -> Vec3 {
    if half <= 0.0 {
        return d;
    }
    let c = 1.0 - r.f() * (1.0 - half.cos());
    let (s, a) = ((1.0 - c * c).max(0.0).sqrt(), r.f() * TAU);
    basis(d) * Vec3::new(a.cos() * s, a.sin() * s, c)
}

/// Shine of a light on a rough surface.
fn gloss(n: Vec3, v: Vec3, l: Vec3, rough: f32) -> f32 {
    let h = (v + l).normalize_or_zero();
    let a = (rough * rough).max(1e-3);
    let (nh, nv, nl) = (n.dot(h).max(0.0), n.dot(v).max(1e-3), n.dot(l).max(0.0));
    let d = nh * nh * (a * a - 1.0) + 1.0;
    let k = a * 0.5;
    let g = 1.0 / ((nv * (1.0 - k) + k) * (nl * (1.0 - k) + k));
    a * a / (PI * d * d) * g * 0.25
}

/// A direction around `n` for a mirror that is not quite smooth.
fn facet(n: Vec3, rough: f32, r: &mut Rng) -> Vec3 {
    let a = rough * rough;
    let (x, t) = (r.f(), r.f() * TAU);
    let c = ((1.0 - x) / (1.0 + (a * a - 1.0) * x)).max(0.0).sqrt();
    let s = (1.0 - c * c).max(0.0).sqrt();
    basis(n) * Vec3::new(t.cos() * s, t.sin() * s, c)
}
/// Matte surfaces with fine grain look flatter: light comes back towards where it came from.
fn matte(n: Vec3, v: Vec3, l: Vec3, rough: f32) -> f32 {
    if rough <= 0.0 {
        return 1.0;
    }
    let q = rough * rough;
    let (nl, nv) = (n.dot(l).clamp(0.0, 1.0), n.dot(v).clamp(0.0, 1.0));
    let side = (l - n * nl).normalize_or_zero().dot((v - n * nv).normalize_or_zero()).max(0.0);
    let (a, b) = (nl.acos().max(nv.acos()), nl.acos().min(nv.acos()));
    1.0 - 0.5 * q / (q + 0.33) + 0.45 * q / (q + 0.09) * side * a.sin() * b.tan().min(8.0)
}

// What light came by on its way to the eye.
const DIRECT: usize = 0;
const INDIRECT: usize = 1;
const SPEC: usize = 2;
const REFL: usize = 3;
const TRAN: usize = 4;
const LUM: usize = 5;
const REST: usize = 6;

/// The first surface a look into the scene meets.
struct First {
    dist: f32,
    n: Vec3,
    geo: Vec3,
    at: Vec3,
    uv: glam::Vec2,
    item: u32,
    surf: Surf,
    shadow: f32,
    open: f32,
}
struct Seen {
    parts: [Vec3; 7],
    alpha: f32,
    first: Option<First>,
}

fn trace(s: &Stage, mut o: Vec3, mut d: Vec3, rng: &mut Rng, bounces: u32, indirect: bool, open: bool) -> Seen {
    let mut parts = [Vec3::ZERO; 7];
    let mut carry = Vec3::ONE;
    let mut alpha = 0.0;
    let mut first: Option<First> = None;
    // The first thing that happened to the light, and what kind of look is being followed.
    let mut class: Option<usize> = None;
    let mut look = 2;
    let (mut diffuse, mut depth, mut passed) = (0, 0, 0);
    let mut went = 0.0;
    while depth < bounces + 12 {
        let Some(h) = s.bvh.hit(o, d, s.eps, f32::INFINITY, false) else {
            if first.is_none() && !s.env.visible {
                break;
            }
            parts[class.unwrap_or(REST)] += carry * s.heaven(d);
            break;
        };
        let k = h.tri as usize;
        let r = &s.recipes[s.mat[k] as usize];
        let mut g = s.geo[k];
        let inside = g.dot(d) > 0.0;
        let mut n = (s.nrm[k][0] * (1.0 - h.u - h.v) + s.nrm[k][1] * h.u + s.nrm[k][2] * h.v).normalize_or_zero();
        if inside {
            g = -g;
            n = -n;
        }
        if n.dot(d) > -1e-3 {
            n = g;
        }
        let p = o + d * h.t;
        let mut own = None;
        if !r.fixed() {
            let at = s.spot(k, h.u, h.v, p, n, -n.dot(d), went + h.t);
            let m = r.at(&at, &s.images);
            if r.bump || r.normal {
                let b = s.bend(k, (h.u, h.v), r, &m, &at, n);
                if b.dot(d) < -1e-3 {
                    n = b;
                }
            }
            own = Some(m);
        }
        let m = own.as_ref().unwrap_or(&r.base);
        let v = &m.0;
        // Cut out, dissolved, or kept from this kind of look: the way goes on behind it.
        if v[S_FLAG + look] < 0.5 || r.holes && (v[ST] >= 0.5 || rng.f() < v[DI]) {
            passed += 1;
            if passed > 64 {
                break;
            }
            went += h.t;
            o = p + d * s.eps;
            continue;
        }
        depth += 1;
        went += h.t;
        if first.is_none() {
            alpha = match v[S_ALPHA] as u8 {
                1 => v[S_AVAL],
                _ => (1.0 - v[TA]).clamp(0.0, 1.0),
            };
            let item = s.of[k];
            let uv = s.uv[k][0] * (1.0 - h.u - h.v) + s.uv[k][1] * h.u + s.uv[k][2] * h.v;
            let free = !open || s.free(p + g * s.eps, hemi(n, rng), f32::INFINITY);
            first = Some(First { dist: went, n, geo: g, at: p, uv, item, surf: m.clone(), shadow: 0.0, open: free as u8 as f32 });
        }
        if v[S_FOG] >= 0.5 && look == 2 {
            let f = if v[S_FOG] < 1.5 { (went - v[S_FBEG]) / (v[S_FEND] - v[S_FBEG]).max(1e-6) } else { 1.0 - (-v[S_FDEN] * (went - v[S_FBEG]).max(0.0)).exp() };
            let f = f.clamp(0.0, 1.0);
            let c = if v[S_FENV] >= 0.5 { s.heaven(d) } else { m.v3(S_FCOL) };
            parts[REST] += carry * c * f;
            carry *= 1.0 - f;
        }
        parts[class.unwrap_or(LUM)] += carry * m.v3(LC) * v[LU];
        let base = m.v3(DC) * v[DA];
        let cos = (-n.dot(d)).clamp(0.0, 1.0);
        let steep = (1.0 - cos).powi(5);
        let coat = (v[CO] * (0.04 + 0.96 * steep)).clamp(0.0, 1.0);
        let refl = (v[RA] + (1.0 - v[RA]) * v[RF] * steep).clamp(0.0, 1.0);
        let pick = rng.f();
        let gloss_in = pick < coat;
        if pick < coat + (1.0 - coat) * refl {
            let mut f = n;
            if !gloss_in {
                carry *= m.v3(RC);
                if v[RB] >= 0.5 {
                    f = facet(n, v[RO], rng);
                }
            }
            d = (d - f * 2.0 * d.dot(f)).normalize_or_zero();
            if d.dot(g) < 0.0 {
                d = (d - g * 1.001 * d.dot(g)).normalize_or_zero();
            }
            o = p + g * s.eps;
            class.get_or_insert(REFL);
            look = 4;
            continue;
        }
        let solid = 1.0 - coat - (1.0 - coat) * refl;
        if pick < 1.0 - solid + solid * v[TA] {
            carry *= m.v3(TC);
            let f = if v[TR] > 0.0 { facet(n, v[TR], rng) } else { n };
            let cos = (-f.dot(d)).clamp(0.0, 1.0);
            let eta = if inside { v[IOR] } else { 1.0 / v[IOR].max(1e-3) };
            let k = 1.0 - eta * eta * (1.0 - cos * cos);
            if k >= 0.0 {
                d = (d * eta + f * (eta * cos - k.sqrt())).normalize_or_zero();
                o = p - g * s.eps;
            } else {
                d = (d - f * 2.0 * d.dot(f)).normalize_or_zero();
                o = p + g * s.eps;
            }
            class.get_or_insert(TRAN);
            look = 5;
            continue;
        }
        // Where the rounded surface would be above this flat facet. Shadow rays
        // start there, so the facets don't show at the edge of a shadow.
        let round = {
            let w = [1.0 - h.u - h.v, h.u, h.v];
            (0..3).fold(Vec3::ZERO, |a, i| {
                let c = if inside { -s.nrm[k][i] } else { s.nrm[k][i] };
                a + (p - c * (p - s.tri[k][i]).dot(c).min(0.0)) * w[i]
            })
        };
        let lifted = (round - p).dot(g) > s.eps;
        let from = if lifted { round } else { p } + g * s.eps;
        let (mut all, mut dark) = (0.0, 0.0);
        for (l, at, dir) in &s.lights {
            let (to, far, e) = if l.point {
                let q = *at + hemi(Vec3::Y, rng) * l.soft * if rng.f() < 0.5 { 1.0 } else { -1.0 } - p;
                let r2 = q.length_squared().max(1e-8);
                (q / r2.sqrt(), r2.sqrt() - s.eps, l.power / r2)
            } else {
                (cone(-*dir, l.soft.to_radians() * 0.5, rng), f32::INFINITY, l.power)
            };
            let nl = n.dot(to);
            if nl <= 0.0 || (!lifted && g.dot(to) <= 0.0) || e <= 0.0 {
                continue;
            }
            all += e * nl;
            if v[S_FLAG + 1] < 0.5 || s.free(from, to, far) {
                let light = carry * Vec3::from(l.color) * e * nl * v[S_DIR];
                let shine = v[SA] + (1.0 - v[SA]) * v[SF] * (1.0 - n.dot(to).max(0.0).min(cos)).powi(5);
                parts[class.unwrap_or(DIRECT)] += light * base / PI * matte(n, -d, to, v[DR]);
                parts[class.unwrap_or(SPEC)] += light * m.v3(SC) * shine * gloss(n, -d, to, v[RO]);
            } else {
                dark += e * nl;
            }
        }
        if depth == 1
            && all > 0.0
            && let Some(f) = &mut first
        {
            f.shadow = dark / all;
        }
        if depth == 1 && v[S_ALPHA] >= 1.5 {
            alpha = if all > 0.0 { dark / all } else { 0.0 };
        }
        diffuse += 1;
        if diffuse > bounces {
            break;
        }
        let from = -d;
        d = hemi(n, rng);
        carry *= base * v[S_IND] * matte(n, from, d, v[DR]);
        if v[S_SAT] != 1.0 {
            carry = Vec3::splat(carry.dot(Vec3::new(0.299, 0.587, 0.114))).lerp(carry, v[S_SAT]).max(Vec3::ZERO);
        }
        // Dim paths end early at random; the rest make up for it.
        let q = carry.max_element();
        if q <= 0.0 {
            break;
        }
        if diffuse > 2 && q < 0.3 {
            let keep = (q / 0.3).max(0.05);
            if rng.f() > keep {
                break;
            }
            carry /= keep;
        }
        class.get_or_insert(INDIRECT);
        look = 3;
        if !indirect {
            // Only the surroundings light the shadows, not other surfaces.
            if s.free(p + g * s.eps, d, f32::INFINITY) {
                parts[class.unwrap_or(REST)] += carry * s.heaven(d);
            }
            break;
        }
        if d.dot(g) <= 0.0 {
            break;
        }
        o = p + g * s.eps;
    }
    // Rare extreme paths would leave white specks.
    let peak = parts.iter().sum::<Vec3>().max_element();
    if peak > 40.0 {
        parts.iter_mut().for_each(|p| *p *= 40.0 / peak);
    }
    Seen { parts, alpha, first }
}
/// What one of the render outputs records of a look into the scene.
fn record(what: &str, r: &Seen, set: &Output) -> Vec3 {
    let Some(f) = &r.first else { return if what == "occl.ambient" { Vec3::ONE } else { Vec3::ZERO } };
    let one = |i: usize| Vec3::splat(f.surf.0[i]);
    match what {
        "depth" => Vec3::splat((f.dist / set.depth.max(1e-6)).min(1.0)),
        "mat.diffAmt" => one(DA),
        "mat.diffCol" => f.surf.v3(DC),
        "mat.specAmt" => one(SA),
        "mat.specCol" => f.surf.v3(SC),
        "mat.rough" => one(RO),
        "mat.reflAmt" => one(RA),
        "mat.tranAmt" => one(TA),
        "shadow" => Vec3::splat(f.shadow),
        "occl.ambient" => Vec3::splat(f.open),
        "shade.diffuse" => r.parts[DIRECT] + r.parts[INDIRECT],
        "shade.diffDir" => r.parts[DIRECT],
        "shade.diffInd" => r.parts[INDIRECT],
        "shade.specular" => r.parts[SPEC],
        "shade.reflection" => r.parts[REFL],
        "shade.transparency" => r.parts[TRAN],
        "shade.luminosity" => r.parts[LUM],
        "shade.normal" => f.n * 0.5 + 0.5,
        "geo.normal" => f.geo * 0.5 + 0.5,
        "geo.world" => f.at,
        "geo.uv" if f.uv.is_finite() => Vec3::new(f.uv.x.rem_euclid(1.0), f.uv.y.rem_euclid(1.0), 0.0),
        "geo.surface" => {
            let h = (f.item + 1) as f32 * 0.618_034;
            Vec3::from_array([0.0, 0.33, 0.67].map(|o| 0.55 + 0.4 * ((h + o) * TAU).cos()))
        }
        _ => Vec3::ZERO,
    }
}

/// Most bytes a render may keep: a colour per dot, and three more values per dot for every other output.
const BUDGET: u64 = 1 << 32;
/// Whether a picture of this size with this many outputs fits the render budget.
pub fn within_budget(w: usize, h: usize, outs: usize) -> bool {
    (w as u64) * (h as u64) * (16 + 12 * outs as u64) <= BUDGET
}
pub struct Shared {
    pub w: usize,
    pub h: usize,
    pub total: u32,
    sum: Mutex<Vec<[f32; 4]>>,
    /// The other outputs, all of one dot next to each other.
    more: Mutex<Vec<Vec3>>,
    /// Enabled render outputs: shown name, what it records, settings.
    pub outs: Vec<(String, String, Output)>,
    pub done: AtomicU32,
    stop: AtomicBool,
    pub finished: AtomicBool,
}
pub struct Job {
    pub shared: Arc<Shared>,
    pub began: std::time::Instant,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.stop();
    }
}
pub fn decode(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
pub fn encode(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}
/// Direction of a dot in a picture for headsets, and where its eye sits (left or right).
fn wide_ray(kind: u8, u: f32, v: f32, cam: &Camera, shape: f32) -> (Vec3, Vec3) {
    if kind == 3 {
        let (u, s) = if u < 0.5 { (u * 2.0, -1.0) } else { (u * 2.0 - 1.0, 1.0) };
        let fw = cam.film[0];
        return (Vec3::new((u - 0.5) * fw, (0.5 - v) * fw / (shape * 0.5), -cam.focal), Vec3::X * s);
    }
    let (v, s) = match kind {
        1 => (v, 0.0),
        _ if v < 0.5 => (v * 2.0, -1.0),
        _ => (v * 2.0 - 1.0, 1.0),
    };
    let (a, b) = ((u - 0.5) * TAU, (0.5 - v) * PI);
    let d = Vec3::new(a.sin() * b.cos(), b.sin(), -a.cos() * b.cos());
    // Both eyes turn with the head, so depth is right all the way round.
    (d, Vec3::new(a.cos(), 0.0, a.sin()) * s)
}
impl Job {
    pub fn start(scene: &Scene, eye: Eye, wake: impl Fn() + Send + Sync + 'static) -> Result<Job, String> {
        let set = scene.render.clone();
        let mut scene = scene.clone();
        scene.settle();
        let outs = scene.outputs();
        let open = outs.iter().any(|o| o.1 == "occl.ambient");
        let (w, h) = (set.w.clamp(8, 8192) as usize, set.h.clamp(8, 8192) as usize);
        if !within_budget(w, h, outs.len()) {
            return Err("The picture is too large for its number of outputs; make it smaller or switch some outputs off".into());
        }
        let shared = Arc::new(Shared {
            w,
            h,
            total: set.samples.max(1),
            sum: Mutex::new(vec![[0.0; 4]; w * h]),
            more: Mutex::new(vec![Vec3::ZERO; w * h * outs.len()]),
            outs,
            done: 0.into(),
            stop: false.into(),
            finished: false.into(),
        });
        let sh = shared.clone();
        std::thread::spawn(move || {
            // Two cores stay free so the window keeps responding.
            let Some(_seat) = Seat::take(&sh.stop) else { return sh.finished.store(true, Relaxed) };
            let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).saturating_sub(2).max(1);
            let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(n).build() else { return };
            pool.install(|| {
                let Some(st) = Stage::build(&scene, &sh.stop) else { return };
                let cam = &eye.cam;
                // The film is as wide as the picture; the height follows from the picture's shape.
                let (fw, fh) = (cam.film[0], cam.film[0] * h as f32 / w as f32);
                let o0 = eye.at.w_axis.truncate();
                let turn = Mat3::from_mat4(eye.at);
                let turn = Mat3::from_cols(turn.x_axis.normalize(), turn.y_axis.normalize(), turn.z_axis.normalize());
                for s in 0..sh.total {
                    if sh.stop.load(Relaxed) {
                        break;
                    }
                    let rows: Vec<(Vec<[f32; 4]>, Vec<Vec3>)> = (0..h)
                        .into_par_iter()
                        .map(|y| {
                            if sh.stop.load(Relaxed) {
                                return (vec![], vec![]);
                            }
                            let mut more = Vec::with_capacity(w * sh.outs.len());
                            let mut keep = |s: Seen| {
                                more.extend(sh.outs.iter().map(|o| if o.1.starts_with("shade.color") { Vec3::ZERO } else { record(&o.1, &s, &o.2) }));
                                let c: Vec3 = s.parts.iter().sum();
                                [c.x, c.y, c.z, s.alpha]
                            };
                            let row = (0..w)
                                .map(|x| {
                                    let mut r = Rng::new(x as u32, y as u32, s);
                                    let px = ((x as f32 + r.f()) / w as f32 - 0.5) * fw;
                                    let py = (0.5 - (y as f32 + r.f()) / h as f32) * fh;
                                    let mut d = Vec3::new(px, py, -cam.focal);
                                    let mut o = o0;
                                    if eye.wide > 0 {
                                        let (u, v) = ((x as f32 + r.f()) / w as f32, (y as f32 + r.f()) / h as f32);
                                        let (ray, side) = wide_ray(eye.wide, u, v, cam, w as f32 / h as f32);
                                        let from = o0 + turn * side * eye.apart * 0.5;
                                        return keep(trace(&st, from, (turn * ray).normalize(), &mut r, set.bounces, set.indirect, open));
                                    }
                                    if cam.dof && cam.fstop > 0.0 {
                                        let f = d * (cam.focus / cam.focal);
                                        let (a, q) = (r.f() * TAU, r.f().sqrt() * cam.focal / cam.fstop * 0.5);
                                        let lens = Vec3::new(a.cos() * q, a.sin() * q, 0.0);
                                        o += turn * lens;
                                        d = f - lens;
                                    }
                                    keep(trace(&st, o, (turn * d).normalize(), &mut r, set.bounces, set.indirect, open))
                                })
                                .collect();
                            (row, more)
                        })
                        .collect();
                    if rows.iter().any(|r| r.0.is_empty()) {
                        break;
                    }
                    let mut sum = sh.sum.lock().unwrap();
                    for (t, c) in sum.iter_mut().zip(rows.iter().flat_map(|r| &r.0)) {
                        (0..4).for_each(|i| t[i] += c[i]);
                    }
                    let mut more = sh.more.lock().unwrap();
                    more.iter_mut().zip(rows.iter().flat_map(|r| &r.1)).for_each(|(t, c)| *t += *c);
                    drop(more);
                    drop(sum);
                    sh.done.fetch_add(1, Relaxed);
                    wake();
                }
            });
            sh.finished.store(true, Relaxed);
            wake();
        });
        Ok(Job { shared, began: std::time::Instant::now() })
    }
    pub fn stop(&self) {
        self.shared.stop.store(true, Relaxed);
    }
    /// The picture so far as red, green, blue, alpha bytes: the final colour where there is one.
    pub fn pixels(&self) -> Vec<u8> {
        self.picture(self.main())
    }
    pub fn main(&self) -> usize {
        self.shared.outs.iter().rposition(|o| o.1 == "shade.color").unwrap_or(0)
    }
    /// One of the render outputs.
    pub fn picture(&self, which: usize) -> Vec<u8> {
        let sum = self.shared.sum.lock().unwrap();
        let n = self.shared.done.load(Relaxed).max(1) as f32;
        let usual = ("".into(), "shade.color".into(), Output::default());
        let (_, what, set) = self.shared.outs.get(which).unwrap_or(&usual);
        let tone = |c: Vec3| {
            let c = (c / n - set.black) / (set.white - set.black).max(1e-6);
            let c = if set.saturation != 1.0 { Vec3::splat(c.dot(Vec3::new(0.299, 0.587, 0.114))).lerp(c, set.saturation) } else { c };
            // The usual screen curve; other gammas bend it by the difference.
            let f = |x: f32| {
                if (set.gamma - 2.2).abs() < 1e-3 { encode(x) } else { (x.clamp(0.0, 1.0).powf(1.0 / set.gamma.max(0.01)) * 255.0 + 0.5) as u8 }
            };
            [f(c.x), f(c.y), f(c.z), 255]
        };
        match what.as_str() {
            "shade.color" => sum.iter().flat_map(|c| tone(Vec3::new(c[0], c[1], c[2]))).collect(),
            "shade.alpha" => sum.iter().flat_map(|c| tone(Vec3::splat(c[3]))).collect(),
            _ => self.shared.more.lock().unwrap().iter().skip(which).step_by(self.shared.outs.len()).flat_map(|c| tone(*c)).collect(),
        }
    }
}

pub fn save_png(path: &std::path::Path, w: usize, h: usize, rgba: &[u8]) -> Result<(), String> {
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let mut o = e.write_header().map_err(|e| e.to_string())?;
    o.write_image_data(rgba).map_err(|e| e.to_string())?;
    o.finish().map_err(|e| e.to_string())
}

#[test]
fn outdated_pictures_do_not_pile_up() {
    let s = Scene::empty();
    let eye = || Eye { at: Mat4::from_translation(Vec3::Z * 4.0), cam: Camera::default(), wide: 0, apart: 0.0 };
    let mut live: Option<Job> = None;
    for _ in 0..40 {
        // As when a slider is dragged: each new picture replaces the last one.
        live = Some(Job::start(&s, eye(), || {}).unwrap());
        assert!(*BUSY.lock().unwrap() <= AT_ONCE);
    }
    let shared = live.as_ref().unwrap().shared.clone();
    drop(live);
    let t = std::time::Instant::now();
    while !shared.finished.load(Relaxed) {
        assert!(t.elapsed().as_secs() < 20, "a stopped picture ends");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}
