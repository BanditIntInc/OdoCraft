//! Tools that bring parts into line: on a circle, an arc or a polygon, on a line or a curve,
//! onto a clicked part, and down to the ground. Also the bend along a spine.
use crate::mesh::*;
use crate::ops;
use crate::tools::*;
use glam::{Mat4, Quat, Vec3};
use std::f32::consts::{PI, TAU};

pub const NRM: [&str; 3] = ["nrx", "nry", "nrz"];
pub const SPINE: [&str; 3] = ["spx", "spy", "spz"];

/// Points around a turned axis: what lies along the spine is laid on a circle whose arc is as long as the spine,
/// what lies past its end goes on straight.
pub fn bend(q: Vec3, w: f32, base: Vec3, spine: Vec3, axis: Vec3, angle: f32) -> Vec3 {
    let (len2, a) = (spine.length_squared(), axis.normalize_or_zero());
    let side = spine.cross(a);
    if angle.abs() < 1e-6 || len2 < 1e-18 || side.length_squared() < len2 * 1e-8 {
        return q;
    }
    let t = ((q - base).dot(spine) / len2 * w).clamp(0.0, 1.0);
    let hub = base + side / angle;
    hub + Quat::from_axis_angle(a, -angle * t) * (q - spine * t - hub)
}

/// Points in the order they are joined, and whether they close. Nothing when they fork or fall apart.
fn chain(verts: &[u32], edges: &[E]) -> Option<(Vec<u32>, bool)> {
    let mut nb: Map<u32, Vec<u32>> = Map::default();
    for e in edges {
        nb.entry(e.0).or_default().push(e.1);
        nb.entry(e.1).or_default().push(e.0);
    }
    if verts.len() < 2 || nb.len() != verts.len() || nb.values().any(|l| l.len() > 2) {
        return None;
    }
    let ends: Vec<u32> = verts.iter().copied().filter(|v| nb.get(v).is_some_and(|l| l.len() == 1)).collect();
    let mut out = vec![*ends.iter().min().unwrap_or(&verts[0])];
    let mut last = u32::MAX;
    while out.len() < verts.len() {
        let v = *out.last().unwrap();
        let n = *nb.get(&v)?.iter().find(|w| **w != last && **w != out[0])?;
        last = v;
        out.push(n);
    }
    Some((out, ends.is_empty()))
}

/// What is brought into line together: the points, in order if they have one, and those they enclose.
struct Ring {
    v: Vec<u32>,
    order: Option<bool>,
    inside: Vec<u32>,
}
fn rings(m: &Mesh, verts: &[u32], mode: Mode) -> Vec<Ring> {
    let t = m.topo();
    let f = m.vert_flags(verts);
    let border: Option<Vec<E>> = (mode.comp() == Mode::Poly && !m.sel_p.is_empty()).then(|| {
        let s = m.poly_flags(&m.sel_p);
        t.edges.iter().zip(&t.epolys).filter(|(_, p)| p.iter().filter(|p| s[**p as usize]).count() == 1).map(|e| *e.0).collect()
    });
    let mut l: Vec<Vec<u32>> = ops::clusters(m, mode).into_iter().filter(|c| c.len() > 2).collect();
    if l.is_empty() {
        l = vec![verts.to_vec()];
    }
    l.into_iter()
        .map(|c| {
            let own = m.vert_flags(&c);
            let edges: Vec<E> = match (&border, mode.comp()) {
                (Some(b), _) => b.iter().copied().filter(|e| own[e.0 as usize] && own[e.1 as usize]).collect(),
                (_, Mode::Edge) if !m.sel_e.is_empty() => m.sel_e.iter().copied().filter(|e| own[e.0 as usize]).collect(),
                _ => t.edges.iter().copied().filter(|e| f[e.0 as usize] && f[e.1 as usize] && own[e.0 as usize]).collect(),
            };
            let (v, inside): (Vec<u32>, Vec<u32>) = if border.is_some() {
                let mut on = vec![false; m.pos.len()];
                edges.iter().for_each(|e| (on[e.0 as usize], on[e.1 as usize]) = (true, true));
                c.into_iter().partition(|v| on[*v as usize])
            } else {
                (c, vec![])
            };
            match chain(&v, &edges) {
                Some((v, closed)) => Ring { v, order: Some(closed), inside },
                None => Ring { v, order: None, inside },
            }
        })
        .collect()
}
/// The direction a set of points faces.
fn facing(p: &[Vec3], c: Vec3, closed: bool) -> Vec3 {
    let n: Vec3 = if closed {
        (0..p.len()).map(|i| (p[i] - c).cross(p[(i + 1) % p.len()] - c)).sum()
    } else {
        let mut n = Vec3::ZERO;
        for (i, a) in p.iter().enumerate() {
            for b in &p[i + 1..p.len().min(i + 40)] {
                let x = (*a - c).cross(*b - c);
                n += if x.dot(n) < 0.0 { -x } else { x };
            }
        }
        n
    };
    n.normalize_or(Vec3::Y)
}
/// The two points furthest apart, roughly: enough to tell the ends of a row.
fn ends(p: &[Vec3]) -> (usize, usize) {
    let c = p.iter().sum::<Vec3>() / p.len().max(1) as f32;
    let far = |o: Vec3| (0..p.len()).max_by(|a, b| p[*a].distance_squared(o).total_cmp(&p[*b].distance_squared(o))).unwrap_or(0);
    let a = far(c);
    (a, far(p[a]))
}
/// Sorts a row that has no order of its own by its long direction.
fn in_row(m: &Mesh, r: &Ring) -> Vec<u32> {
    if r.order == Some(false) {
        return r.v.clone();
    }
    let p: Vec<Vec3> = r.v.iter().map(|v| m.pos[*v as usize]).collect();
    let (a, b) = ends(&p);
    let mut l: Vec<(f32, u32)> = r.v.iter().zip(&p).map(|(v, q)| ((*q - p[a]).dot(p[b] - p[a]), *v)).collect();
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    l.into_iter().map(|x| x.1).collect()
}

/// Circle, arc, or polygon with a number of sides.
pub fn radial(m: &Mesh, verts: &[u32], mode: Mode, p: &Params) -> Vec<(u32, Vec3)> {
    let mut out = vec![];
    for r in rings(m, verts, mode) {
        if r.v.len() < 3 {
            continue;
        }
        let at = |v: &u32| m.pos[*v as usize];
        let flat = p.b("flat");
        let mut new: Vec<(u32, Vec3)> = vec![];
        let (o, n);
        if p.u("mode") == 1 {
            // An arc between the two ends, bulging to where the points lie now.
            let row = in_row(m, &r);
            let (a, b) = (at(&row[0]), at(row.last().unwrap()));
            let mid = (a + b) * 0.5;
            let l = (b - a).normalize_or(Vec3::X);
            let c = row.iter().map(at).sum::<Vec3>() / row.len() as f32;
            let up = (c - mid).reject_from_normalized(l).try_normalize().unwrap_or_else(|| l.any_orthonormal_vector());
            (o, n) = (mid, l.cross(up));
            let full = p.f("arc").clamp(0.1, 359.0).to_radians();
            let rad = a.distance(b) * 0.5 / (full * 0.5).sin();
            let hub = mid - up * rad * (full * 0.5).cos();
            for (i, v) in row.iter().enumerate() {
                let t = if p.b("even") { i as f32 / (row.len() - 1) as f32 } else { ((at(v) - a).dot(l) / a.distance(b).max(1e-12)).clamp(0.0, 1.0) };
                let g = full * (t - 0.5);
                new.push((*v, hub + (up * g.cos() + l * g.sin()) * rad + n * if flat { 0.0 } else { (at(v) - o).dot(n) }));
            }
        } else {
            let pts: Vec<Vec3> = r.v.iter().map(at).collect();
            let c = pts.iter().sum::<Vec3>() / pts.len() as f32;
            (o, n) = (c, facing(&pts, c, r.order == Some(true)));
            let (x, y) = n.any_orthonormal_pair();
            let k = pts.len() as f32;
            let rad = if p.f("size") > 0.0 { p.f("size") } else { pts.iter().map(|q| (*q - c).reject_from_normalized(n).length()).sum::<f32>() / k };
            let turn = |q: Vec3| (q - c).dot(y).atan2((q - c).dot(x));
            let mut l: Vec<(u32, f32)> = r.v.iter().map(|v| (*v, turn(at(v)))).collect();
            let mut first = l.iter().map(|x| x.1).fold(f32::INFINITY, f32::min);
            if p.b("even") {
                let step = TAU / k;
                if r.order == Some(true) {
                    // Along the outline; it may run either way round.
                    let wrap = |a: f32| (a + PI).rem_euclid(TAU) - PI;
                    let all: f32 = (0..l.len()).map(|i| wrap(l[(i + 1) % l.len()].1 - l[i].1)).sum();
                    let dir = if all < 0.0 { -step } else { step };
                    // The mean turn away from an even ring, taken round the circle.
                    let (s, q) = l.iter().enumerate().map(|(i, a)| (a.1 - i as f32 * dir).sin_cos()).fold((0.0, 0.0), |t, a| (t.0 + a.0, t.1 + a.1));
                    first = s.atan2(q);
                    l.iter_mut().enumerate().for_each(|(i, a)| a.1 = first + i as f32 * dir);
                } else {
                    l.sort_by(|a, b| a.1.total_cmp(&b.1));
                    first = l.iter().enumerate().map(|(i, a)| a.1 - i as f32 * step).sum::<f32>() / k;
                    l.iter_mut().enumerate().for_each(|(i, a)| a.1 = first + i as f32 * step);
                }
            }
            let own = p.f("angle").to_radians();
            let sides = p.i("side").max(3) as f32;
            for (v, a) in l {
                let mut q = rad;
                if p.u("mode") == 2 {
                    // Distance to the straight side at this turn, corners on the circle.
                    q *= (PI / sides).cos() / ((a - first + 1e-5).rem_euclid(TAU / sides) - 1e-5 - PI / sides).cos();
                }
                let (s, k) = (a + own).sin_cos();
                new.push((v, c + (x * k + y * s) * q + n * if flat { 0.0 } else { (at(&v) - c).dot(n) }));
            }
        }
        // Points inside follow evenly.
        if !r.inside.is_empty() {
            let t = m.topo();
            let mut pos = m.pos.clone();
            new.iter().for_each(|(v, q)| pos[*v as usize] = *q);
            if flat {
                for v in &r.inside {
                    let q = pos[*v as usize];
                    pos[*v as usize] = q - n * (q - o).dot(n);
                }
            }
            for _ in 0..p.u("smooth") {
                let l: Vec<Vec3> = r.inside.iter().map(|v| t.vverts[*v as usize].iter().map(|w| pos[*w as usize]).sum::<Vec3>() / t.vverts[*v as usize].len().max(1) as f32).collect();
                r.inside.iter().zip(l).for_each(|(v, q)| pos[*v as usize] = q);
            }
            new.extend(r.inside.iter().map(|v| (*v, pos[*v as usize])));
        }
        out.extend(new);
    }
    mixed(m, out, p.f("mix"))
}
/// A straight line or a soft curve between the ends of every row.
pub fn linear(m: &Mesh, verts: &[u32], mode: Mode, p: &Params) -> Vec<(u32, Vec3)> {
    let mut out = vec![];
    for r in rings(m, verts, mode) {
        if r.v.len() < 3 {
            continue;
        }
        let row = in_row(m, &r);
        let pts: Vec<Vec3> = row.iter().map(|v| m.pos[*v as usize]).collect();
        let k = pts.len();
        let (mut a, mut b) = (pts[0], pts[k - 1]);
        let d0 = b - a;
        let mid = (a + b) * 0.5;
        (a, b) = (mid + (a - mid) * p.f("len"), mid + (b - mid) * p.f("len"));
        let d = b - a;
        let (ta, tb) = ((pts[1] - pts[0]).normalize_or_zero() * d.length(), (pts[k - 1] - pts[k - 2]).normalize_or_zero() * d.length());
        let n = facing(&pts, mid, false);
        for (i, v) in row.iter().enumerate() {
            let t = if p.b("even") { i as f32 / (k - 1) as f32 } else { ((pts[i] - pts[0]).dot(d0) / d0.length_squared().max(1e-20)).clamp(0.0, 1.0) };
            let mut q = a + d * t;
            if p.u("mode") == 1 {
                let (t2, t3) = (t * t, t * t * t);
                q = a * (2.0 * t3 - 3.0 * t2 + 1.0) + ta * (t3 - 2.0 * t2 + t) + b * (3.0 * t2 - 2.0 * t3) + tb * (t3 - t2);
                if p.b("flat") {
                    let l = a + d * t;
                    q -= n * (q - l).dot(n);
                }
            }
            out.push((*v, q));
        }
    }
    mixed(m, out, p.f("mix"))
}
fn mixed(m: &Mesh, l: Vec<(u32, Vec3)>, k: f32) -> Vec<(u32, Vec3)> {
    l.into_iter().map(|(v, q)| (v, m.pos[v as usize].lerp(q, k))).collect()
}

/// Which separate body every point belongs to.
fn bodies(m: &Mesh) -> Vec<u32> {
    let mut uf = ops::Uf::new(m.pos.len());
    m.polys.iter().for_each(|p| p.v.iter().for_each(|v| uf.join(p.v[0], *v)));
    m.curves.iter().for_each(|c| c.v.iter().for_each(|v| uf.join(c.v[0], *v)));
    (0..m.pos.len() as u32).map(|v| uf.find(v)).collect()
}
/// Average direction of the polygons between these points, or of those around them.
fn normal_of(m: &Mesh, v: &[u32]) -> Vec3 {
    let f = m.vert_flags(v);
    let sum = |all: bool| -> Vec3 {
        let l = m.polys.iter().enumerate().filter(|(_, p)| if all { p.v.iter().all(|v| f[*v as usize]) } else { p.v.iter().any(|v| f[*v as usize]) });
        l.map(|(i, _)| m.normal(i) * m.area(i)).sum()
    };
    sum(true).try_normalize().or_else(|| sum(false).try_normalize()).unwrap_or(Vec3::Y)
}
fn middle(m: &Mesh, v: &[u32]) -> Vec3 {
    m.bounds(v).map(|(a, b)| (a + b) * 0.5).unwrap_or_default()
}
fn nearest_axis(n: Vec3) -> Vec3 {
    let i = (0..3).max_by(|a, b| n[*a].abs().total_cmp(&n[*b].abs())).unwrap();
    Vec3::AXES[i] * if n[i] < 0.0 { -1.0 } else { 1.0 }
}

/// Moves or turns selected parts to a clicked one.
pub fn quick(m: &Mesh, verts: &[u32], mode: Mode, p: &Params) -> Vec<(u32, Vec3)> {
    let body = bodies(m);
    let groups: Vec<Vec<u32>> = match p.u("sel") {
        0 => ops::clusters(m, mode),
        1 => {
            let mut l: std::collections::BTreeMap<u32, Vec<u32>> = Default::default();
            verts.iter().for_each(|v| l.entry(body[*v as usize]).or_default().push(*v));
            l.into_values().collect()
        }
        _ => vec![verts.to_vec()],
    };
    let mut out = vec![];
    let mut done = vec![false; m.pos.len()];
    for g in groups {
        let (c, own) = (middle(m, &g), normal_of(m, &g));
        let (to, n) = match p.u("tgt") {
            0 => (p.v3(CEN), p.v3(NRM).normalize_or(Vec3::Y)),
            1 => (c, nearest_axis(own)),
            _ => (Vec3::ZERO, Vec3::Y),
        };
        let flat = p.b("flat") || p.u("tgt") == 1;
        let ax = p.u("axis");
        let turn = p.u("mode") == 1;
        let q = if turn { arc(own, n) } else { Quat::IDENTITY };
        let hub = if p.b("tcen") { to } else { c };
        let place = |v: Vec3| {
            if turn {
                return hub + q * (v - hub);
            }
            v + if ax == 0 { to - c } else { Vec3::AXES[ax - 1] * (to - c) }
        };
        let level = |v: Vec3| {
            if turn || ax == 0 {
                let o = if turn { hub + q * (c - hub) } else { to };
                return v - n * (v - o).dot(n);
            }
            let mut v = v;
            v[ax - 1] = to[ax - 1];
            v
        };
        for v in &g {
            let x = place(m.pos[*v as usize]);
            if !std::mem::replace(&mut done[*v as usize], true) {
                out.push((*v, if flat { level(x) } else { x }));
            }
        }
        if p.b("conn") {
            let mine: Set<u32> = g.iter().map(|v| body[*v as usize]).collect();
            for v in 0..m.pos.len() as u32 {
                if mine.contains(&body[v as usize]) && !done[v as usize] && !verts.contains(&v) {
                    done[v as usize] = true;
                    out.push((v, place(m.pos[v as usize])));
                }
            }
        }
    }
    out
}
/// The shortest turn from one direction to another, also between opposite ones.
pub fn arc(a: Vec3, b: Vec3) -> Quat {
    if a.dot(b) < -0.99999 { Quat::from_axis_angle(a.any_orthonormal_vector(), PI) } else { Quat::from_rotation_arc(a, b) }
}

/// Sets geometry on the ground of the scene. `home` leads from the mesh into the scene.
pub fn ground(m: &Mesh, mode: Mode, p: &Params, home: Mat4) -> Vec<(u32, Vec3)> {
    let picked = m.sel_count(mode) > 0;
    let sel = m.work_verts(mode);
    let mut v: Vec<u32> = (0..m.pos.len() as u32).collect();
    if p.b("only") && picked {
        let (body, f) = (bodies(m), m.vert_flags(&sel));
        let mine: Set<u32> = sel.iter().map(|v| body[*v as usize]).collect();
        v.retain(|v| if p.b("conn") { mine.contains(&body[*v as usize]) } else { f[*v as usize] });
    }
    let mut l: Vec<Vec3> = v.iter().map(|v| home.transform_point3(m.pos[*v as usize])).collect();
    if l.is_empty() {
        return vec![];
    }
    if p.u("mode") == 2 && picked {
        // The selected side comes to lie level, facing up or down, whichever is closer.
        let n = home.inverse().transpose().transform_vector3(normal_of(m, &sel)).normalize_or(Vec3::Y);
        let q = arc(n, if n.y < 0.0 { -Vec3::Y } else { Vec3::Y });
        let c = home.transform_point3(middle(m, &sel));
        l.iter_mut().for_each(|x| *x = c + q * (*x - c));
    }
    let (a, b) = l.iter().fold((l[0], l[0]), |(a, b), x| (a.min(*x), b.max(*x)));
    let mut d = Vec3::new(0.0, -a.y, 0.0);
    if p.u("mode") == 1 {
        (d.x, d.z) = (-(a.x + b.x) * 0.5, -(a.z + b.z) * 0.5);
    }
    let back = home.inverse();
    v.into_iter().zip(l).map(|(v, x)| (v, back.transform_point3(x + d))).collect()
}
