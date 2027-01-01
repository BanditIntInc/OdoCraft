//! Texture maps: projecting, unwrapping, packing, and keeping them alive through edits.
use crate::bvh::{Bvh, bary};
use crate::mesh::*;
use crate::ops::Uf;
use glam::{DVec2, Vec2, Vec3};

/// Fills in what an edit left open: texture positions of new corners and weights of new points.
pub fn carry(base: &Mesh, m: &mut Mesh) {
    m.pad_maps();
    let maps = m.maps.iter().any(|k| k.val.iter().any(|x| x.is_nan()));
    // Entries of corners a polygon no longer has only take up room.
    for p in m.polys.iter_mut().filter(|p| p.uv.len() > p.v.len()) {
        if let Some(l) = p.uvs() {
            p.set_uvs(&l);
        }
    }
    let uvs = base.has_uv() && m.polys.iter().any(|p| p.v.len() > 2 && p.uvs().is_none());
    if !maps && !uvs {
        return;
    }
    let (mut tris, mut from) = (vec![], vec![]);
    for (i, p) in base.polys.iter().enumerate() {
        for t in base.triangulate(i) {
            tris.push(t.map(|k| base.pos[p.v[k] as usize]));
            from.push((i as u32, t.map(|k| p.v[k])));
        }
    }
    if tris.is_empty() {
        m.maps.iter_mut().for_each(|k| k.val.iter_mut().filter(|x| x.is_nan()).for_each(|x| *x = 0.0));
        return;
    }
    let b = Bvh::build(&tris);
    if maps {
        for v in 0..m.pos.len() {
            if !m.maps.iter().any(|k| k.val[v].is_nan()) {
                continue;
            }
            let Some((_, t, q)) = b.closest(m.pos[v], f32::INFINITY) else { continue };
            let [x, y, z] = tris[t as usize];
            let w = bary(q, x, y, z);
            for k in m.maps.iter_mut().filter(|k| k.val[v].is_nan()) {
                k.val[v] = (0..3).map(|i| base.weight(&k.name, from[t as usize].1[i] as usize) * w[i]).sum();
            }
        }
    }
    if uvs {
        for i in 0..m.polys.len() {
            if m.polys[i].v.len() < 3 || m.polys[i].uvs().is_some() {
                continue;
            }
            let Some((_, t, _)) = b.closest(m.poly_center(i), f32::INFINITY) else { continue };
            let (p, v) = from[t as usize];
            let l: Option<Vec<Vec2>> = v.iter().map(|v| base.polys[p as usize].uv_of(*v)).collect();
            let Some(l) = l else { continue };
            let [x, y, z] = tris[t as usize];
            let new: Vec<Vec2> = m.polys[i]
                .v
                .iter()
                .map(|v| {
                    m.polys[i].uv_of(*v).unwrap_or_else(|| {
                        let w = bary(m.pos[*v as usize], x, y, z);
                        l[0] * w[0] + l[1] * w[1] + l[2] * w[2]
                    })
                })
                .collect();
            m.polys[i].set_uvs(&new);
        }
    }
}

pub const WAYS: &[&str] = &["Planar", "Cubic", "Cylindrical", "Spherical", "Atlas", "Unwrap"];

/// Lays the listed polygons onto the texture.
pub fn project(m: &mut Mesh, list: &[u32], way: usize, axis: usize) -> Result<(), String> {
    let verts: Vec<u32> = list.iter().flat_map(|p| m.polys[*p as usize].v.clone()).collect();
    let (lo, hi) = m.bounds(&verts).ok_or("There are no polygons yet")?;
    let mid = (lo + hi) * 0.5;
    let size = (hi - lo).max_element().max(1e-9);
    // Looking against the axis; up stays up where that means something.
    let flat = |p: Vec3, a: usize, neg: bool| {
        let q = (p - mid) / size;
        let s = if neg { -1.0 } else { 1.0 };
        match a {
            0 => Vec2::new(-q.z * s, q.y),
            1 => Vec2::new(q.x, -q.z * s),
            _ => Vec2::new(q.x * s, q.y),
        }
    };
    match way {
        4 => return atlas(m, list),
        5 => return unwrap(m, list),
        _ => {}
    }
    for &p in list {
        let n = m.normal(p as usize);
        let c: Vec<Vec3> = m.polys[p as usize].v.iter().map(|v| m.pos[*v as usize]).collect();
        let uv: Vec<Vec2> = match way {
            0 => c.iter().map(|q| flat(*q, axis, false) + 0.5).collect(),
            1 => {
                let d = n.abs();
                let a = if d.y >= d.x && d.y >= d.z { 1 } else if d.x >= d.z { 0 } else { 2 };
                c.iter().map(|q| flat(*q, a, n[a] < 0.0) + 0.5).collect()
            }
            _ => {
                let (u, w) = ((axis + 1) % 3, (axis + 2) % 3);
                let turn = |q: Vec3| (q[u] - mid[u]).atan2(q[w] - mid[w]) / std::f32::consts::TAU + 0.5;
                let base = turn(c.iter().sum::<Vec3>() / c.len() as f32);
                if way == 2 && n[axis].abs() > 0.9 {
                    // Lids get a flat picture of their own above the band.
                    let at = Vec2::new(if n[axis] > 0.0 { 0.25 } else { 0.75 }, 1.15);
                    c.iter().map(|q| flat(*q, axis, n[axis] < 0.0) * 0.25 + at).collect()
                } else {
                    c.iter()
                        .map(|q| {
                            let d = *q - mid;
                            let r = (d[u] * d[u] + d[w] * d[w]).sqrt();
                            // Points on the axis have no direction of their own.
                            let mut x = if r < size * 1e-5 { base } else { turn(*q) };
                            // Polygons over the seam stay in one piece.
                            x -= (x - base).round();
                            let y = if way == 2 { (q[axis] - lo[axis]) / (hi[axis] - lo[axis]).max(1e-9) } else { d[axis].atan2(r) / std::f32::consts::PI + 0.5 };
                            Vec2::new(x, y)
                        })
                        .collect()
                }
            }
        };
        m.polys[p as usize].set_uvs(&uv);
    }
    if way == 1 {
        // The six sides would lie on top of each other.
        pack(m, list, 0.01);
    } else if way == 2 {
        fit(m, list);
    }
    Ok(())
}

/// Pieces that hang together on the texture.
pub fn islands(m: &Mesh, list: &[u32]) -> Vec<Vec<u32>> {
    let f = m.poly_flags(list);
    let t = m.topo();
    let mut uf = Uf::new(m.polys.len());
    for (i, e) in t.edges.iter().enumerate() {
        for w in t.epolys[i].windows(2) {
            let (a, b) = (&m.polys[w[0] as usize], &m.polys[w[1] as usize]);
            if !f[w[0] as usize] || !f[w[1] as usize] {
                continue;
            }
            let same = |v: u32| matches!((a.uv_of(v), b.uv_of(v)), (Some(x), Some(y)) if x.distance(y) < 1e-5);
            if same(e.0) && same(e.1) {
                uf.join(w[0], w[1]);
            }
        }
    }
    let mut at: Map<u32, usize> = Map::default();
    let mut out: Vec<Vec<u32>> = vec![];
    for p in list.iter().filter(|p| m.polys[**p as usize].uvs().is_some()) {
        let r = uf.find(*p);
        let k = *at.entry(r).or_insert_with(|| {
            out.push(vec![]);
            out.len() - 1
        });
        out[k].push(*p);
    }
    out
}
pub fn bounds(m: &Mesh, list: &[u32]) -> Option<(Vec2, Vec2)> {
    let mut it = list.iter().flat_map(|p| m.polys[*p as usize].uvs().unwrap_or_default());
    let f = it.next()?;
    Some(it.fold((f, f), |(a, b), p| (a.min(p), b.max(p))))
}
pub fn map(m: &mut Mesh, list: &[u32], f: impl Fn(Vec2) -> Vec2) {
    list.iter().for_each(|p| m.polys[*p as usize].uv.iter_mut().for_each(|u| u.1 = f(u.1)));
}
pub fn fit(m: &mut Mesh, list: &[u32]) {
    if let Some((a, b)) = bounds(m, list) {
        let k = 1.0 / (b - a).max_element().max(1e-9);
        map(m, list, |u| (u - a) * k);
    }
}
fn area(u: &[Vec2]) -> f32 {
    (0..u.len()).map(|i| (u[i] - u[0]).perp_dot(u[(i + 1) % u.len()] - u[0])).sum::<f32>().abs() * 0.5
}

/// Puts all pieces side by side without overlaps, each as large as its real surface asks for.
pub fn pack(m: &mut Mesh, list: &[u32], gap: f32) {
    let l = islands(m, list);
    if l.is_empty() {
        return;
    }
    let mut boxes: Vec<(usize, Vec2)> = vec![];
    for (i, g) in l.iter().enumerate() {
        let real: f32 = g.iter().map(|p| m.area(*p as usize)).sum();
        let flat: f32 = g.iter().map(|p| area(&m.polys[*p as usize].uvs().unwrap())).sum();
        // Pieces wait far apart; near the origin the sizes come out exact.
        let (a, _) = bounds(m, g).unwrap();
        let k = if flat > 1e-12 { (real / flat).sqrt() } else { 1.0 };
        map(m, g, |u| (u - a) * k);
        let (a, b) = bounds(m, g).unwrap();
        // Standing pieces lie down, which fills the rows better.
        if (b - a).x < (b - a).y {
            map(m, g, |u| Vec2::new(u.y, -u.x));
        }
        let (a, b) = bounds(m, g).unwrap();
        map(m, g, |u| u - a);
        boxes.push((i, b - a));
    }
    boxes.sort_by(|a, b| b.1.y.total_cmp(&a.1.y).then(a.0.cmp(&b.0)));
    let total: f32 = boxes.iter().map(|b| b.1.x * b.1.y).sum::<f32>().max(1e-12);
    let widest = boxes.iter().map(|b| b.1.x).fold(0.0, f32::max);
    // Try several sheet widths and keep the fullest one.
    let mut best: Option<(f32, Vec<Vec2>)> = None;
    for s in 0..24 {
        let w = (total.sqrt() * (0.9 + s as f32 * 0.06)).max(widest);
        let g = gap * w;
        let (mut x, mut y, mut row) = (0.0, 0.0, 0.0f32);
        let mut at = vec![];
        for b in &boxes {
            if x > 0.0 && x + b.1.x > w * 1.0001 {
                (x, y, row) = (0.0, y + row + g, 0.0);
            }
            at.push(Vec2::new(x, y));
            x += b.1.x + g;
            row = row.max(b.1.y);
        }
        let side = w.max(y + row);
        if best.as_ref().is_none_or(|b| side < b.0) {
            best = Some((side, at));
        }
    }
    let (side, at) = best.unwrap();
    let k = (1.0 - 2.0 * gap) / side;
    for (b, o) in boxes.iter().zip(at) {
        map(m, &l[b.0], |u| (u + o) * k + gap);
    }
}

/// Many small flat pieces with hardly any stretching. Works for every shape.
pub fn atlas(m: &mut Mesh, list: &[u32]) -> Result<(), String> {
    let f = m.poly_flags(list);
    let t = m.topo();
    let n: Vec<Vec3> = (0..m.polys.len()).map(|p| m.normal(p)).collect();
    let mut done = vec![false; m.polys.len()];
    let mut order = list.to_vec();
    order.sort_by(|a, b| m.area(*b as usize).total_cmp(&m.area(*a as usize)));
    let mut k = 0;
    for s in order {
        if std::mem::replace(&mut done[s as usize], true) {
            continue;
        }
        // Grow over neighbours that look roughly the same way as the first polygon.
        let dir = n[s as usize];
        let mut piece = vec![s];
        let mut i = 0;
        while i < piece.len() {
            let v = &m.polys[piece[i] as usize].v;
            i += 1;
            for j in 0..v.len() {
                for q in t.polys_of(ek(v[j], v[(j + 1) % v.len()])) {
                    if f[*q as usize] && !done[*q as usize] && n[*q as usize].dot(dir) > 0.6 {
                        done[*q as usize] = true;
                        piece.push(*q);
                    }
                }
            }
        }
        // Pieces keep their upright direction where they have one.
        let up = if dir.y.abs() < 0.9 { Vec3::Y } else { -Vec3::Z * dir.y.signum() };
        let x = up.cross(dir).normalize_or(Vec3::X);
        let y = dir.cross(x);
        let o = m.poly_center(s as usize);
        for p in piece {
            let l: Vec<Vec2> = m.polys[p as usize].v.iter().map(|v| m.pos[*v as usize] - o).map(|q| Vec2::new(q.dot(x), q.dot(y))).collect();
            m.polys[p as usize].set_uvs(&l);
        }
        k += 1;
        apart(m, s, &t, k);
    }
    pack(m, list, 0.006);
    Ok(())
}
/// Moves a finished piece away from the others, so that touching pieces are told apart.
fn apart(m: &mut Mesh, s: u32, t: &Topo, k: i32) {
    let size = bounds(m, &[s]).map(|b| (b.1 - b.0).max_element()).unwrap_or(1.0).max(1e-6);
    let mut todo = vec![s];
    let mut seen: Set<u32> = todo.iter().copied().collect();
    let mut i = 0;
    while i < todo.len() {
        let p = todo[i];
        i += 1;
        let v = m.polys[p as usize].v.clone();
        for j in 0..v.len() {
            let e = ek(v[j], v[(j + 1) % v.len()]);
            for q in t.polys_of(e) {
                let same = |v: u32| matches!((m.polys[p as usize].uv_of(v), m.polys[*q as usize].uv_of(v)), (Some(x), Some(y)) if x == y);
                if !seen.contains(q) && same(e.0) && same(e.1) {
                    seen.insert(*q);
                    todo.push(*q);
                }
            }
        }
    }
    let far = Vec2::new((k % 97) as f32 * 3.7, (k / 97) as f32 * 3.7) * size;
    map(m, &todo, |u| u + far);
}

/// Opens the surface along the selected edges and lays it flat, keeping angles.
pub fn unwrap(m: &mut Mesh, list: &[u32]) -> Result<(), String> {
    let seams: Set<E> = m.sel_e.iter().copied().collect();
    let f = m.poly_flags(list);
    let t = m.topo();
    let mut start: Map<u32, u32> = Map::default();
    let mut n = 0u32;
    for p in list {
        start.insert(*p, n);
        n += m.polys[*p as usize].v.len() as u32;
    }
    // Corners that stay together become one point of the flat net.
    let mut uf = Uf::new(n as usize);
    let mut body = Uf::new(m.polys.len());
    let corner = |p: u32, v: u32| start[&p] + m.polys[p as usize].v.iter().position(|x| *x == v).unwrap() as u32;
    let mut open: Set<u32> = Set::default();
    for (i, e) in t.edges.iter().enumerate() {
        let on: Vec<u32> = t.epolys[i].iter().copied().filter(|p| f[*p as usize]).collect();
        if let (&[a, b], false, false) = (&on[..], seams.contains(e), t.bad.contains(e)) {
            uf.join(corner(a, e.0), corner(b, e.0));
            uf.join(corner(a, e.1), corner(b, e.1));
            body.join(a, b);
        } else {
            on.iter().for_each(|p| {
                open.insert(*p);
            });
        }
    }
    let mut groups: Map<u32, Vec<u32>> = Map::default();
    list.iter().for_each(|p| groups.entry(body.find(*p)).or_default().push(*p));
    let mut keys: Vec<u32> = groups.keys().copied().collect();
    keys.sort_unstable();
    if keys.is_empty() || groups.values().any(|g| !g.iter().any(|p| open.contains(p))) {
        return Err("Select the edges to cut along first; a closed shape needs at least one seam".into());
    }
    for (shift, g) in keys.iter().map(|k| &groups[k]).enumerate() {
        let mut id: Map<u32, usize> = Map::default();
        let mut at: Vec<Vec3> = vec![];
        let mut tris = vec![];
        for p in g {
            let v = m.polys[*p as usize].v.clone();
            let c: Vec<usize> = (0..v.len())
                .map(|i| {
                    let r = uf.find(start[p] + i as u32);
                    *id.entry(r).or_insert_with(|| {
                        at.push(m.pos[v[i] as usize]);
                        at.len() - 1
                    })
                })
                .collect();
            tris.extend(m.triangulate(*p as usize).into_iter().map(|t| t.map(|i| c[i])));
        }
        let u = flatten(&at, &tris);
        let size = u.iter().fold(0f32, |a, u| a.max(u.abs().max_element())).max(1e-6);
        for p in g {
            let l: Vec<Vec2> = (0..m.polys[*p as usize].v.len()).map(|i| u[id[&uf.find(start[p] + i as u32)]] + Vec2::X * shift as f32 * size * 4.0).collect();
            m.polys[*p as usize].set_uvs(&l);
        }
    }
    pack(m, list, 0.01);
    Ok(())
}

/// Least squares conformal map of one open piece.
fn flatten(at: &[Vec3], tris: &[[usize; 3]]) -> Vec<Vec2> {
    let n = at.len();
    // Every triangle asks for its own shape back, up to turning and size.
    struct Row {
        v: [usize; 3],
        w: [DVec2; 3],
    }
    let rows: Vec<Row> = tris
        .iter()
        .filter_map(|t| {
            let p = t.map(|i| at[i].as_dvec3());
            let x = (p[1] - p[0]).try_normalize()?;
            let nn = (p[1] - p[0]).cross(p[2] - p[0]);
            let y = nn.try_normalize()?.cross(x);
            let q = p.map(|a| DVec2::new((a - p[0]).dot(x), (a - p[0]).dot(y)));
            let k = 1.0 / nn.length().sqrt();
            Some(Row { v: *t, w: [(q[2] - q[1]) * k, (q[0] - q[2]) * k, (q[1] - q[0]) * k] })
        })
        .collect();
    let far = |s: usize| (0..n).max_by(|x, y| at[*x].distance_squared(at[s]).total_cmp(&at[*y].distance_squared(at[s]))).unwrap_or(0);
    let a = far(0);
    let b = far(a);
    // Start from a flat picture seen from the average direction; the solver does the rest.
    let nn: Vec3 = tris.iter().map(|t| (at[t[1]] - at[t[0]]).cross(at[t[2]] - at[t[0]])).sum();
    let nn = nn.normalize_or(Vec3::Y);
    let ax = (at[b] - at[a]).reject_from_normalized(nn).normalize_or(nn.any_orthonormal_vector());
    let ay = nn.cross(ax);
    let mut x: Vec<DVec2> = at.iter().map(|p| Vec2::new((*p - at[a]).dot(ax), (*p - at[a]).dot(ay)).as_dvec2()).collect();
    x[a] = DVec2::ZERO;
    x[b] = DVec2::new(at[b].distance(at[a]).max(1e-6) as f64, 0.0);
    let mul = |w: DVec2, z: DVec2| DVec2::new(w.x * z.x - w.y * z.y, w.x * z.y + w.y * z.x);
    let conj = |w: DVec2, z: DVec2| DVec2::new(w.x * z.x + w.y * z.y, w.x * z.y - w.y * z.x);
    let apply = |x: &[DVec2]| -> Vec<DVec2> { rows.iter().map(|r| (0..3).map(|i| mul(r.w[i], x[r.v[i]])).sum()).collect() };
    let back = |y: &[DVec2]| -> Vec<DVec2> {
        let mut o = vec![DVec2::ZERO; n];
        for (r, y) in rows.iter().zip(y) {
            (0..3).for_each(|i| o[r.v[i]] += conj(r.w[i], *y));
        }
        o[a] = DVec2::ZERO;
        o[b] = DVec2::ZERO;
        o
    };
    let mut diag = vec![1e-12f64; n];
    rows.iter().for_each(|r| (0..3).for_each(|i| diag[r.v[i]] += r.w[i].length_squared()));
    let mut r = apply(&x);
    r.iter_mut().for_each(|r| *r = -*r);
    let mut s = back(&r);
    let pre = |s: &[DVec2]| s.iter().zip(&diag).map(|(s, d)| *s / *d).collect::<Vec<_>>();
    let mut z = pre(&s);
    let mut p = z.clone();
    let dot = |a: &[DVec2], b: &[DVec2]| a.iter().zip(b).map(|(a, b)| a.dot(*b)).sum::<f64>();
    let mut g = dot(&s, &z);
    let stop = g * 1e-14;
    for _ in 0..(n * 4).clamp(200, 6000) {
        if g <= stop || g < 1e-300 {
            break;
        }
        let q = apply(&p);
        let k = g / dot(&q, &q).max(1e-300);
        (0..n).for_each(|i| x[i] += p[i] * k);
        r.iter_mut().zip(&q).for_each(|(r, q)| *r -= *q * k);
        s = back(&r);
        z = pre(&s);
        let h = dot(&s, &z);
        let k = h / g;
        g = h;
        (0..n).for_each(|i| p[i] = z[i] + p[i] * k);
    }
    x.iter().map(|x| x.as_vec2()).collect()
}

/// Joins torn corners: every selected point gets one place on the texture.
pub fn sew(m: &mut Mesh, verts: &[u32], list: &[u32]) {
    let f = m.vert_flags(verts);
    let mut sum: Map<u32, (Vec2, f32)> = Map::default();
    for p in list {
        for (v, u) in m.polys[*p as usize].uv.iter().filter(|u| f[u.0 as usize]) {
            let s = sum.entry(*v).or_insert((Vec2::ZERO, 0.0));
            s.0 += *u;
            s.1 += 1.0;
        }
    }
    for p in list {
        for u in m.polys[*p as usize].uv.iter_mut() {
            if let Some(s) = sum.get(&u.0) {
                u.1 = s.0 / s.1;
            }
        }
    }
}

/// Evens out the net; the rims of the pieces stay.
pub fn relax(m: &mut Mesh, list: &[u32], rounds: usize) {
    type Key = (u32, i32, i32);
    let key = |v: u32, u: Vec2| -> Key { (v, (u.x * 1e5).round() as i32, (u.y * 1e5).round() as i32) };
    for g in islands(m, list) {
        let mut nb: Map<Key, Vec<Key>> = Map::default();
        let mut at: Map<Key, Vec2> = Map::default();
        let mut sides: Map<(Key, Key), u32> = Map::default();
        for p in &g {
            let (v, u) = (&m.polys[*p as usize].v, m.polys[*p as usize].uvs().unwrap());
            for i in 0..v.len() {
                let j = (i + 1) % v.len();
                let (a, b) = (key(v[i], u[i]), key(v[j], u[j]));
                at.insert(a, u[i]);
                nb.entry(a).or_default().push(b);
                nb.entry(b).or_default().push(a);
                *sides.entry(if a < b { (a, b) } else { (b, a) }).or_default() += 1;
            }
        }
        let rim: Set<Key> = sides.iter().filter(|s| *s.1 == 1).flat_map(|s| [s.0.0, s.0.1]).collect();
        for _ in 0..rounds {
            let old = at.clone();
            for (k, u) in at.iter_mut().filter(|k| !rim.contains(k.0)) {
                let n = &nb[k];
                *u = u.lerp(n.iter().map(|n| old[n]).sum::<Vec2>() / n.len() as f32, 0.5);
            }
        }
        for p in &g {
            for u in m.polys[*p as usize].uv.iter_mut() {
                if let Some(n) = at.get(&key(u.0, u.1)) {
                    u.1 = *n;
                }
            }
        }
    }
}
