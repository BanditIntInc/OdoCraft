//! Bodies as distance fields: rounded joins and rebuilding a surface from even quads.
use crate::cut::Blade;
use crate::mesh::*;
use crate::ops;
use glam::Vec3;
use rayon::prelude::*;

struct Grid {
    n: [usize; 3],
    lo: Vec3,
    h: f32,
}
impl Grid {
    fn at(&self, i: usize, j: usize, k: usize) -> Vec3 {
        self.lo + Vec3::new(i as f32, j as f32, k as f32) * self.h
    }
    fn id(&self, i: usize, j: usize, k: usize) -> usize {
        (k * self.n[1] + j) * self.n[0] + i
    }
}

/// Separate bodies of a mesh.
pub fn shells(m: &Mesh) -> Vec<Vec<u32>> {
    let mut uf = ops::Uf::new(m.pos.len());
    m.polys.iter().for_each(|p| p.v.iter().for_each(|v| uf.join(p.v[0], *v)));
    let mut at: Map<u32, usize> = Map::default();
    let mut out: Vec<Vec<u32>> = vec![];
    for (i, p) in m.polys.iter().enumerate().filter(|p| p.1.v.len() > 2) {
        let r = uf.find(p.v[0]);
        let k = *at.entry(r).or_insert_with(|| {
            out.push(vec![]);
            out.len() - 1
        });
        out[k].push(i as u32);
    }
    out
}

/// Distance to one body at every grid point, exact near the surface; negative inside.
fn field(g: &Grid, b: &Blade, band: f32) -> Vec<f32> {
    let [nx, ny, nz] = g.n;
    // Along each line of the grid, every hit switches between outside and inside.
    let lines = |axis: usize, u: usize, v: usize| -> Vec<Vec<bool>> {
        let count = g.n[axis];
        (0..g.n[u] * g.n[v])
            .into_par_iter()
            .map(|q| {
                let mut o = g.lo;
                // A hair beside the grid, so rays do not run along edges.
                o[u] += ((q % g.n[u]) as f32 + 0.00213) * g.h;
                o[v] += ((q / g.n[u]) as f32 + 0.00371) * g.h;
                o[axis] -= g.h;
                let mut row = vec![false; count];
                let (mut t, mut on, mut i) = (0.0, false, 0usize);
                while let Some(x) = b.bvh.hit(o, Vec3::AXES[axis], t, f32::INFINITY, false) {
                    while i < count && (i + 1) as f32 * g.h < x.t {
                        row[i] = on;
                        i += 1;
                    }
                    on = !on;
                    t = x.t * 1.000_001 + 1e-7;
                }
                row
            })
            .collect()
    };
    let (x, y, z) = (lines(0, 1, 2), lines(1, 0, 2), lines(2, 0, 1));
    (0..nx * ny * nz)
        .into_par_iter()
        .map(|q| {
            let (i, j, k) = (q % nx, q / nx % ny, q / nx / ny);
            let inside = x[k * ny + j][i] as u8 + y[k * nx + i][j] as u8 + z[j * nx + i][k] as u8 >= 2;
            let d = b.bvh.closest(g.at(i, j, k), band).map_or(band, |c| c.0);
            if inside { -d } else { d }
        })
        .collect()
}

/// The smaller of two distances, rounded where they are about equal.
fn soft_min(a: f32, b: f32, r: f32) -> f32 {
    if r <= 0.0 {
        return a.min(b);
    }
    let h = (r - (a - b).abs()).max(0.0) / r;
    a.min(b) - h * h * r * 0.25
}

/// Where inside and outside meet only corner to corner, the net would touch itself.
/// The value nearest to the surface gives way until no such place is left.
fn untangle(g: &Grid, f: &mut [f32]) {
    let [nx, ny, nz] = g.n;
    for _ in 0..12 {
        let mut again = false;
        for k in 0..nz - 1 {
            for j in 0..ny - 1 {
                for i in 0..nx - 1 {
                    let id: [usize; 8] = std::array::from_fn(|q| g.id(i + (q & 1), j + (q >> 1 & 1), k + (q >> 2)));
                    let neg = id.map(|q| f[q] < 0.0);
                    let n = neg.iter().filter(|x| **x).count();
                    if n == 0 || n == 8 {
                        continue;
                    }
                    let joined = |want: bool| {
                        let Some(s) = (0..8).find(|q| neg[*q] == want) else { return true };
                        let (mut seen, mut todo) = (1u8 << s, vec![s]);
                        while let Some(q) = todo.pop() {
                            for r in [q ^ 1, q ^ 2, q ^ 4] {
                                if neg[r] == want && seen >> r & 1 == 0 {
                                    seen |= 1 << r;
                                    todo.push(r);
                                }
                            }
                        }
                        (0..8).all(|q| neg[q] != want || seen >> q & 1 == 1)
                    };
                    let crossed = [(0, 1, 2), (4, 1, 2), (0, 1, 4), (2, 1, 4), (0, 2, 4), (1, 2, 4)]
                        .iter()
                        .find(|(o, a, b)| neg[*o] == neg[o | a | b] && neg[o | a] == neg[o | b] && neg[*o] != neg[o | a])
                        .map(|(o, a, b)| vec![*o, o | a, o | b, o | a | b]);
                    let l = match crossed {
                        Some(l) => l,
                        None if !joined(true) || !joined(false) => (0..8).collect(),
                        None => continue,
                    };
                    let q = l.into_iter().map(|q| id[q]).min_by(|a, b| f[*a].abs().total_cmp(&f[*b].abs())).unwrap();
                    f[q] = if f[q] < 0.0 { 1.0 } else { -1.0 } * g.h * 0.02;
                    again = true;
                }
            }
        }
        if !again {
            break;
        }
    }
}

/// Turns the zero level of a field into quads, one point per crossed cell.
fn nets(g: &Grid, f: &mut [f32]) -> Mesh {
    untangle(g, f);
    let [nx, ny, nz] = g.n;
    let mut m = Mesh::default();
    let mut cell = vec![u32::MAX; nx * ny * nz];
    for k in 0..nz - 1 {
        for j in 0..ny - 1 {
            for i in 0..nx - 1 {
                let c: [f32; 8] = std::array::from_fn(|q| f[g.id(i + (q & 1), j + (q >> 1 & 1), k + (q >> 2))]);
                let neg = c.iter().filter(|x| **x < 0.0).count();
                if neg == 0 || neg == 8 {
                    continue;
                }
                let (mut s, mut n) = (Vec3::ZERO, 0.0);
                for a in 0..8usize {
                    for b in [1, 2, 4] {
                        if a & b == 0 && (c[a] < 0.0) != (c[a | b] < 0.0) {
                            let p = |q: usize| Vec3::new((q & 1) as f32, (q >> 1 & 1) as f32, (q >> 2) as f32);
                            s += p(a).lerp(p(a | b), c[a] / (c[a] - c[a | b]));
                            n += 1.0;
                        }
                    }
                }
                cell[g.id(i, j, k)] = m.add_vert(g.at(i, j, k) + s / n * g.h);
            }
        }
    }
    let ways = [([1, 0, 0], [0, 1, 0], [0, 0, 1]), ([0, 1, 0], [0, 0, 1], [1, 0, 0]), ([0, 0, 1], [1, 0, 0], [0, 1, 0])];
    for k in 1..nz - 1 {
        for j in 1..ny - 1 {
            for i in 1..nx - 1 {
                let a = f[g.id(i, j, k)] < 0.0;
                for (d, u, v) in ways {
                    if a == (f[g.id(i + d[0], j + d[1], k + d[2])] < 0.0) {
                        continue;
                    }
                    let c = |x: usize, y: usize| cell[g.id(i - u[0] * x - v[0] * y, j - u[1] * x - v[1] * y, k - u[2] * x - v[2] * y)];
                    let mut q = vec![c(1, 1), c(0, 1), c(0, 0), c(1, 0)];
                    if !a {
                        q.reverse();
                    }
                    if q.iter().all(|v| *v != u32::MAX) {
                        m.polys.push(Poly { v: q, ..Default::default() });
                    }
                }
            }
        }
    }
    m
}

fn grid(l: &[&Mesh], h: f32, pad: f32) -> Result<Grid, String> {
    if !h.is_finite() || h <= 0.0 {
        return Err("This shape has no usable size to work on".into());
    }
    let (mut a, mut b) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for (x, y) in l.iter().filter_map(|m| m.bounds_all()) {
        a = a.min(x);
        b = b.max(y);
    }
    if !a.is_finite() {
        return Err("Two shapes are needed for this".into());
    }
    let pad = pad + h * 2.5;
    let n = ((b - a + pad * 2.0) / h).ceil() + 1.0;
    // Sizes beyond what numbers can hold give "not a number", which is never below the limit.
    if !n.is_finite() || n.x * n.y * n.z > 9e6 {
        return Err("That is too fine for this shape; use a coarser setting".into());
    }
    Ok(Grid { n: [n.x as usize, n.y as usize, n.z as usize], lo: a - pad, h })
}

/// Joins bodies with a rounded seam: 0 union, 1 subtract, 2 intersect.
pub fn fuse(a: &Mesh, b: &Mesh, op: usize, round: f32, detail: usize) -> Result<Mesh, String> {
    if a.polys.is_empty() || b.polys.is_empty() {
        return Err("Two shapes are needed for this".into());
    }
    let (lo, hi) = [a, b].iter().filter_map(|m| m.bounds_all()).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |x, y| (x.0.min(y.0), x.1.max(y.1)));
    let h = (hi - lo).max_element().max(1e-6) / detail.clamp(8, 200) as f32;
    let g = grid(&[a, b], h, round * 0.3)?;
    let band = h * 3.0 + round;
    let body = |m: &Mesh, r: f32| -> Result<Vec<f32>, String> {
        let mut all: Option<Vec<f32>> = None;
        for s in shells(m) {
            let f = field(&g, &Blade::new(&ops::extract(m, &s)), band);
            all = Some(match all {
                None => f,
                Some(x) => x.into_iter().zip(f).map(|(a, b)| soft_min(a, b, r)).collect(),
            });
        }
        all.ok_or_else(|| "Two shapes are needed for this".to_string())
    };
    let (fa, fb) = (body(a, 0.0)?, body(b, if op == 0 { round } else { 0.0 })?);
    let mut f: Vec<f32> = fa
        .into_iter()
        .zip(fb)
        .map(|(a, b)| match op {
            0 => soft_min(a, b, round),
            1 => -soft_min(-a, b, round),
            _ => -soft_min(-a, -b, round),
        })
        .collect();
    let mut m = nets(&g, &mut f);
    if m.polys.is_empty() {
        return Err("Nothing would be left over".into());
    }
    even(&mut m, 2, |p| settle(&g, &f, p));
    Ok(m)
}

/// Joins many bodies with rounded seams: role 1 forms the body, 2 is cut out of it, 3 keeps only what it shares.
pub fn fuse_all(parts: &[(Mesh, u8)], round: f32, detail: usize) -> Result<Mesh, String> {
    if !parts.iter().any(|p| p.1 == 1) {
        return Err("One mesh has to form the body".into());
    }
    let (lo, hi) = parts.iter().filter_map(|m| m.0.bounds_all()).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |x, y| (x.0.min(y.0), x.1.max(y.1)));
    let h = (hi - lo).max_element().max(1e-6) / detail.clamp(8, 200) as f32;
    let all: Vec<&Mesh> = parts.iter().map(|p| &p.0).collect();
    let g = grid(&all, h, round * 0.3)?;
    let band = h * 3.0 + round;
    let body = |role: u8| -> Result<Option<Vec<f32>>, String> {
        let mut all: Option<Vec<f32>> = None;
        for (m, _) in parts.iter().filter(|p| p.1 == role) {
            let shs = shells(m);
            if shs.is_empty() {
                return Err("Two shapes are needed for this".to_string());
            }
            for s in shs {
                let f = field(&g, &Blade::new(&ops::extract(m, &s)), band);
                all = Some(match all {
                    None => f,
                    Some(x) => x.into_iter().zip(f).map(|(a, b)| soft_min(a, b, round)).collect(),
                });
            }
        }
        Ok(all)
    };
    let mut f = body(1)?.unwrap_or_default();
    if let Some(cut) = body(2)? {
        f.iter_mut().zip(cut).for_each(|(a, b)| *a = -soft_min(-*a, b, round));
    }
    if let Some(keep) = body(3)? {
        f.iter_mut().zip(keep).for_each(|(a, b)| *a = -soft_min(-*a, -b, round));
    }
    let mut m = nets(&g, &mut f);
    if m.polys.is_empty() {
        return Err("Nothing would be left over".into());
    }
    even(&mut m, 2, |p| settle(&g, &f, p));
    Ok(m)
}

/// Pulls a point onto the zero level.
fn settle(g: &Grid, f: &[f32], mut p: Vec3) -> Vec3 {
    let top = Vec3::new(g.n[0] as f32, g.n[1] as f32, g.n[2] as f32) - 1.001;
    let val = |p: Vec3| {
        let q = ((p - g.lo) / g.h).clamp(Vec3::ZERO, top);
        let i = q.floor();
        let t = q - i;
        let (x, y, z) = (i.x as usize, i.y as usize, i.z as usize);
        let c = |a: usize, b: usize, c: usize| f[g.id(x + a, y + b, z + c)];
        let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let row = |b: usize, d: usize| l(c(0, b, d), c(1, b, d), t.x);
        l(l(row(0, 0), row(1, 0), t.y), l(row(0, 1), row(1, 1), t.y), t.z)
    };
    for _ in 0..2 {
        let e = g.h * 0.5;
        let d = Vec3::from_array(std::array::from_fn(|i| val(p + Vec3::AXES[i] * e) - val(p - Vec3::AXES[i] * e))) / (2.0 * e);
        p -= (d * (val(p) / d.length_squared().max(0.05))).clamp_length_max(g.h);
    }
    p
}

/// Spreads points evenly while `hold` keeps them on the surface.
fn even(m: &mut Mesh, rounds: usize, hold: impl Fn(Vec3) -> Vec3 + Sync) {
    let t = m.topo();
    for _ in 0..rounds {
        let old = &m.pos;
        let new: Vec<Vec3> = (0..old.len())
            .into_par_iter()
            .map(|i| {
                let n = &t.vverts[i];
                if n.is_empty() {
                    return old[i];
                }
                let c = n.iter().map(|v| old[*v as usize]).sum::<Vec3>() / n.len() as f32;
                hold(old[i].lerp(c, 0.5))
            })
            .collect();
        m.pos = new;
    }
}

/// Covers a closed body with a fresh net of about `count` quads.
pub fn retopo(m: &Mesh, count: usize, sharp: f32) -> Result<Mesh, String> {
    let all: Vec<u32> = (0..m.polys.len() as u32).filter(|p| m.polys[*p as usize].v.len() > 2).collect();
    if all.is_empty() {
        return Err("There are no polygons yet".into());
    }
    let t = m.topo();
    if t.epolys.iter().any(|e| e.len() == 1) {
        return Err("This needs a closed shape. Close the holes first".into());
    }
    let area: f32 = all.iter().map(|p| m.area(*p as usize)).sum();
    if area <= 0.0 {
        return Err("This shape has no area to cover".into());
    }
    // The net crosses slanted parts a little more often than flat ones.
    let h = (area / count.max(6) as f32 * 1.35).sqrt();
    let g = grid(&[m], h, 0.0)?;
    let b = Blade::new(m);
    let mut f: Option<Vec<f32>> = None;
    for s in shells(m) {
        let x = field(&g, &Blade::new(&ops::extract(m, &s)), h * 3.0);
        f = Some(match f {
            None => x,
            Some(f) => f.into_iter().zip(x).map(|(a, b)| a.min(b)).collect(),
        });
    }
    let mut o = nets(&g, &mut f.unwrap());
    if o.polys.is_empty() {
        return Err("The parts are too thin for so few polygons; ask for more".into());
    }
    even(&mut o, 12, |p| b.bvh.closest(p, f32::INFINITY).map_or(p, |c| c.2));
    if sharp > 0.0 {
        // Points near a hard edge of the original move onto it.
        let c = sharp.to_radians().cos();
        let hard: Vec<(Vec3, Vec3)> = t
            .edges
            .iter()
            .enumerate()
            .filter(|(i, _)| matches!(t.epolys[*i][..], [a, b] if m.normal(a as usize).dot(m.normal(b as usize)) < c))
            .map(|(_, e)| (m.pos[e.0 as usize], m.pos[e.1 as usize]))
            .collect();
        o.pos.par_iter_mut().for_each(|p| {
            let mut best = (h * 0.62, *p);
            for (a, b) in &hard {
                let d = *b - *a;
                let q = *a + d * ((*p - *a).dot(d) / d.length_squared().max(1e-20)).clamp(0.0, 1.0);
                if q.distance(*p) < best.0 {
                    best = (q.distance(*p), q);
                }
            }
            *p = best.1;
        });
        // Where three or more hard edges meet, the nearest point takes the corner itself.
        let mut meet: std::collections::HashMap<[u32; 3], usize> = Default::default();
        hard.iter().flat_map(|e| [e.0, e.1]).for_each(|p| *meet.entry(p.to_array().map(f32::to_bits)).or_default() += 1);
        for (c, _) in meet.into_iter().filter(|c| c.1 >= 3) {
            let c = Vec3::from_array(c.map(f32::from_bits));
            if let Some(p) = o.pos.iter_mut().min_by(|a, b| a.distance_squared(c).total_cmp(&b.distance_squared(c))).filter(|p| p.distance(c) < h) {
                *p = c;
            }
        }
    }
    for i in 0..o.polys.len() {
        if let Some((_, t, _)) = b.bvh.closest(o.poly_center(i), f32::INFINITY) {
            let l = &m.polys[b.poly[t as usize] as usize];
            (o.polys[i].mat, o.polys[i].part, o.polys[i].subd) = (l.mat, l.part, l.subd);
        }
    }
    Ok(o)
}
