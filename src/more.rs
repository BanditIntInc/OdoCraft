//! Further mesh operations: cleaning up nets, reducing, aligning, filling and freezing.
use crate::mesh::*;
use crate::ops::{self, Uf};
use crate::subdiv::{self, How};
use glam::{DMat3, DVec3, Vec2, Vec3};
use std::collections::BinaryHeap;

/// Turns live subdivision surfaces into plain polygons.
pub fn freeze(m: &mut Mesh, level: u32) {
    for _ in 0..level.clamp(1, 5) {
        let l: Vec<u32> = (0..m.polys.len() as u32).filter(|p| m.polys[*p as usize].subd).collect();
        if l.is_empty() || l.len() > 2_000_000 {
            break;
        }
        subdiv::subdivide_mesh(m, &l, How::Sds);
    }
    m.polys.iter_mut().for_each(|p| p.subd = false);
    m.crease.clear();
}

/// Goes back one subdivision step where the net still shows it.
pub fn unsubdivide(m: &mut Mesh) -> Result<(), String> {
    let t = m.topo();
    if m.polys.is_empty() || m.polys.iter().any(|p| p.v.len() != 4) {
        return Err("This only works on a net of quads that was subdivided before".into());
    }
    let n = m.pos.len();
    // 1 old corner, 2 middle of an old edge, 3 middle of an old polygon
    let paint = |seed: u32, class: u8, mark: &mut Vec<u8>| -> bool {
        let mut todo = vec![seed];
        mark[seed as usize] = class;
        while let Some(v) = todo.pop() {
            for q in &t.vpolys[v as usize] {
                let c = &m.polys[*q as usize].v;
                let i = c.iter().position(|x| *x == v).unwrap();
                let other = if mark[v as usize] == 1 { 3 } else { 1 };
                for (k, want) in [(1, 2), (2, other), (3, 2)] {
                    let w = c[(i + k) % 4] as usize;
                    if mark[w] == 0 {
                        mark[w] = want;
                        if want != 2 {
                            todo.push(w as u32);
                        }
                    } else if mark[w] != want {
                        return false;
                    }
                }
            }
        }
        true
    };
    let mut mark = vec![0u8; n];
    for body in crate::sdf::shells(m) {
        let mut verts: Vec<u32> = body.iter().flat_map(|p| m.polys[*p as usize].v.clone()).collect();
        verts.sort_unstable();
        verts.dedup();
        // Points where three or five edges meet were corners or centres before.
        let odd = verts.iter().copied().find(|v| t.vverts[*v as usize].len() != 4 && t.vpolys[*v as usize].len() == t.vverts[*v as usize].len());
        let seed = odd.unwrap_or(verts[0]);
        let near = t.vverts[seed as usize].first().copied().unwrap_or(seed);
        let mut best: Option<(usize, Vec<u8>)> = None;
        for (s, c) in [(seed, 1), (seed, 3), (near, 1), (near, 3)] {
            let mut x = mark.clone();
            if !paint(s, c, &mut x) || verts.iter().any(|v| x[*v as usize] == 0) {
                continue;
            }
            // Middles of old edges always touch two or four quads, or lie on a border.
            let bad = verts.iter().filter(|v| x[**v as usize] == 2 && t.vverts[**v as usize].len() > 4).count() * 100
                + verts.iter().filter(|v| x[**v as usize] == 3 && t.vpolys[**v as usize].len() != 4).count()
                + verts.iter().filter(|v| x[**v as usize] == 3 && t.vverts[**v as usize].len() != t.vpolys[**v as usize].len()).count() * 100;
            if best.as_ref().is_none_or(|b| bad < b.0) {
                best = Some((bad, x));
            }
        }
        match best {
            Some((bad, x)) if bad < 100 => mark = x,
            _ => return Err("This net does not come from a subdivision".into()),
        }
    }
    let mut new = vec![];
    for f in (0..n).filter(|v| mark[*v] == 3) {
        let mut next: Map<u32, (u32, u32, u32)> = Map::default();
        for q in &t.vpolys[f] {
            let c = &m.polys[*q as usize].v;
            let i = c.iter().position(|x| *x == f as u32).unwrap();
            next.insert(c[(i + 1) % 4], (c[(i + 2) % 4], c[(i + 3) % 4], *q));
        }
        let Some(first) = next.keys().min().copied() else { continue };
        let (mut e, mut v, mut uv, mut like) = (first, vec![], vec![], 0);
        while let Some((c, n, q)) = next.remove(&e) {
            v.push(c);
            like = q;
            if let Some(u) = m.polys[q as usize].uv_of(c) {
                uv.push((c, u));
            }
            e = n;
        }
        if v.len() >= 3 {
            new.push(Poly { v, uv, ..m.polys[like as usize].clone() });
        }
    }
    let crease: Vec<(E, f32)> = t
        .vverts
        .iter()
        .enumerate()
        .filter(|(v, _)| mark[*v] == 2)
        .filter_map(|(v, l)| {
            let c: Vec<u32> = l.iter().copied().filter(|w| mark[*w as usize] == 1).collect();
            let [a, b] = c[..] else { return None };
            Some((ek(a, b), m.crease.get(&ek(a, v as u32)).copied()?))
        })
        .collect();
    let used = m.used();
    m.polys = new;
    m.clear_sel();
    m.crease = crease.into_iter().collect();
    m.drop_orphans(&used);
    Ok(())
}

/// Reduces the number of polygons while keeping the shape as well as possible.
pub fn reduce(m: &mut Mesh, keep: f32) -> Result<(), String> {
    if m.polys.is_empty() {
        return Err("There are no polygons yet".into());
    }
    if keep >= 1.0 {
        return Ok(());
    }
    m.clear_sel();
    let all: Vec<u32> = (0..m.polys.len() as u32).collect();
    ops::triple(m, &all);
    let goal = ((m.polys.len() as f32 * keep) as usize).max(4);
    let n = m.pos.len();
    let pos: Vec<DVec3> = m.pos.iter().map(|p| p.as_dvec3()).collect();
    let mut at = pos.clone();
    // How far a point is from the planes it stands for: (matrix, vector, number).
    #[derive(Clone, Copy)]
    struct Q(DMat3, DVec3, f64);
    let add = |a: Q, b: Q| Q(a.0 + b.0, a.1 + b.1, a.2 + b.2);
    let plane = |n: DVec3, p: DVec3, w: f64| {
        let d = -n.dot(p);
        Q(DMat3::from_cols(n * n.x, n * n.y, n * n.z) * w, n * d * w, d * d * w)
    };
    let mut q = vec![Q(DMat3::ZERO, DVec3::ZERO, 0.0); n];
    let t = m.topo();
    for p in &m.polys {
        let c = [pos[p.v[0] as usize], pos[p.v[1] as usize], pos[p.v[2] as usize]];
        let nn = (c[1] - c[0]).cross(c[2] - c[0]);
        let e = plane(nn.normalize_or_zero(), c[0], nn.length() * 0.5);
        p.v.iter().for_each(|v| q[*v as usize] = add(q[*v as usize], e));
    }
    for (i, e) in t.edges.iter().enumerate() {
        // Borders and the limits between materials hold their line.
        let l = &t.epolys[i];
        if l.len() != 2 || m.polys[l[0] as usize].mat != m.polys[l[1] as usize].mat {
            let (a, b) = (pos[e.0 as usize], pos[e.1 as usize]);
            let side = (b - a).cross(m.normal(l[0] as usize).as_dvec3()).normalize_or_zero();
            let k = plane(side, a, (b - a).length_squared() * 10.0);
            q[e.0 as usize] = add(q[e.0 as usize], k);
            q[e.1 as usize] = add(q[e.1 as usize], k);
        }
    }
    let cost = |q: Q, p: DVec3| (p.dot(q.0 * p) + 2.0 * q.1.dot(p) + q.2).max(0.0);
    let best = |a: DVec3, b: DVec3, q: Q| -> (f64, DVec3) {
        let mut l = vec![a, b, (a + b) * 0.5];
        let d = q.0.determinant();
        if d.abs() > 1e-12 * q.0.x_axis.length().max(1e-30).powi(3) {
            let p = q.0.inverse() * -q.1;
            if p.is_finite() && p.distance(a) < a.distance(b) * 2.0 {
                l.push(p);
            }
        }
        l.into_iter().map(|p| (cost(q, p), p)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap()
    };
    #[derive(PartialEq)]
    struct Step(f64, u32, u32, u32, u32);
    impl Eq for Step {}
    impl PartialOrd for Step {
        fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(o))
        }
    }
    impl Ord for Step {
        fn cmp(&self, o: &Self) -> std::cmp::Ordering {
            o.0.total_cmp(&self.0).then(o.1.cmp(&self.1)).then(o.2.cmp(&self.2))
        }
    }
    let mut age = vec![0u32; n];
    let mut heap = BinaryHeap::new();
    let ask = |a: u32, b: u32, q: &[Q], at: &[DVec3], age: &[u32]| {
        let (i, j) = (a as usize, b as usize);
        // Short edges first where the shape does not care.
        let c = best(at[i], at[j], add(q[i], q[j])).0 + at[i].distance_squared(at[j]) * 1e-9;
        Step(c, a, b, age[i], age[j])
    };
    t.edges.iter().for_each(|e| heap.push(ask(e.0, e.1, &q, &at, &age)));
    let mut faces = t.vpolys.clone();
    let mut to: Vec<u32> = (0..n as u32).collect();
    let mut live = vec![true; m.polys.len()];
    let mut tri: Vec<[u32; 3]> = m.polys.iter().map(|p| [p.v[0], p.v[1], p.v[2]]).collect();
    let mut count = m.polys.len();
    while count > goal {
        let Some(Step(_, a, b, x, y)) = heap.pop() else { break };
        let (i, j) = (a as usize, b as usize);
        if age[i] != x || age[j] != y || to[i] != a || to[j] != b {
            continue;
        }
        let p = best(at[i], at[j], add(q[i], q[j])).1;
        let ring = |v: usize| -> Set<u32> { faces[v].iter().filter(|f| live[**f as usize]).flat_map(|f| tri[*f as usize]).filter(|w| *w as usize != v).collect() };
        let (ra, rb) = (ring(i), ring(j));
        let shared = faces[i].iter().filter(|f| live[**f as usize] && tri[**f as usize].contains(&b)).count();
        // More common neighbours than common triangles would pinch the surface.
        if ra.intersection(&rb).count() != shared || shared == 0 || shared > 2 {
            continue;
        }
        let turns = |v: usize, o: u32| {
            faces[v].iter().filter(|f| live[**f as usize] && !tri[**f as usize].contains(&o)).any(|f| {
                let c = tri[*f as usize].map(|w| at[w as usize]);
                let d = tri[*f as usize].map(|w| if w as usize == v { p } else { at[w as usize] });
                let (n0, n1) = ((c[1] - c[0]).cross(c[2] - c[0]), (d[1] - d[0]).cross(d[2] - d[0]));
                n0.dot(n1) <= 0.2 * n0.length() * n1.length()
            })
        };
        if turns(i, b) || turns(j, a) {
            continue;
        }
        at[i] = p;
        q[i] = add(q[i], q[j]);
        to[j] = a;
        for f in std::mem::take(&mut faces[j]) {
            if !live[f as usize] {
                continue;
            }
            if tri[f as usize].contains(&a) {
                live[f as usize] = false;
                count -= 1;
            } else {
                tri[f as usize].iter_mut().filter(|w| **w == b).for_each(|w| *w = a);
                faces[i].push(f);
            }
        }
        age[i] += 1;
        let l = &faces[i];
        let mut nb: Vec<u32> = l.iter().filter(|f| live[**f as usize]).flat_map(|f| tri[*f as usize]).filter(|w| *w != a).collect();
        nb.sort_unstable();
        nb.dedup();
        for w in nb {
            heap.push(if a < w { ask(a, w, &q, &at, &age) } else { ask(w, a, &q, &at, &age) });
        }
    }
    let used = m.used();
    for (p, t) in m.polys.iter_mut().zip(&tri) {
        p.v = t.to_vec();
    }
    (0..n).for_each(|i| m.pos[i] = at[i].as_vec3());
    m.retain_polys(&live);
    m.drop_orphans(&used);
    m.prune_edges();
    Ok(())
}

/// Raises the middle of every polygon to a point.
pub fn spike(m: &mut Mesh, list: &[u32], h: f32) {
    let was = m.sel_p.clone();
    let mut sel = vec![];
    for &p in list {
        let q = m.polys[p as usize].clone();
        let c = m.add_vert(m.poly_center(p as usize) + m.normal(p as usize) * h);
        let mid = q.uvs().map(|u| u.iter().sum::<Vec2>() / u.len() as f32);
        let k = q.v.len();
        for i in 0..k {
            let mut n = Poly { v: vec![q.v[i], q.v[(i + 1) % k], c], ..q.clone() };
            if let (Some(a), Some(b), Some(c)) = (q.uv_of(q.v[i]), q.uv_of(q.v[(i + 1) % k]), mid) {
                n.set_uvs(&[a, b, c]);
            }
            if i == 0 {
                m.polys[p as usize] = n;
                sel.push(p);
            } else {
                m.polys.push(n);
                sel.push(m.polys.len() as u32 - 1);
            }
        }
    }
    if !was.is_empty() {
        m.sel_p = sel;
    }
}

/// Cuts polygons into triangles that all start at the first corner.
pub fn fan(m: &mut Mesh, list: &[u32]) {
    for &p in list {
        let q = m.polys[p as usize].clone();
        for i in 1..q.v.len().saturating_sub(1) {
            let v = vec![q.v[0], q.v[i], q.v[i + 1]];
            if i == 1 {
                m.polys[p as usize].v = v;
            } else {
                m.add_poly(v, &q);
            }
        }
    }
    m.sel_p.clear();
}

/// Removes polygons that share all their points with another one.
pub fn drop_twins(m: &mut Mesh) -> usize {
    let mut seen = std::collections::HashSet::new();
    let keep: Vec<bool> = m
        .polys
        .iter()
        .map(|p| {
            let mut k = p.v.clone();
            k.sort_unstable();
            seen.insert(k)
        })
        .collect();
    let used = m.used();
    let n = m.polys.len();
    m.retain_polys(&keep);
    m.drop_orphans(&used);
    n - m.polys.len()
}

/// Moves the points of polygons with more than three corners into one plane each.
pub fn flatten(m: &mut Mesh, list: &[u32]) {
    for _ in 0..if list.len() > 1 { 40 } else { 1 } {
        for &p in list {
            let (c, n) = (m.poly_center(p as usize), m.normal(p as usize));
            for v in m.polys[p as usize].v.clone() {
                let q = &mut m.pos[v as usize];
                *q -= n * (*q - c).dot(n);
            }
        }
    }
}

/// Evens out the spacing of points without changing the shape.
pub fn relax(m: &Mesh, verts: &[u32], rounds: usize, border: bool, hold: bool) -> Vec<(u32, Vec3)> {
    let t = m.topo();
    let blade = crate::cut::Blade::new(m);
    let mut pos = m.pos.clone();
    let open: Set<u32> = t.edges.iter().enumerate().filter(|e| t.epolys[e.0].len() == 1).flat_map(|e| [e.1.0, e.1.1]).collect();
    for _ in 0..rounds {
        let new: Vec<(u32, Vec3)> = verts
            .iter()
            .filter(|v| !t.vverts[**v as usize].is_empty() && (border || !open.contains(v)))
            .map(|v| {
                let n = &t.vverts[*v as usize];
                let n: Vec<u32> = if open.contains(v) { n.iter().copied().filter(|w| t.polys_of(ek(*v, *w)).len() == 1).collect() } else { n.clone() };
                let c = n.iter().map(|w| pos[*w as usize]).sum::<Vec3>() / n.len().max(1) as f32;
                let p = pos[*v as usize].lerp(c, 0.5);
                (*v, if hold { blade.bvh.closest(p, f32::INFINITY).map_or(p, |c| c.2) } else { p })
            })
            .collect();
        new.into_iter().for_each(|(v, p)| pos[v as usize] = p);
    }
    verts.iter().map(|v| (*v, pos[*v as usize])).collect()
}

/// Raises edges between two new rows of points beside them.
pub fn edge_extrude(m: &mut Mesh, edges: &[E], width: f32, shift: f32) {
    let sel: Set<E> = edges.iter().copied().collect();
    let t = m.topo();
    let mut n: Map<u32, Vec3> = Map::default();
    for e in edges {
        for p in t.polys_of(*e) {
            let q = m.normal(*p as usize);
            *n.entry(e.0).or_default() += q;
            *n.entry(e.1).or_default() += q;
        }
    }
    // The points where the two rows cross the edges that run away from the selection.
    let mut cuts: Map<E, Vec<u32>> = Map::default();
    let mut side: Map<(u32, u32), u32> = Map::default();
    let ends: Set<u32> = edges.iter().flat_map(|e| [e.0, e.1]).collect();
    let mut order: Vec<u32> = ends.iter().copied().collect();
    order.sort_unstable();
    for v in order {
        for w in &t.vverts[v as usize] {
            let e = ek(v, *w);
            if sel.contains(&e) {
                continue;
            }
            let l = m.pos[v as usize].distance(m.pos[*w as usize]);
            let k = (width / l.max(1e-9)).clamp(0.001, if ends.contains(w) { 0.49 } else { 0.98 });
            let c = m.add_vert(m.pos[v as usize].lerp(m.pos[*w as usize], k));
            let row = cuts.entry(e).or_default();
            if v < *w { row.insert(0, c) } else { row.push(c) }
            side.insert((v, *w), c);
        }
    }
    let faces: Vec<(u32, u32, u32)> = edges
        .iter()
        .flat_map(|e| t.polys_of(*e).iter().map(move |p| (*e, *p)))
        .filter_map(|(e, p)| {
            let v = &m.polys[p as usize].v;
            let k = v.len();
            let i = (0..k).find(|i| ek(v[*i], v[(i + 1) % k]) == e)?;
            let a = side.get(&(v[i], v[(i + k - 1) % k]))?;
            let b = side.get(&(v[(i + 1) % k], v[(i + 2) % k]))?;
            Some((p, *a, *b))
        })
        .collect();
    ops::insert_on_edges(m, &cuts, &Set::default());
    ops::split_creases(m, &cuts);
    for (p, a, b) in faces {
        ops::split_poly(m, p, a, b);
    }
    for (v, n) in n {
        m.pos[v as usize] += n.normalize_or_zero() * shift;
    }
    m.sel_e = edges.to_vec();
    m.prune_edges();
}

/// Straightens and evens out runs of edges; the ends stay.
pub fn edge_relax(m: &mut Mesh, edges: &[E], strength: f32, rounds: usize) {
    for (c, closed) in ops::chains(edges) {
        let k = c.len();
        for _ in 0..rounds {
            let p: Vec<Vec3> = c.iter().map(|v| m.pos[*v as usize]).collect();
            for i in 0..k {
                if closed || (i > 0 && i + 1 < k) {
                    m.pos[c[i] as usize] = p[i].lerp((p[(i + k - 1) % k] + p[(i + 1) % k]) * 0.5, strength * 0.5);
                }
            }
        }
    }
}

/// Cuts edges into `n` equal parts.
pub fn cut_edges(m: &mut Mesh, edges: &[E], n: usize) {
    let mut cuts: Map<E, Vec<u32>> = Map::default();
    let mut sel = vec![];
    for e in edges {
        let l: Vec<u32> = (1..n.max(1)).map(|i| m.add_vert(m.pos[e.0 as usize].lerp(m.pos[e.1 as usize], i as f32 / n as f32))).collect();
        let mut run = vec![e.0];
        run.extend(&l);
        run.push(e.1);
        sel.extend(run.windows(2).map(|w| ek(w[0], w[1])));
        cuts.insert(*e, l);
    }
    ops::insert_on_edges(m, &cuts, &Set::default());
    ops::split_creases(m, &cuts);
    m.sel_e = sel;
    m.prune_edges();
}

/// Runs of selected edges across a bevel shrink back to the corner they once were.
pub fn unbevel(m: &mut Mesh, edges: &[E]) -> usize {
    let t = m.topo();
    let sel: Set<E> = edges.iter().copied().collect();
    let mut to: Vec<u32> = (0..m.pos.len() as u32).collect();
    let mut n = 0;
    for (c, closed) in ops::chains(edges) {
        if closed || c.len() < 2 {
            continue;
        }
        // The edges that lead into both ends show where the old corner was.
        let into = |v: u32, next: u32| {
            let d = (m.pos[next as usize] - m.pos[v as usize]).normalize_or_zero();
            t.vverts[v as usize]
                .iter()
                .filter(|w| !sel.contains(&ek(v, **w)))
                .map(|w| (m.pos[v as usize] - m.pos[*w as usize]).normalize_or_zero())
                .max_by(|a, b| a.dot(d).total_cmp(&b.dot(d)))
        };
        let (a, b) = (c[0], *c.last().unwrap());
        let (Some(u), Some(v)) = (into(a, c[1]), into(b, c[c.len() - 2])) else { continue };
        let (p, q) = (m.pos[a as usize], m.pos[b as usize]);
        let w = q - p;
        let k = u.dot(v);
        let den = 1.0 - k * k;
        let mid = if den < 1e-4 {
            (p + q) * 0.5
        } else {
            let (s, r) = ((w.dot(u) - w.dot(v) * k) / den, (w.dot(u) * k - w.dot(v)) / den);
            (p + u * s + q + v * r) * 0.5
        };
        m.pos[a as usize] = mid;
        c.iter().for_each(|x| to[*x as usize] = a);
        n += 1;
    }
    m.weld(&to, false);
    n
}

/// Closes a ring of edges with a regular net of quads. With `grid` the ring must have four corners
/// with equal opposite sides, and the net runs from corner to corner.
pub fn fill_quads(m: &mut Mesh, mode: Mode, turn: i32, grid: bool) -> Result<(), String> {
    let t = m.topo();
    let mut open: Vec<(u32, u32)> = t.he.keys().filter(|e| !t.he.contains_key(&(e.1, e.0))).map(|e| (e.1, e.0)).collect();
    open.sort_unstable();
    let f = m.vert_flags(&m.sel_as_verts(mode));
    let any = m.sel_count(mode) > 0;
    let loops: Vec<Vec<u32>> = ops::loops_of(&open).into_iter().filter(|l| !any || l.iter().filter(|v| f[**v as usize]).count() >= 2).collect();
    if loops.is_empty() {
        return Err("Select the edges around a hole first".into());
    }
    let mut done = 0;
    for mut l in loops {
        let n = l.len();
        let like = t.polys_of(ek(l[0], l[1])).first().map(|p| m.polys[*p as usize].clone()).unwrap_or_default();
        let like = Poly { uv: vec![], ..like };
        let mut side = 0;
        if grid {
            let q = |i: usize| m.pos[l[i % n] as usize];
            let bend = |i: usize| (q(i + 1) - q(i)).normalize_or_zero().dot((q(i) - q(i + n - 1)).normalize_or_zero());
            let c: Vec<usize> = (0..n).filter(|i| bend(*i) < 0.7).collect();
            let &[a, b, c, d] = &c[..] else { return Err("The grid pattern needs a hole with four corners".into()) };
            if b - a != d - c || c - b != n - (d - a) {
                return Err("The opposite sides of the hole need the same number of edges".into());
            }
            l.rotate_left(a);
            side = b - a;
        }
        if n < 6 || n % 2 == 1 {
            m.add_poly(l, &like);
            done += 1;
            continue;
        }
        l.rotate_left(turn.rem_euclid(n as i32) as usize);
        // Sides of a and b edges: a + b is half the ring.
        let a = if side > 0 { side } else { (n / 4).max(1) };
        let b = n / 2 - a;
        let at = |i: usize| l[i % n];
        let p = |v: u32| m.pos[v as usize];
        let mut id = vec![vec![0u32; b + 1]; a + 1];
        for i in 0..=a {
            for j in 0..=b {
                id[i][j] = if j == 0 {
                    at(i)
                } else if i == a {
                    at(a + j)
                } else if j == b {
                    at(a + b + (a - i))
                } else if i == 0 {
                    at(2 * a + b + (b - j))
                } else {
                    u32::MAX
                };
            }
        }
        let corner = [p(id[0][0]), p(id[a][0]), p(id[a][b]), p(id[0][b])];
        let mut new = vec![];
        for i in 1..a {
            for j in 1..b {
                let (u, v) = (i as f32 / a as f32, j as f32 / b as f32);
                let s = p(id[i][0]).lerp(p(id[i][b]), v) + p(id[0][j]).lerp(p(id[a][j]), u);
                let c = corner[0].lerp(corner[1], u).lerp(corner[3].lerp(corner[2], u), v);
                new.push((i, j, s - c));
            }
        }
        for (i, j, q) in new {
            id[i][j] = m.add_vert(q);
        }
        for i in 0..a {
            for j in 0..b {
                m.add_poly(vec![id[i][j], id[i + 1][j], id[i + 1][j + 1], id[i][j + 1]], &like);
            }
        }
        done += 1;
    }
    if done == 0 { Err("There is no hole to close here".into()) } else { Ok(()) }
}

/// Continues open borders outward by one row of quads.
pub fn grow_quads(m: &mut Mesh, edges: &[E], size: f32) -> usize {
    let t = m.topo();
    let l: Vec<E> = edges.iter().copied().filter(|e| t.polys_of(*e).len() == 1).collect();
    if l.is_empty() {
        return 0;
    }
    let mut out: Map<u32, (Vec3, f32, f32)> = Map::default();
    for e in &l {
        let p = t.polys_of(*e)[0];
        let (a, b) = (m.pos[e.0 as usize], m.pos[e.1 as usize]);
        let d = (b - a).cross(m.normal(p as usize)).normalize_or_zero();
        let d = if d.dot((a + b) * 0.5 - m.poly_center(p as usize)) < 0.0 { -d } else { d };
        for v in [e.0, e.1] {
            let o = out.entry(v).or_default();
            *o = (o.0 + d, o.1 + a.distance(b), o.2 + 1.0);
        }
    }
    let by_pos: Vec<(Vec3, Vec3)> = out.iter().map(|(v, o)| (m.pos[*v as usize], o.0.normalize_or_zero() * if size > 0.0 { size } else { o.1 / o.2 })).collect();
    ops::extend_edges(m, &l, |p| p + by_pos.iter().find(|b| b.0 == p).map(|b| b.1).unwrap_or_default());
    l.len()
}

/// Opens the surface at points: every polygon around gets its own corner, pulled back a little.
pub fn tear(m: &mut Mesh, verts: &[u32], d: f32) {
    let f = m.vert_flags(verts);
    let mut first = vec![true; m.pos.len()];
    for p in 0..m.polys.len() {
        let c = m.poly_center(p);
        for i in 0..m.polys[p].v.len() {
            let v = m.polys[p].v[i];
            if v as usize >= f.len() || !f[v as usize] {
                continue;
            }
            let at = m.pos[v as usize];
            let q = at + (c - at).clamp_length_max(d.max(0.0));
            let n = m.add_vert(q);
            m.polys[p].v[i] = n;
            m.polys[p].uv.iter_mut().filter(|u| u.0 == v).for_each(|u| u.0 = n);
            first[v as usize] = false;
        }
    }
    let keep: Vec<bool> = (0..m.pos.len()).map(|i| i >= first.len() || first[i]).collect();
    m.retain_verts(&keep);
    m.prune_edges();
}

/// Makes one half of the model the exact mirror of the other.
pub fn symmetrize(m: &mut Mesh, axis: usize, center: f32, from_plus: bool) {
    let all: Vec<u32> = (0..m.polys.len() as u32).collect();
    m.clear_sel();
    ops::plane_slice(m, &all, Vec3::AXES[axis] * center, Vec3::AXES[axis]);
    let s = if from_plus { 1.0 } else { -1.0 };
    let size = m.bounds_all().map(|(a, b)| (b - a).length()).unwrap_or(1.0);
    let used = m.used();
    let keep: Vec<bool> = (0..m.polys.len()).map(|p| (m.poly_center(p)[axis] - center) * s > size * 1e-6).collect();
    m.clear_sel();
    m.retain_polys(&keep);
    m.drop_orphans(&used);
    let all: Vec<u32> = (0..m.polys.len() as u32).collect();
    ops::mirror(m, &all, axis, center, true, size * 1e-5);
}

/// Scales polygons about their own middle and moves them along their normal.
pub fn scale_offset(m: &mut Mesh, list: &[u32], scale: f32, shift: f32, group: bool, detach: bool) {
    if detach {
        let mut loose = vec![];
        for p in list {
            // Taking them off one at a time parts them from each other as well.
            if !group {
                let keep = std::mem::replace(&mut m.sel_p, vec![*p]);
                ops::split_off(m, Mode::Poly);
                m.sel_p = keep;
            }
            loose.push(*p);
        }
        if group {
            let keep = std::mem::replace(&mut m.sel_p, loose);
            ops::split_off(m, Mode::Poly);
            m.sel_p = keep;
        }
    }
    let mut uf = Uf::new(m.polys.len());
    if group {
        let f = m.poly_flags(list);
        for e in m.topo().epolys {
            e.windows(2).filter(|w| f[w[0] as usize] && f[w[1] as usize]).for_each(|w| uf.join(w[0], w[1]));
        }
    }
    let mut sets: Map<u32, Vec<u32>> = Map::default();
    list.iter().for_each(|p| sets.entry(uf.find(*p)).or_default().push(*p));
    let mut move_by = vec![(Vec3::ZERO, 0.0); m.pos.len()];
    for g in sets.values() {
        let n = g.iter().map(|p| m.normal(*p as usize) * m.area(*p as usize)).sum::<Vec3>().normalize_or_zero();
        let mut v: Vec<u32> = g.iter().flat_map(|p| m.polys[*p as usize].v.clone()).collect();
        v.sort_unstable();
        v.dedup();
        let c = v.iter().map(|v| m.pos[*v as usize]).sum::<Vec3>() / v.len().max(1) as f32;
        for v in v {
            let e = &mut move_by[v as usize];
            *e = (e.0 + (m.pos[v as usize] - c) * (scale - 1.0) + n * shift, e.1 + 1.0);
        }
    }
    move_by.iter().enumerate().filter(|b| b.1.1 > 0.0).for_each(|(i, b)| m.pos[i] += b.0 / b.1);
}

/// Copies selected edges (or all borders) into curves.
pub fn edges_to_curves(m: &mut Mesh) -> usize {
    let mut e = m.sel_e.clone();
    if e.is_empty() {
        let t = m.topo();
        e = t.edges.iter().enumerate().filter(|e| t.epolys[e.0].len() == 1).map(|e| *e.1).collect();
    }
    let l = ops::chains(&e);
    for (c, closed) in &l {
        let v = c.iter().map(|v| m.add_vert(m.pos[*v as usize])).collect();
        m.curves.push(Curve { kind: Line::Curve, v, closed: *closed });
    }
    l.len()
}

/// Places for scattered copies: spots on a surface with a random size and turn.
pub fn scatter(m: &Mesh, polys: &[u32], n: usize, seed: u32, size: f32, align: bool) -> Vec<(glam::Mat3, Vec3)> {
    use glam::{Mat3, Quat};
    let mut x = seed as u64 ^ 0x9e37_79b9_7f4a_7c15;
    let mut rnd = move || {
        x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / 16_777_216.0
    };
    let mut sum = 0.0;
    let mut tris: Vec<(f32, [Vec3; 3])> = vec![];
    for p in polys {
        for t in m.triangulate(*p as usize) {
            let q = t.map(|i| m.pos[m.polys[*p as usize].v[i] as usize]);
            sum += (q[1] - q[0]).cross(q[2] - q[0]).length();
            tris.push((sum, q));
        }
    }
    if tris.is_empty() || sum <= 0.0 {
        return vec![];
    }
    (0..n)
        .map(|_| {
            let r = rnd() * sum;
            let q = tris[tris.partition_point(|t| t.0 < r).min(tris.len() - 1)].1;
            let (a, b) = (rnd().sqrt(), rnd());
            let p = q[0] * (1.0 - a) + q[1] * (a * (1.0 - b)) + q[2] * (a * b);
            let nn = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or(Vec3::Y);
            let turn = Quat::from_rotation_y(rnd() * std::f32::consts::TAU);
            let turn = if align { Quat::from_rotation_arc(Vec3::Y, nn) * turn } else { turn };
            let s = 1.0 + (rnd() * 2.0 - 1.0) * size;
            (Mat3::from_quat(turn) * s.max(0.01), p)
        })
        .collect()
}
