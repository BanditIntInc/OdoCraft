//! Curves, what grows along them, flat fills with holes, and text.
use crate::mesh::*;
use crate::ops;
use glam::{Mat3, Quat, Vec2, Vec3};
use std::f32::consts::TAU;

/// Points along a curve, `n` steps for every span. Closed curves end where they began.
pub fn sample(m: &Mesh, c: &Curve, n: usize) -> Vec<Vec3> {
    let p: Vec<Vec3> = c.v.iter().map(|v| m.pos[*v as usize]).collect();
    line_points(&p, c.kind, c.closed, n)
}
pub fn line_points(p: &[Vec3], kind: Line, closed: bool, n: usize) -> Vec<Vec3> {
    let (k, n) = (p.len(), n.max(1));
    if k < 2 || (k == 2 && kind != Line::Bezier) {
        return p.to_vec();
    }
    let mut out = vec![];
    if kind == Line::Bezier {
        let spans = if closed { k / 3 } else { (k - 1) / 3 };
        if spans == 0 {
            return p.to_vec();
        }
        for s in 0..spans {
            let q = |i: usize| p[(s * 3 + i) % k];
            for i in 0..n {
                let t = i as f32 / n as f32;
                let u = 1.0 - t;
                out.push(q(0) * (u * u * u) + q(1) * (3.0 * u * u * t) + q(2) * (3.0 * u * t * t) + q(3) * (t * t * t));
            }
        }
        out.push(if closed { p[0] } else { p[spans * 3] });
        return out;
    }
    let at = |i: i32| -> Vec3 {
        if closed {
            p[i.rem_euclid(k as i32) as usize]
        } else if i < 0 {
            p[0] * 2.0 - p[1]
        } else if i >= k as i32 {
            p[k - 1] * 2.0 - p[k - 2]
        } else {
            p[i as usize]
        }
    };
    let spans = if closed { k } else { k - 1 } as i32;
    for s in 0..spans {
        let (a, b, c, d) = (at(s - 1), at(s), at(s + 1), at(s + 2));
        for i in 0..n {
            let t = i as f32 / n as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push(if kind == Line::BSpline {
                (a * (1.0 - 3.0 * t + 3.0 * t2 - t3) + b * (4.0 - 6.0 * t2 + 3.0 * t3) + c * (1.0 + 3.0 * t + 3.0 * t2 - 3.0 * t3) + d * t3) / 6.0
            } else {
                (b * 2.0 + (c - a) * t + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t2 + (b * 3.0 - a - c * 3.0 + d) * t3) * 0.5
            });
        }
    }
    let last = out[0];
    out.push(if closed { last } else { p[k - 1] });
    out
}

/// The points of a Bezier curve through places in space, with two handles between each pair.
pub fn handles(pts: &[Vec3], closed: bool) -> Vec<Vec3> {
    let k = pts.len() as i32;
    let at = |i: i32| pts[if closed { i.rem_euclid(k) } else { i.clamp(0, k - 1) } as usize];
    let mut v = vec![];
    for i in 0..k {
        v.push(at(i));
        if closed || i + 1 < k {
            v.push(at(i) + (at(i + 1) - at(i - 1)) / 6.0);
            v.push(at(i + 1) - (at(i + 2) - at(i)) / 6.0);
        }
    }
    v
}
/// Adds a curve through places in space. Bezier curves get their handles by themselves.
pub fn add(m: &mut Mesh, pts: &[Vec3], kind: Line, closed: bool) {
    if pts.len() < 2 {
        pts.iter().for_each(|p| {
            m.add_vert(*p);
        });
        return;
    }
    let v = if kind == Line::Bezier { handles(pts, closed) } else { pts.to_vec() }.into_iter().map(|p| m.add_vert(p)).collect();
    m.curves.push(Curve { kind, v, closed: closed && pts.len() > 2 });
}

/// Evenly spaced places: at least two.
pub fn even(p: &[Vec3], n: usize) -> Vec<Vec3> {
    let mut len = vec![0.0];
    p.windows(2).for_each(|w| len.push(len.last().unwrap() + w[0].distance(w[1])));
    let all = *len.last().unwrap();
    (0..n.max(2)).map(|i| along(p, &len, all * i as f32 / (n.max(2) - 1) as f32)).collect()
}
fn along(p: &[Vec3], len: &[f32], d: f32) -> Vec3 {
    let i = len.partition_point(|l| *l < d).clamp(1, p.len().max(2) - 1);
    if p.len() < 2 {
        return p.first().copied().unwrap_or_default();
    }
    p[i - 1].lerp(p[i], ((d - len[i - 1]) / (len[i] - len[i - 1]).max(1e-12)).clamp(0.0, 1.0))
}
/// Place and direction at a share (0 to 1) of a path's length.
pub fn at(p: &[Vec3], t: f32) -> (Vec3, Vec3) {
    let mut len = vec![0.0];
    p.windows(2).for_each(|w| len.push(len.last().unwrap() + w[0].distance(w[1])));
    let all = *len.last().unwrap();
    let q = |t: f32| along(p, &len, all * t.clamp(0.0, 1.0));
    let e = 0.002;
    (q(t), (q(t + e) - q(t - e)).normalize_or(Vec3::Z))
}

fn tangents(p: &[Vec3], closed: bool) -> Vec<Vec3> {
    let n = p.len();
    (0..n)
        .map(|i| {
            let (a, b) = if closed { (p[(i + n - 1) % n], p[(i + 1) % n]) } else { (p[i.saturating_sub(1)], p[(i + 1).min(n - 1)]) };
            // Half way between both directions, so long and short steps count the same.
            let d = (b - p[i]).normalize_or_zero() + (p[i] - a).normalize_or_zero();
            d.try_normalize().unwrap_or((b - a).normalize_or(Vec3::Y))
        })
        .collect()
}
/// Turns along a path that never spin around the path itself.
fn turns(p: &[Vec3], closed: bool) -> Vec<Quat> {
    let t = tangents(p, closed);
    let mut q = vec![Quat::IDENTITY];
    for i in 1..p.len() {
        q.push(Quat::from_rotation_arc(t[i - 1], t[i]) * q[i - 1]);
    }
    if closed && p.len() > 2 {
        // Going round may leave a twist; share it out so the ends meet.
        let n = p.len();
        let end = Quat::from_rotation_arc(t[n - 1], t[0]) * q[n - 1];
        let side = t[0].any_orthonormal_vector();
        let s = end * side;
        let a = side.cross(s).dot(t[0]).atan2(side.dot(s));
        for i in 1..n {
            q[i] = Quat::from_axis_angle(t[i], -a * i as f32 / n as f32) * q[i];
        }
    }
    q
}

/// A pipe along a path. `sizes` holds the radius at the start and the end.
pub fn tube(path: &[Vec3], closed: bool, sizes: (f32, f32), sides: usize, caps: bool) -> Mesh {
    let mut m = Mesh::default();
    let mut path = path.to_vec();
    path.dedup_by(|a, b| a.distance(*b) < 1e-7);
    if closed && path.len() > 2 && path[0].distance(*path.last().unwrap()) < 1e-6 {
        path.pop();
    }
    let (n, k) = (path.len(), sides.max(3));
    if n < 2 {
        return m;
    }
    let closed = closed && n > 2;
    let t0 = tangents(&path, closed)[0];
    let (x, y) = t0.any_orthonormal_pair();
    let q = turns(&path, closed);
    for i in 0..n {
        let r = sizes.0 + (sizes.1 - sizes.0) * i as f32 / (n - 1) as f32;
        for j in 0..k {
            let a = TAU * j as f32 / k as f32;
            m.pos.push(path[i] + q[i] * (x * a.cos() + y * a.sin()) * r);
        }
    }
    let id = |i: usize, j: usize| ((i % n) * k + j % k) as u32;
    let rows = if closed { n } else { n - 1 };
    for i in 0..rows {
        for j in 0..k {
            let mut p = Poly { v: vec![id(i, j), id(i, j + 1), id(i + 1, j + 1), id(i + 1, j)], ..Default::default() };
            let (u, w) = (|j: usize| j as f32 / k as f32, |i: usize| i as f32 / rows as f32);
            p.set_uvs(&[Vec2::new(u(j), w(i)), Vec2::new(u(j + 1), w(i)), Vec2::new(u(j + 1), w(i + 1)), Vec2::new(u(j), w(i + 1))]);
            m.polys.push(p);
        }
    }
    if caps && !closed {
        for (i, rev) in [(0, true), (n - 1, false)] {
            let mut v: Vec<u32> = (0..k).map(|j| id(i, j)).collect();
            if rev {
                v.reverse();
            }
            m.polys.push(Poly { v, ..Default::default() });
        }
    }
    if m.polys.iter().any(|p| !p.uv.is_empty()) {
        // Half-mapped shapes would only confuse; caps get a small round patch.
        for p in m.polys.iter_mut().filter(|p| p.uv.is_empty()) {
            let n = p.v.len();
            let l: Vec<Vec2> = (0..n).map(|i| Vec2::from_angle(TAU * i as f32 / n as f32) * 0.05 + 0.05).collect();
            p.set_uvs(&l);
        }
    }
    if ops::signed_volume(&m, None) < 0.0 && (caps || closed) {
        m.polys.iter_mut().for_each(|p| p.v.reverse());
    }
    m
}

/// Pulls polygons (or edges) along a path, turning with it.
pub fn path_extrude(m: &mut Mesh, mode: Mode, path: &[Vec3], twist: f32, scale: f32) -> Result<(), String> {
    let mut path = path.to_vec();
    path.dedup_by(|a, b| a.distance(*b) < 1e-7);
    if path.len() < 2 {
        return Ok(());
    }
    let polys = if mode.comp() == Mode::Poly || m.sel_e.is_empty() { m.sel_p.clone() } else { vec![] };
    let inside = m.poly_flags(&polys);
    let t = m.topo();
    let border: Vec<(u32, u32)> = if polys.is_empty() {
        m.sel_e.iter().map(|e| if t.he.contains_key(e) { (e.1, e.0) } else { *e }).collect()
    } else {
        ops::boundary_edges(m, &inside)
    };
    if border.is_empty() {
        return Err("Select the polygons or edges that should grow along the path".into());
    }
    let used = m.used();
    let mut verts: Vec<u32> = border.iter().flat_map(|e| [e.0, e.1]).chain(polys.iter().flat_map(|p| m.polys[*p as usize].v.clone())).collect();
    verts.sort_unstable();
    verts.dedup();
    let c = verts.iter().map(|v| m.pos[*v as usize]).sum::<Vec3>() / verts.len() as f32;
    let (q, tan) = (turns(&path, false), tangents(&path, false));
    let n = path.len();
    let mut last: Map<u32, u32> = verts.iter().map(|v| (*v, *v)).collect();
    let on_border: Set<u32> = border.iter().flat_map(|e| [e.0, e.1]).collect();
    let old = m.pos.clone();
    for i in 1..n {
        let k = i as f32 / (n - 1) as f32;
        let r = Quat::from_axis_angle(tan[i], twist.to_radians() * k) * q[i];
        let s = 1.0 + (scale - 1.0) * k;
        let mut next: Map<u32, u32> = Map::default();
        for v in &verts {
            if i + 1 == n || on_border.contains(v) {
                let p = c + (path[i] - path[0]) + r * ((old[*v as usize] - c) * s);
                next.insert(*v, m.add_vert(p));
            }
        }
        for (a, b) in &border {
            let like = t.polys_of(ek(*a, *b)).iter().find(|p| polys.is_empty() || inside[**p as usize]).map(|p| m.polys[*p as usize].clone()).unwrap_or_default();
            m.add_poly(vec![last[a], last[b], next[b], next[a]], &Poly { uv: vec![], ..like });
        }
        last = next;
    }
    for p in &polys {
        let q = &mut m.polys[*p as usize];
        q.v.iter_mut().for_each(|v| *v = last[v]);
        q.uv.iter_mut().for_each(|u| u.0 = last.get(&u.0).copied().unwrap_or(u32::MAX));
    }
    if polys.is_empty() {
        m.sel_e = border.iter().map(|e| ek(last[&e.0], last[&e.1])).collect();
    }
    m.sel_v.clear();
    m.drop_orphans(&used);
    m.prune_edges();
    Ok(())
}

/// Moves and turns that place copies at the points of a path.
pub fn stand(p: &[Vec3], align: bool) -> Vec<(Mat3, Vec3)> {
    if p.len() < 2 {
        return p.iter().map(|p| (Mat3::IDENTITY, *p)).collect();
    }
    p.iter().zip(turns(p, false)).map(|(p, q)| (if align { Mat3::from_quat(q) } else { Mat3::IDENTITY }, *p)).collect()
}

// ---------------------------------------------------------------- flat fills

fn within(p: Vec2, l: &[Vec2]) -> bool {
    let mut c = false;
    for i in 0..l.len() {
        let (a, b) = (l[i], l[(i + 1) % l.len()]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            c = !c;
        }
    }
    c
}
fn area2(l: &[Vec2]) -> f32 {
    (0..l.len()).map(|i| (l[i] - l[0]).perp_dot(l[(i + 1) % l.len()] - l[0])).sum::<f32>() * 0.5
}
/// Covers the inside of closed outlines with polygons. Outlines inside others are holes.
pub fn fill_loops(pts: &[Vec2], loops: &[Vec<u32>]) -> Vec<Vec<u32>> {
    let at = |l: &[u32]| l.iter().map(|i| pts[*i as usize]).collect::<Vec<_>>();
    let shape: Vec<Vec<Vec2>> = loops.iter().map(|l| at(l)).collect();
    let holds = |a: usize, b: usize| a != b && area2(&shape[a]).abs() > area2(&shape[b]).abs() && within(shape[b][0], &shape[a]);
    let depth: Vec<usize> = (0..loops.len()).map(|i| (0..loops.len()).filter(|j| holds(*j, i)).count()).collect();
    let mut out = vec![];
    for i in (0..loops.len()).filter(|i| depth[*i] % 2 == 0) {
        let mut l = loops[i].clone();
        if area2(&shape[i]) < 0.0 {
            l.reverse();
        }
        let mut holes: Vec<Vec<u32>> = (0..loops.len())
            .filter(|j| depth[*j] == depth[i] + 1 && holds(i, *j))
            .map(|j| {
                let mut h = loops[j].clone();
                if area2(&shape[j]) > 0.0 {
                    h.reverse();
                }
                h
            })
            .collect();
        if holes.is_empty() {
            out.push(l);
            continue;
        }
        // Cut from every hole to the outline, rightmost hole first, then join the triangles again.
        let p = |i: u32| pts[i as usize];
        holes.sort_by(|a, b| {
            let m = |h: &Vec<u32>| h.iter().map(|i| p(*i).x).fold(f32::MIN, f32::max);
            m(b).total_cmp(&m(a))
        });
        while !holes.is_empty() {
            let h = holes.remove(0);
            let crosses = |a: Vec2, b: Vec2, l: &[u32]| {
                (0..l.len()).any(|i| {
                    let (c, d) = (p(l[i]), p(l[(i + 1) % l.len()]));
                    if c == a || c == b || d == a || d == b {
                        return false;
                    }
                    let s = |a: Vec2, b: Vec2, c: Vec2| (b - a).perp_dot(c - a);
                    s(a, b, c) * s(a, b, d) <= 0.0 && s(c, d, a) * s(c, d, b) <= 0.0
                })
            };
            let mut best: Option<(f32, usize, usize)> = None;
            for x in 0..l.len() {
                for y in 0..h.len() {
                    let d = p(l[x]).distance_squared(p(h[y]));
                    if best.is_none_or(|b| d < b.0) {
                        let (a, b) = (p(l[x]), p(h[y]));
                        // The cut must leave the outline towards its inside.
                        let (u, v) = (p(l[(x + l.len() - 1) % l.len()]) - a, p(l[(x + 1) % l.len()]) - a);
                        let w = b - a;
                        let ok = if v.perp_dot(u) >= 0.0 { v.perp_dot(w) > 0.0 && w.perp_dot(u) > 0.0 } else { !(u.perp_dot(w) >= 0.0 && w.perp_dot(v) >= 0.0) };
                        if ok && !crosses(a, b, &l) && !crosses(a, b, &h) && !holes.iter().any(|h| crosses(a, b, h)) {
                            best = Some((d, x, y));
                        }
                    }
                }
            }
            let Some((_, x, y)) = best else { continue };
            let mut n = l[..=x].to_vec();
            n.extend((0..=h.len()).map(|k| h[(y + k) % h.len()]));
            n.extend(&l[x..]);
            l = n;
        }
        let flat: Vec<Vec3> = l.iter().map(|i| p(*i).extend(0.0)).collect();
        let tris: Vec<[u32; 3]> = triangulate(&flat).into_iter().map(|t| t.map(|i| l[i])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]).collect();
        out.extend(join_tris(&tris));
    }
    out
}
/// Grows larger polygons out of triangles without ever repeating a corner.
pub fn join_tris(tris: &[[u32; 3]]) -> Vec<Vec<u32>> {
    let mut side: Map<(u32, u32), usize> = Map::default();
    for (i, t) in tris.iter().enumerate() {
        (0..3).for_each(|k| {
            side.insert((t[k], t[(k + 1) % 3]), i);
        });
    }
    let mut left = vec![true; tris.len()];
    let mut out = vec![];
    for i in 0..tris.len() {
        if !std::mem::replace(&mut left[i], false) {
            continue;
        }
        let mut l = tris[i].to_vec();
        let mut k = 0;
        while k < l.len() {
            let (a, b) = (l[k], l[(k + 1) % l.len()]);
            if let Some(j) = side.get(&(b, a)).copied().filter(|j| left[*j]) {
                let c = tris[j].iter().copied().find(|v| *v != a && *v != b);
                if let Some(c) = c.filter(|c| !l.contains(c)) {
                    l.insert(k + 1, c);
                    left[j] = false;
                    continue;
                }
            }
            k += 1;
        }
        out.push(l);
    }
    out
}

/// Fills closed curves with polygons; curves inside others become holes.
pub fn fill(m: &mut Mesh, list: &[usize], like: &Poly) -> usize {
    let mut pts: Vec<Vec3> = vec![];
    let mut loops = vec![];
    for c in list {
        let c = m.curves[*c].clone();
        let mut l = sample(m, &c, if c.v.len() < 3 { 1 } else { 8 });
        if l.len() > 2 && l[0].distance(*l.last().unwrap()) < 1e-6 {
            l.pop();
        }
        // Straight runs need no points in between.
        let n = l.len();
        let l: Vec<Vec3> = (0..n).filter(|i| (l[(i + 1) % n] - l[*i]).normalize_or_zero().dot((l[*i] - l[(i + n - 1) % n]).normalize_or_zero()) < 0.99999).map(|i| l[i]).collect();
        if l.len() < 3 {
            continue;
        }
        let b = pts.len() as u32;
        loops.push((b..b + l.len() as u32).collect::<Vec<u32>>());
        pts.extend(l);
    }
    if loops.is_empty() {
        return 0;
    }
    let n = loops.iter().map(|l| newell(l.iter().map(|i| pts[*i as usize]))).max_by(|a, b| a.length().total_cmp(&b.length())).unwrap().normalize_or(Vec3::Y);
    let (x, y) = n.any_orthonormal_pair();
    let flat: Vec<Vec2> = pts.iter().map(|p| Vec2::new(p.dot(x), p.dot(y))).collect();
    let base = m.pos.len() as u32;
    m.pos.extend(&pts);
    let faces = fill_loops(&flat, &loops);
    let first = m.polys.len() as u32;
    for f in &faces {
        m.add_poly(f.iter().map(|i| i + base).collect(), &Poly { uv: vec![], ..like.clone() });
    }
    m.sel_p = (first..m.polys.len() as u32).collect();
    faces.len()
}

/// A skin between curves: two or more are joined in order.
pub fn loft(m: &mut Mesh, list: &[usize], across: usize, along: usize, like: &Poly) -> Result<(), String> {
    if list.len() < 2 {
        return Err("Select at least two curves (a point of each), or keep only the ones to join".into());
    }
    let n = across.max(1) + 1;
    let mut rows: Vec<Vec<Vec3>> = vec![];
    for c in list {
        let c = &m.curves[*c];
        let mut r = even(&sample(m, c, 16), n);
        if let Some(l) = rows.last() {
            // Curves drawn the other way round are turned.
            let d = |r: &[Vec3]| r.iter().zip(l).map(|(a, b)| a.distance_squared(*b)).sum::<f32>();
            let mut back = r.clone();
            back.reverse();
            if d(&back) < d(&r) {
                r = back;
            }
        }
        rows.push(r);
    }
    // Four curves around a hole make a patch: opposite sides lead, the other two shape it.
    let k = along.max(1);
    let mut grid: Vec<Vec<Vec3>> = vec![];
    for s in 0..rows.len() - 1 {
        for i in 0..k {
            grid.push((0..n).map(|j| {
                let col: Vec<Vec3> = rows.iter().map(|r| r[j]).collect();
                if col.len() > 2 { line_points(&col, Line::Curve, false, k)[s * k + i] } else { col[0].lerp(col[1], i as f32 / k as f32) }
            }).collect());
        }
    }
    grid.push(rows.last().unwrap().clone());
    let base = m.pos.len() as u32;
    grid.iter().for_each(|r| m.pos.extend(r));
    let first = m.polys.len() as u32;
    for i in 0..grid.len() - 1 {
        for j in 0..n - 1 {
            let id = |i: usize, j: usize| base + (i * n + j) as u32;
            m.add_poly(vec![id(i, j), id(i, j + 1), id(i + 1, j + 1), id(i + 1, j)], &Poly { uv: vec![], ..like.clone() });
        }
    }
    m.sel_p = (first..m.polys.len() as u32).collect();
    Ok(())
}

/// A second curve beside the first, in the plane the curve lies in.
pub fn offset(m: &mut Mesh, list: &[usize], d: f32) {
    for c in list {
        let c = m.curves[*c].clone();
        let p: Vec<Vec3> = if c.kind == Line::Bezier { c.v.iter().step_by(3).map(|v| m.pos[*v as usize]).collect() } else { c.v.iter().map(|v| m.pos[*v as usize]).collect() };
        let n = newell(p.iter().copied()).try_normalize().unwrap_or(Vec3::Y);
        let k = p.len();
        let q: Vec<Vec3> = (0..k)
            .map(|i| {
                let (a, b) = if c.closed { (p[(i + k - 1) % k], p[(i + 1) % k]) } else { (p[i.saturating_sub(1)], p[(i + 1).min(k - 1)]) };
                let (u, v) = ((p[i] - a).normalize_or_zero(), (b - p[i]).normalize_or_zero());
                let (u, v) = (if u == Vec3::ZERO { v } else { u }, if v == Vec3::ZERO { u } else { v });
                let (s, t) = (u.cross(n), v.cross(n));
                p[i] + (s + t) * (d / (1.0 + s.dot(t)).max(0.2))
            })
            .collect();
        if c.kind != Line::Bezier {
            add(m, &q, c.kind, c.closed);
            continue;
        }
        // Handles keep their shape: each control point moves with the anchor it belongs to.
        let shifted: Vec<Vec3> = c
            .v
            .iter()
            .enumerate()
            .map(|(j, v)| {
                let a = (j / 3 + usize::from(j % 3 == 2)) % k;
                m.pos[*v as usize] + q[a] - p[a]
            })
            .collect();
        let v: Vec<u32> = shifted.into_iter().map(|x| m.add_vert(x)).collect();
        m.curves.push(Curve { kind: c.kind, v, closed: c.closed });
    }
}

pub fn convert(m: &mut Mesh, list: &[usize], kind: Line) {
    for i in list {
        let c = m.curves[*i].clone();
        if c.kind == kind {
            continue;
        }
        if kind == Line::Bezier {
            let p: Vec<Vec3> = c.v.iter().map(|v| m.pos[*v as usize]).collect();
            add(m, &p, kind, c.closed);
            let n = m.curves.pop().unwrap();
            m.curves[*i] = n;
        } else {
            m.curves[*i].kind = kind;
            if c.kind == Line::Bezier {
                m.curves[*i].v = c.v.iter().copied().step_by(3).collect();
            }
        }
    }
    // Points only the old form needed disappear.
    let used = m.used();
    let keep: Vec<bool> = (0..m.pos.len()).map(|i| used[i]).collect();
    m.retain_verts(&keep);
}

// ---------------------------------------------------------------- text

pub const FONTS: &[&str] = &["Ubuntu Light", "Hack", "Arial", "Times New Roman", "Georgia", "Verdana", "Impact"];

struct Outline {
    loops: Vec<Vec<Vec2>>,
    at: Vec2,
    pen: Vec2,
    steps: usize,
}
impl Outline {
    fn to(&mut self, x: f32, y: f32) {
        self.pen = Vec2::new(x, y);
        let p = self.pen + self.at;
        if let Some(l) = self.loops.last_mut() {
            l.push(p)
        }
    }
}
impl skrifa::outline::OutlinePen for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.loops.push(vec![]);
        self.to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.to(x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (a, c, b) = (self.pen, Vec2::new(cx, cy), Vec2::new(x, y));
        for i in 1..=self.steps {
            let t = i as f32 / self.steps as f32;
            let p = a.lerp(c, t).lerp(c.lerp(b, t), t);
            self.to(p.x, p.y);
        }
    }
    fn curve_to(&mut self, cx: f32, cy: f32, dx: f32, dy: f32, x: f32, y: f32) {
        let (a, c, d, b) = (self.pen, Vec2::new(cx, cy), Vec2::new(dx, dy), Vec2::new(x, y));
        for i in 1..=self.steps {
            let t = i as f32 / self.steps as f32;
            let (p, q, r) = (a.lerp(c, t), c.lerp(d, t), d.lerp(b, t));
            let p = p.lerp(q, t).lerp(q.lerp(r, t), t);
            self.to(p.x, p.y);
        }
    }
    fn close(&mut self) {}
}

/// Letters as flat polygons, or solid with a depth. The text starts at `at` and faces +Z.
pub fn text(t: &str, font: usize, size: f32, depth: f32, steps: usize, at: Vec3) -> Mesh {
    use skrifa::MetadataProvider;
    use skrifa::instance::{LocationRef, Size};
    let mut m = Mesh::default();
    let file = ["", "", "arial.ttf", "times.ttf", "georgia.ttf", "verdana.ttf", "impact.ttf"].get(font).copied().unwrap_or("");
    let own = if font == 1 { epaint_default_fonts::HACK_REGULAR } else { epaint_default_fonts::UBUNTU_LIGHT };
    let data = if file.is_empty() { None } else { std::fs::read(std::path::Path::new(&std::env::var_os("WINDIR").unwrap_or("C:/Windows".into())).join("Fonts").join(file)).ok() };
    let Ok(f) = skrifa::FontRef::new(data.as_deref().unwrap_or(own)) else { return m };
    let (map, glyphs) = (f.charmap(), f.outline_glyphs());
    let widths = f.glyph_metrics(Size::new(1.0), LocationRef::default());
    let (mut x, mut y) = (0.0, 0.0);
    for c in t.chars().take(400) {
        if c == '\n' {
            (x, y) = (0.0, y - 1.2);
            continue;
        }
        let id = map.map(c).unwrap_or_default();
        let mut o = Outline { loops: vec![], at: Vec2::new(x, y), pen: Vec2::ZERO, steps: steps.max(1) };
        if let Some(g) = glyphs.get(id) {
            let _ = g.draw(skrifa::outline::DrawSettings::unhinted(Size::new(1.0), LocationRef::default()), &mut o);
        }
        x += widths.advance_width(id).unwrap_or(0.5);
        let mut pts = vec![];
        let mut loops = vec![];
        for mut l in o.loops {
            l.dedup_by(|a, b| a.distance(*b) < 1e-5);
            while l.len() > 1 && l[0].distance(*l.last().unwrap()) < 1e-5 {
                l.pop();
            }
            if l.len() >= 3 {
                let b = pts.len() as u32;
                loops.push((b..b + l.len() as u32).collect::<Vec<u32>>());
                pts.extend(l);
            }
        }
        let b = m.pos.len() as u32;
        let k = pts.len() as u32;
        let put = |z: f32| pts.iter().map(move |p| at + Vec3::new(p.x * size, p.y * size, z)).collect::<Vec<_>>();
        let faces = fill_loops(&pts, &loops);
        m.pos.extend(put(if depth > 0.0 { depth } else { 0.0 }));
        faces.iter().for_each(|f| m.polys.push(Poly { v: f.iter().map(|i| i + b).collect(), ..Default::default() }));
        if depth > 0.0 {
            m.pos.extend(put(0.0));
            let mut rim: Vec<(u32, u32)> = vec![];
            let have: Set<(u32, u32)> = faces.iter().flat_map(|f| (0..f.len()).map(|i| (f[i], f[(i + 1) % f.len()])).collect::<Vec<_>>()).collect();
            rim.extend(have.iter().filter(|e| !have.contains(&(e.1, e.0))));
            rim.sort_unstable();
            faces.iter().for_each(|f| m.polys.push(Poly { v: f.iter().rev().map(|i| i + b + k).collect(), ..Default::default() }));
            rim.iter().for_each(|(p, q)| m.polys.push(Poly { v: vec![q + b, p + b, p + b + k, q + b + k], ..Default::default() }));
        }
    }
    let used = m.used();
    m.retain_verts(&used);
    m
}
