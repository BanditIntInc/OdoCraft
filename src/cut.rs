//! Exact cutting of one surface by another: Boolean, drills and knives.
use crate::bvh::Bvh;
use crate::curve::fill_loops;
use crate::mesh::*;
use crate::ops::{Uf, loops_of};
use glam::{DVec3, Vec2, Vec3};
use rayon::prelude::*;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Cuts may cross each other, so their number can multiply. Beyond these numbers of pieces a cut is given up:
/// for one polygon, and for all of them together.
const PIECES: usize = 30_000;
const PIECES_ALL: usize = 600_000;
const TOO_MANY: &str = "That would cut the surface into far too many pieces; use fewer or simpler shapes";

/// A surface used as a blade.
pub struct Blade {
    pub tris: Vec<[Vec3; 3]>,
    pub poly: Vec<u32>,
    pub bvh: Bvh,
}
impl Blade {
    pub fn new(m: &Mesh) -> Blade {
        let (mut tris, mut poly) = (vec![], vec![]);
        for p in 0..m.polys.len() {
            for t in m.triangulate(p) {
                tris.push(t.map(|i| m.pos[m.polys[p].v[i] as usize]));
                poly.push(p as u32);
            }
        }
        Blade::from(tris, poly)
    }
    pub fn from(tris: Vec<[Vec3; 3]>, poly: Vec<u32>) -> Blade {
        Blade { bvh: Bvh::build(&tris), tris, poly }
    }
    pub fn normal(&self, t: u32) -> Vec3 {
        let t = self.tris[t as usize];
        (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Side {
    In,
    Out,
    Same,
    Opposite,
}
/// One connected part of a polygon after cutting.
struct Part {
    faces: Vec<Vec<DVec3>>,
    mid: DVec3,
    n: DVec3,
}

fn far(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let d = b - a;
    p.distance(a + d * ((p - a).dot(d) / d.length_squared().max(1e-300)).clamp(0.0, 1.0))
}
fn normal(v: &[usize], pts: &[DVec3]) -> DVec3 {
    (1..v.len() - 1).map(|i| (pts[v[i]] - pts[v[0]]).cross(pts[v[i + 1]] - pts[v[0]])).sum::<DVec3>()
}

/// Do cuts run along the whole stretch from `p` to `q`? Several short ones may share it.
fn covered(p: DVec3, q: DVec3, segs: &[(DVec3, DVec3)], eps: f64) -> bool {
    let len = p.distance(q);
    let d = (q - p) / len.max(1e-300);
    let mut l: Vec<(f64, f64)> = segs
        .iter()
        .filter_map(|(a, b)| {
            let (x, y) = ((*a - p).dot(d), (*b - p).dot(d));
            let ((x, a), (y, b)) = if x <= y { ((x, a), (y, b)) } else { ((y, b), (x, a)) };
            // The part of the cut beside this edge must lie on it at both ends.
            let at = |t: f64| a.lerp(*b, if y - x > 1e-300 { (t - x) / (y - x) } else { 0.0 });
            let (s, e) = (x.max(0.0), y.min(len));
            (e - s > eps.min(len * 0.1) && at(s).distance(p + d * s) < eps && at(e).distance(p + d * e) < eps).then_some((s, e))
        })
        .collect();
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut done = 0.0;
    for (s, e) in l {
        if s > done + eps {
            return false;
        }
        done = e.max(done);
    }
    done >= len - eps
}

/// Cuts one polygon along everything that crosses it. None when nothing does, an error when there is no end to it.
fn slice(c: &[DVec3], b: &Blade, eps: f64, spent: &AtomicUsize) -> Result<Option<Vec<Part>>, ()> {
    let (mut lo, mut hi) = (c[0], c[0]);
    c.iter().for_each(|p| {
        lo = lo.min(*p);
        hi = hi.max(*p);
    });
    let pad = DVec3::splat(eps * 4.0);
    let mut near = vec![];
    b.bvh.touching((lo - pad).as_vec3(), (hi + pad).as_vec3(), &mut near);
    if near.is_empty() {
        return Ok(None);
    }
    near.sort_unstable();
    let k = c.len();
    let mut pts = c.to_vec();
    let whole: Vec<usize> = (0..k).collect();
    let n = normal(&whole, &pts).normalize_or_zero();
    let flat = c.iter().all(|p| (*p - c[0]).dot(n).abs() < eps);
    let bulge = (0..k).all(|i| (c[(i + 1) % k] - c[i]).cross(c[(i + 2) % k] - c[(i + 1) % k]).dot(n) >= -1e-14);
    // Pieces stay convex all the way, which keeps every single cut simple.
    let mut pieces: Vec<Vec<usize>> = if flat && bulge {
        vec![whole]
    } else {
        triangulate(&c.iter().map(|p| p.as_vec3()).collect::<Vec<_>>()).into_iter().map(|t| t.to_vec()).collect()
    };
    let mut segs: Vec<(DVec3, DVec3)> = vec![];
    for t in near {
        let q = b.tris[t as usize].map(|p| p.as_dvec3());
        let mut i = 0;
        while i < pieces.len() {
            let v = pieces[i].clone();
            i += 1;
            let n = normal(&v, &pts).normalize_or_zero();
            if n == DVec3::ZERO {
                continue;
            }
            let d = q.map(|p| {
                let d = (p - pts[v[0]]).dot(n);
                if d.abs() < eps { 0.0 } else { d }
            });
            if d.iter().all(|d| *d > 0.0) || d.iter().all(|d| *d < 0.0) || d.iter().all(|d| *d == 0.0) {
                continue;
            }
            let mut ends: Vec<DVec3> = (0..3).filter(|i| d[*i] == 0.0).map(|i| q[i]).collect();
            for i in 0..3 {
                let j = (i + 1) % 3;
                if d[i] * d[j] < 0.0 {
                    ends.push(q[i] + (q[j] - q[i]) * (d[i] / (d[i] - d[j])));
                }
            }
            if ends.len() != 2 {
                continue;
            }
            let (a, e) = (ends[0], ends[1]);
            // Which stretch of the cut lies over this piece?
            let (mut s, mut u) = (0.0f64, 1.0f64);
            let len = a.distance(e);
            for i in 0..v.len() {
                let (p, r) = (pts[v[i]], pts[v[(i + 1) % v.len()]]);
                let m = n.cross((r - p).normalize_or_zero());
                let (x, y) = ((a - p).dot(m) + eps, (e - p).dot(m) + eps);
                if x < 0.0 && y < 0.0 {
                    u = -1.0;
                } else if x < 0.0 {
                    s = s.max(x / (x - y));
                } else if y < 0.0 {
                    u = u.min(x / (x - y));
                }
            }
            if (u - s) * len <= eps * 3.0 {
                continue;
            }
            segs.push((a, e));
            let side = (e - a).normalize_or_zero().cross(n);
            let h: Vec<f64> = v
                .iter()
                .map(|p| {
                    let d = (pts[*p] - a).dot(side);
                    if d.abs() < eps { 0.0 } else { d }
                })
                .collect();
            if !h.iter().any(|h| *h > 0.0) || !h.iter().any(|h| *h < 0.0) {
                continue;
            }
            let (mut l, mut r) = (vec![], vec![]);
            for j in 0..v.len() {
                let g = (j + 1) % v.len();
                if h[j] >= 0.0 {
                    l.push(v[j]);
                }
                if h[j] <= 0.0 {
                    r.push(v[j]);
                }
                if h[j] * h[g] < 0.0 {
                    let p = pts[v[j]] + (pts[v[g]] - pts[v[j]]) * (h[j] / (h[j] - h[g]));
                    let id = pts.iter().position(|q| q.distance(p) < eps * 2.0).unwrap_or_else(|| {
                        pts.push(p);
                        pts.len() - 1
                    });
                    l.push(id);
                    r.push(id);
                }
            }
            l.dedup();
            r.dedup();
            if l.len() >= 3 && r.len() >= 3 {
                pieces[i - 1] = l;
                pieces.push(r);
                if pieces.len() > PIECES || spent.fetch_add(1, Relaxed) > PIECES_ALL {
                    return Err(());
                }
            }
        }
    }
    if segs.is_empty() {
        return Ok(None);
    }
    // Every piece learns about the points its neighbours put on the common edge.
    for v in &mut pieces {
        let mut out = vec![];
        for i in 0..v.len() {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            out.push(a);
            let (p, q) = (pts[a], pts[b]);
            let mut on: Vec<usize> = (0..pts.len()).filter(|x| *x != a && *x != b && far(pts[*x], p, q) < eps * 2.0).collect();
            on.sort_by(|x, y| pts[*x].distance_squared(p).total_cmp(&pts[*y].distance_squared(p)));
            out.extend(on);
        }
        let mut seen = std::collections::HashSet::new();
        out.retain(|x| seen.insert(*x));
        *v = out;
    }
    let mut owner: Map<(u32, u32), u32> = Map::default();
    for (i, v) in pieces.iter().enumerate() {
        (0..v.len()).for_each(|j| {
            owner.insert((v[j] as u32, v[(j + 1) % v.len()] as u32), i as u32);
        });
    }
    let mut uf = Uf::new(pieces.len());
    for ((a, b), i) in &owner {
        if let Some(j) = owner.get(&(*b, *a)) {
            let (p, q) = (pts[*a as usize], pts[*b as usize]);
            if !covered(p, q, &segs, eps * 3.0) {
                uf.join(*i, *j);
            }
        }
    }
    let mut groups: Map<u32, Vec<usize>> = Map::default();
    (0..pieces.len()).for_each(|i| groups.entry(uf.find(i as u32)).or_default().push(i));
    let mut keys: Vec<u32> = groups.keys().copied().collect();
    keys.sort_unstable();
    let mut out = vec![];
    for g in keys.iter().map(|k| &groups[k]) {
        let size = |v: &[usize]| normal(v, &pts).length();
        let big = g.iter().max_by(|a, b| size(&pieces[**a]).total_cmp(&size(&pieces[**b]))).unwrap();
        let v = &pieces[*big];
        let mid = v.iter().map(|i| pts[*i]).sum::<DVec3>() / v.len() as f64;
        let pn = normal(v, &pts).normalize_or_zero();
        let have: Set<(u32, u32)> =
            g.iter().flat_map(|i| (0..pieces[*i].len()).map(|j| (pieces[*i][j] as u32, pieces[*i][(j + 1) % pieces[*i].len()] as u32)).collect::<Vec<_>>()).collect();
        let mut rim: Vec<(u32, u32)> = have.iter().copied().filter(|e| !have.contains(&(e.1, e.0))).collect();
        rim.sort_unstable();
        let loops: Vec<Vec<u32>> = loops_of(&rim)
            .into_iter()
            .map(|l| {
                let n = l.len();
                let keep = |i: usize| {
                    let (a, p, b) = (pts[l[(i + n - 1) % n] as usize], pts[l[i] as usize], pts[l[(i + 1) % n] as usize]);
                    (l[i] as usize) < k || far(p, a, b) > eps * 2.0
                };
                (0..n).filter(|i| keep(*i)).map(|i| l[i]).collect::<Vec<u32>>()
            })
            .filter(|l| l.len() >= 3)
            .collect();
        let simple = loops.len() == 1 && loops[0].iter().collect::<std::collections::HashSet<_>>().len() == loops[0].len();
        let faces: Vec<Vec<u32>> = if simple {
            loops
        } else if loops.is_empty() {
            continue;
        } else {
            let (x, y) = n.any_orthonormal_pair();
            let two: Vec<Vec2> = pts.iter().map(|p| Vec2::new((*p - c[0]).dot(x) as f32, (*p - c[0]).dot(y) as f32)).collect();
            let up = x.cross(y).dot(n) > 0.0;
            fill_loops(&two, &loops)
                .into_iter()
                .map(|mut f| {
                    if !up {
                        f.reverse();
                    }
                    f
                })
                .collect()
        };
        out.push(Part { faces: faces.iter().map(|f| f.iter().map(|i| pts[*i as usize]).collect()).collect(), mid, n: pn });
    }
    Ok(Some(out))
}

fn side(p: DVec3, n: DVec3, b: &Blade, eps: f32) -> Side {
    let q = p.as_vec3();
    if let Some((_, t, _)) = b.bvh.closest(q, eps * 6.0) {
        let d = b.normal(t).dot(n.as_vec3());
        if d.abs() > 0.99 {
            return if d > 0.0 { Side::Same } else { Side::Opposite };
        }
    }
    if b.bvh.inside(q) { Side::In } else { Side::Out }
}

fn size_eps(l: &[&Mesh]) -> f32 {
    let r = l.iter().filter_map(|m| m.bounds_all()).fold(0f32, |a, (p, q)| a.max(p.abs().max_element()).max(q.abs().max_element()));
    r.max(1e-6) * 3e-6
}

struct Out {
    m: Mesh,
    grid: std::collections::HashMap<(i64, i64, i64), Vec<u32>>,
    eps: f32,
    fresh: Vec<u32>,
}
impl Out {
    fn key(&self, p: Vec3) -> (i64, i64, i64) {
        let q = (p / (self.eps * 8.0)).floor();
        (q.x as i64, q.y as i64, q.z as i64)
    }
    fn put(&mut self, p: Vec3) -> u32 {
        let k = self.key(p);
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    let l = self.grid.get(&(k.0 + x, k.1 + y, k.2 + z));
                    if let Some(v) = l.and_then(|l| l.iter().find(|v| self.m.pos[**v as usize].distance(p) < self.eps * 5.0)) {
                        return *v;
                    }
                }
            }
        }
        let v = self.m.add_vert(p);
        self.grid.entry(k).or_default().push(v);
        self.fresh.push(v);
        v
    }
}

/// How a mesh takes part in a cut.
struct Role<'a> {
    /// Sort the parts into inside and outside?
    sort: bool,
    /// Is this the mesh whose points the result already has?
    own: bool,
    /// Leave out, keep, or keep turned inside out.
    keep: &'a dyn Fn(Side) -> Option<bool>,
}

/// Cuts the listed polygons of `a` by `b` and adds what is kept to `out`.
fn carve(out: &mut Out, a: &Mesh, list: &[u32], b: &Blade, eps: f32, role: &Role) -> Result<Vec<(u32, Side)>, String> {
    let sort = role.sort;
    let spent = AtomicUsize::new(0);
    let work: Vec<(u32, Option<Vec<Part>>, Vec<Side>)> = list
        .par_iter()
        .filter(|p| a.polys[**p as usize].v.len() >= 3)
        .map(|p| {
            let c: Vec<DVec3> = a.polys[*p as usize].v.iter().map(|v| a.pos[*v as usize].as_dvec3()).collect();
            let parts = slice(&c, b, eps as f64, &spent)?;
            let at = |q: DVec3, n: DVec3| if sort { side(q, n, b, eps) } else { Side::Out };
            let s = match &parts {
                Some(l) => l.iter().map(|q| at(q.mid, q.n)).collect(),
                None => {
                    // The middle of a triangle is safely inside, the middle of the corners may not be.
                    let t = a.triangulate(*p as usize);
                    let size = |t: &[usize; 3]| (c[t[1]] - c[t[0]]).cross(c[t[2]] - c[t[0]]).length_squared();
                    let t = t.iter().max_by(|x, y| size(x).total_cmp(&size(y)));
                    let m = t.map(|t| (c[t[0]] + c[t[1]] + c[t[2]]) / 3.0).unwrap_or(c[0]);
                    vec![at(m, a.normal(*p as usize).as_dvec3())]
                }
            };
            Ok((*p, parts, s))
        })
        .collect::<Result<_, ()>>()
        .map_err(|_| TOO_MANY.to_string())?;
    let mut made = vec![];
    for (p, parts, sides) in work {
        let src = &a.polys[p as usize];
        let mut push = |out: &mut Out, v: Vec<u32>, s: Side| {
            let Some(turn) = (role.keep)(s) else { return };
            let mut v = tidy_loop(&v);
            let mut seen = Set::default();
            if v.len() < 3 || !v.iter().all(|x| seen.insert(*x)) {
                return;
            }
            if turn {
                v.reverse();
            }
            let (uv, tag) = if role.own { (src.uv.clone(), src.tag) } else { (vec![], 0) };
            out.m.polys.push(Poly { v, uv, hidden: false, tag, ..src.clone() });
            made.push((out.m.polys.len() as u32 - 1, s));
        };
        match parts {
            None => {
                let v = if role.own { src.v.clone() } else { src.v.iter().map(|v| out.put(a.pos[*v as usize])).collect() };
                push(out, v, sides[0]);
            }
            Some(l) => {
                for (q, s) in l.into_iter().zip(sides) {
                    for f in q.faces {
                        let v = f.iter().map(|p| out.put(p.as_vec3())).collect();
                        push(out, v, s);
                    }
                }
            }
        }
    }
    Ok(made)
}

/// Closes hairline gaps: a point lying on somebody else's open edge becomes a corner of it.
fn stitch(m: &mut Mesh, eps: f32) {
    for _ in 0..3 {
        let have: Set<(u32, u32)> = m.polys.iter().flat_map(|p| (0..p.v.len()).map(|i| (p.v[i], p.v[(i + 1) % p.v.len()])).collect::<Vec<_>>()).collect();
        let open: Vec<(u32, u32)> = have.iter().copied().filter(|e| !have.contains(&(e.1, e.0))).collect();
        let mut ends: Vec<u32> = open.iter().flat_map(|e| [e.0, e.1]).collect();
        ends.sort_unstable();
        ends.dedup();
        ends.sort_by(|a, b| m.pos[*a as usize].x.total_cmp(&m.pos[*b as usize].x));
        let cuts: Map<E, Vec<u32>> = open
            .par_iter()
            .filter_map(|(a, b)| {
                let e = ek(*a, *b);
                let (p, q) = (m.pos[e.0 as usize], m.pos[e.1 as usize]);
                let d = q - p;
                let l2 = d.length_squared();
                let (lo, hi) = (p.min(q) - eps, p.max(q) + eps);
                let from = ends.partition_point(|v| m.pos[*v as usize].x < lo.x);
                let mut on: Vec<(f32, u32)> = ends[from..]
                    .iter()
                    .take_while(|v| m.pos[**v as usize].x <= hi.x)
                    .filter(|v| **v != e.0 && **v != e.1)
                    .filter_map(|v| {
                        let x = m.pos[*v as usize];
                        let t = (x - p).dot(d) / l2.max(1e-30);
                        (t > 0.0 && t < 1.0 && x.distance(p + d * t) < eps && x.distance(p) > eps * 0.2 && x.distance(q) > eps * 0.2).then_some((t, *v))
                    })
                    .collect();
                on.sort_by(|a, b| a.0.total_cmp(&b.0));
                (!on.is_empty()).then(|| (e, on.into_iter().map(|o| o.1).collect::<Vec<u32>>()))
            })
            .collect::<Vec<_>>()
            .into_iter()
            .collect();
        if cuts.is_empty() {
            break;
        }
        let before: Vec<Vec<u32>> = m.polys.iter().map(|p| p.v.clone()).collect();
        crate::ops::insert_on_edges(m, &cuts, &Set::default());
        crate::ops::split_creases(m, &cuts);
        // One polygon must not get the same point twice.
        for (p, old) in m.polys.iter_mut().zip(before) {
            let mut seen = Set::default();
            if p.v.len() != old.len() && !p.v.iter().all(|v| seen.insert(*v)) {
                p.v = old;
            }
        }
    }
}

fn begin(a: &Mesh, eps: f32, list: &[u32]) -> Out {
    let f = a.poly_flags(list);
    let mut m = Mesh { polys: vec![], ..a.clone() };
    m.clear_sel();
    m.polys = a.polys.iter().zip(f).filter(|p| !p.1).map(|p| p.0.clone()).collect();
    let mut o = Out { m, grid: Default::default(), eps, fresh: vec![] };
    for v in 0..a.pos.len() as u32 {
        let k = o.key(a.pos[v as usize]);
        o.grid.entry(k).or_default().push(v);
    }
    o
}
fn finish(mut o: Out, a: &Mesh) -> Mesh {
    let mut used = a.used();
    used.resize(o.m.pos.len(), true);
    stitch(&mut o.m, o.eps * 5.0);
    o.m.pad_maps();
    o.m.drop_orphans(&used);
    o.m.prune_edges();
    o.m
}
fn all(m: &Mesh) -> Vec<u32> {
    (0..m.polys.len() as u32).collect()
}

pub const OPS: &[&str] = &["Union", "Subtract", "Intersect", "Add"];
/// Joins two closed bodies: 0 union, 1 subtract, 2 intersect, 3 add (both stay whole but share the cut).
pub fn boolean(a: &Mesh, b: &Mesh, op: usize) -> Result<Mesh, String> {
    if a.polys.is_empty() || b.polys.is_empty() {
        return Err("Two shapes are needed for this".into());
    }
    let eps = size_eps(&[a, b]);
    let mut o = begin(a, eps, &all(a));
    let first = |s: Side| matches!((op, s), (0, Side::Out | Side::Same) | (1, Side::Out | Side::Opposite) | (2, Side::In | Side::Same) | (3, _)).then_some(false);
    let second = |s: Side| match (op, s) {
        (0, Side::Out) | (2, Side::In) | (3, Side::In | Side::Out) => Some(false),
        (1, Side::In) => Some(true),
        _ => None,
    };
    carve(&mut o, a, &all(a), &Blade::new(b), eps, &Role { sort: true, own: true, keep: &first })?;
    carve(&mut o, b, &all(b), &Blade::new(a), eps, &Role { sort: true, own: false, keep: &second })?;
    if o.m.polys.is_empty() {
        return Err("Nothing would be left over".into());
    }
    Ok(finish(o, a))
}

pub const DRILLS: &[&str] = &["Core", "Tunnel", "Slice", "Stencil"];
/// Uses a closed body as a cookie cutter without closing the cut surface.
pub fn drill(a: &Mesh, list: &[u32], b: &Mesh, mode: usize, mat: u16) -> Result<Mesh, String> {
    if b.polys.is_empty() {
        return Err("A second shape is needed to drill with".into());
    }
    let eps = size_eps(&[a, b]);
    let mut o = begin(a, eps, list);
    let keep = |s: Side| if matches!((mode, s), (0, Side::Out) | (1, Side::In)) { None } else { Some(false) };
    let made = carve(&mut o, a, list, &Blade::new(b), eps, &Role { sort: true, own: true, keep: &keep })?;
    let inside: Vec<u32> = made.iter().filter(|p| p.1 != Side::Out).map(|p| p.0).collect();
    if mode == 3 {
        inside.iter().for_each(|p| o.m.polys[*p as usize].mat = mat);
    }
    if mode >= 2 {
        o.m.sel_p = inside;
    }
    Ok(finish(o, a))
}

/// Cuts along open sheets without removing anything.
pub fn knife(a: &Mesh, list: &[u32], sheets: Vec<[Vec3; 3]>) -> Result<Mesh, String> {
    let eps = size_eps(&[a]);
    let mut o = begin(a, eps, list);
    let n = sheets.len();
    let blade = Blade::from(sheets, vec![0; n]);
    let made = carve(&mut o, a, list, &blade, eps, &Role { sort: false, own: true, keep: &|_| Some(false) })?;
    if !a.sel_p.is_empty() {
        o.m.sel_p = made.iter().map(|p| p.0).collect();
    }
    let fresh: Set<u32> = o.fresh.iter().copied().collect();
    let mut seen = Set::default();
    let mut cut = vec![];
    for p in &o.m.polys {
        for i in 0..p.v.len() {
            let e = ek(p.v[i], p.v[(i + 1) % p.v.len()]);
            if (fresh.contains(&e.0) || fresh.contains(&e.1)) && seen.insert(e) {
                let mid = (o.m.pos[e.0 as usize] + o.m.pos[e.1 as usize]) * 0.5;
                if blade.bvh.closest(mid, eps * 6.0).is_some() {
                    cut.push(e);
                }
            }
        }
    }
    o.m.sel_e = cut;
    Ok(finish(o, a))
}

/// Leaves out points of a path that lie on the straight way between their neighbours, give or take `by`.
pub fn lean(path: &[Vec3], by: f32) -> Vec<Vec3> {
    let (mut out, mut at) = (vec![], 0);
    while at + 1 < path.len() {
        out.push(path[at]);
        // As far ahead as the straight way stays close to everything skipped.
        let fits = |to: usize| {
            let (a, d) = (path[at], path[to] - path[at]);
            path[at + 1..to].iter().all(|p| p.distance(a + d * ((*p - a).dot(d) / d.length_squared().max(1e-30)).clamp(0.0, 1.0)) <= by)
        };
        at = (at + 2..path.len()).take_while(|to| fits(*to)).last().unwrap_or(at + 1);
    }
    out.extend(path.last());
    out
}

/// A curtain hanging along a path, as triangles.
pub fn curtain(path: &[Vec3], dir: Vec3, reach: f32) -> Vec<[Vec3; 3]> {
    let d = dir.normalize_or(Vec3::Y) * reach;
    path.windows(2)
        .filter(|w| w[0].distance(w[1]) > 1e-9)
        .flat_map(|w| {
            let (a, b, c, e) = (w[0] - d, w[1] - d, w[1] + d, w[0] + d);
            [[a, b, c], [a, c, e]]
        })
        .collect()
}

/// A closed bar whose outline is the given flat polygons.
pub fn prism(m: &Mesh, polys: &[u32], dir: Vec3, reach: f32) -> Mesh {
    let d = dir.normalize_or(Vec3::Y) * reach;
    let mut s = crate::ops::extract(m, polys);
    s.crease.clear();
    s.maps.clear();
    if s.polys.is_empty() {
        return s;
    }
    let facing: Vec3 = (0..s.polys.len()).map(|p| s.normal(p) * s.area(p)).sum();
    if facing.dot(d) < 0.0 {
        s.polys.iter_mut().for_each(|p| p.v.reverse());
    }
    let n = s.pos.len() as u32;
    let rim = crate::ops::boundary_edges(&s, &vec![true; s.polys.len()]);
    let low: Vec<Poly> = s.polys.iter().map(|p| Poly { v: p.v.iter().rev().map(|v| v + n).collect(), uv: vec![], ..p.clone() }).collect();
    let pos = s.pos.clone();
    s.pos.iter_mut().for_each(|p| *p += d);
    s.pos.extend(pos.iter().map(|p| *p - d));
    let like = Poly { uv: vec![], v: vec![], ..s.polys[0].clone() };
    s.polys.extend(low);
    rim.iter().for_each(|(a, b)| s.polys.push(Poly { v: vec![*b, *a, a + n, b + n], ..like.clone() }));
    s
}
