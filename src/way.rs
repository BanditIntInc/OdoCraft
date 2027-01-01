//! Which parts the entries of the Select tab take: loops with conditions, planes, angles, lines,
//! diagonals, what a loop closes around, weights, and named sets.
use crate::mesh::*;
pub use crate::pick::{add, route};
use crate::pick::{recall, store};

/// How a conditional loop is followed and where it ends.
#[derive(Clone, Debug, PartialEq)]
pub struct LoopRule {
    /// 0 down the middle, 1 as straight as possible.
    pub method: usize,
    pub both: bool,
    pub start: usize,
    pub selected: bool,
    pub shared: bool,
    pub sharp: bool,
    /// Edges in each direction; 0 for no limit.
    pub most: usize,
}
impl Default for LoopRule {
    fn default() -> Self {
        LoopRule { method: 0, both: true, start: 0, selected: false, shared: false, sharp: false, most: 0 }
    }
}
/// The loop through one edge, starting with it.
pub fn cond_loop(m: &Mesh, start: E, r: &LoopRule) -> Vec<E> {
    let t = m.topo();
    if !t.eid.contains_key(&start) {
        return vec![];
    }
    let taken: Vec<bool> = {
        let l: Vec<u32> = if r.selected { m.sel_e.iter().filter(|e| **e != start).flat_map(|e| [e.0, e.1]).collect() } else { vec![] };
        m.vert_flags(&l)
    };
    let mut seen: Set<E> = [start].into_iter().collect();
    let mut out = vec![start];
    let border = t.polys_of(start).len() == 1;
    for (i, (mut prev, mut v)) in [(start.0, start.1), (start.1, start.0)].into_iter().enumerate() {
        if !r.both && i != r.start {
            continue;
        }
        let mut n = 0;
        while (r.most == 0 || n < r.most) && !taken[v as usize] {
            let nb = &t.vverts[v as usize];
            let mine = t.polys_of(ek(prev, v));
            let turn = |w: u32| (m.pos[v as usize] - m.pos[prev as usize]).normalize_or_zero().dot((m.pos[w as usize] - m.pos[v as usize]).normalize_or_zero());
            let shares = |w: u32| t.polys_of(ek(v, w)).iter().any(|p| mine.contains(p));
            let mut others = nb.iter().copied().filter(|w| *w != prev);
            let next = match r.method {
                0 if border => others.find(|w| t.polys_of(ek(v, *w)).len() == 1),
                0 if nb.len() == 4 => others.find(|w| !shares(*w)),
                0 => None,
                _ => others.max_by(|a, b| turn(*a).total_cmp(&turn(*b))),
            };
            let Some(w) = next else { break };
            if r.shared && shares(w) || r.sharp && turn(w) <= 1e-4 || !seen.insert(ek(v, w)) {
                break;
            }
            out.push(ek(v, w));
            (prev, v) = (v, w);
            n += 1;
        }
    }
    out
}

/// Which polygons lie in the plane of a clicked one.
#[derive(Clone, Debug, PartialEq)]
pub struct Plane {
    pub angle: f32,
    /// 0 anywhere, 1 joined to it, 2 joined within the selection.
    pub connect: usize,
    pub range: f32,
}
impl Default for Plane {
    fn default() -> Self {
        Plane { angle: 0.0, connect: 1, range: 1.0 }
    }
}
pub fn coplanar(m: &Mesh, p: u32, r: &Plane) -> Vec<u32> {
    // Rounding must not part polygons that are drawn in one plane.
    let c = r.angle.max(0.05).to_radians().cos();
    let (n, o) = (m.normal(p as usize), m.poly_center(p as usize));
    let ok = |q: u32| !m.polys[q as usize].hidden && m.polys[q as usize].v.len() > 2 && m.normal(q as usize).dot(n) >= c;
    if r.connect == 0 {
        return (0..m.polys.len() as u32).filter(|q| *q == p || ok(*q) && (m.poly_center(*q as usize) - o).dot(n).abs() <= r.range).collect();
    }
    let sel = m.poly_flags(&m.sel_p);
    let t = m.topo();
    let mut have = vec![false; m.polys.len()];
    have[p as usize] = true;
    let mut out = vec![p];
    let mut i = 0;
    while i < out.len() {
        for e in sides(&m.polys[out[i] as usize].v) {
            for q in t.polys_of(e) {
                if !have[*q as usize] && ok(*q) && (r.connect == 1 || sel[*q as usize]) {
                    have[*q as usize] = true;
                    out.push(*q);
                }
            }
        }
        i += 1;
    }
    out
}
fn sides(v: &[u32]) -> Vec<E> {
    (0..v.len()).map(|i| ek(v[i], v[(i + 1) % v.len()])).collect()
}

/// Edges between exactly two polygons whose directions differ by an angle in this range.
pub fn sharp_between(m: &mut Mesh, min: f32, max: f32) {
    let t = m.topo();
    let l = t.edges.iter().zip(&t.epolys).filter(|(_, p)| {
        let [a, b] = p[..] else { return false };
        if m.polys[a as usize].hidden || m.polys[b as usize].hidden {
            return false;
        }
        let (a, b) = (m.normal(a as usize), m.normal(b as usize));
        // Exact for small and for large angles.
        let d = a.cross(b).length().atan2(a.dot(b)).to_degrees();
        d >= min - 1e-3 && d <= max + 1e-3
    });
    m.sel_e = l.map(|e| *e.0).collect();
}

/// How far two neighbours stand out of the plane of the first, as a part of their longest side.
fn bulge(m: &Mesh, a: u32, b: u32) -> f32 {
    let (n, o) = (m.normal(a as usize), m.pos[m.polys[a as usize].v[0] as usize]);
    let all = || m.polys[a as usize].v.iter().chain(&m.polys[b as usize].v).map(|v| m.pos[*v as usize]);
    let (low, high) = all().fold((o, o), |(l, h), p| (l.min(p), h.max(p)));
    all().map(|p| (p - o).dot(n).abs()).fold(0.0, f32::max) / (high - low).max_element().max(1e-20)
}
/// Edges between two polygons that lie in one plane.
pub fn coplanar_edges(m: &mut Mesh, flat: f32, only: Option<Vec<bool>>) {
    let t = m.topo();
    let ok = |p: u32| !m.polys[p as usize].hidden && only.as_ref().is_none_or(|f| f[p as usize]);
    let l = t.edges.iter().zip(&t.epolys).filter(|(_, p)| {
        let [a, b] = p[..] else { return false };
        // The rounding of plain numbers is not a bend.
        ok(a) && ok(b) && m.normal(a as usize).dot(m.normal(b as usize)) > 0.0 && bulge(m, a, b) <= flat.max(1e-5)
    });
    m.sel_e = l.map(|e| *e.0).collect();
}

/// Points that sit on a straight line between their two neighbours and end no other edge.
pub fn colinear(m: &mut Mesh, dist: f32) {
    let t = m.topo();
    let size = m.bounds_all().map_or(1.0, |(a, b)| (b - a).length());
    let reach = dist.max(size * 1e-6);
    let mut on = vec![false; m.pos.len()];
    let straight = |a: u32, v: u32, b: u32| {
        let (a, v, b) = (m.pos[a as usize], m.pos[v as usize], m.pos[b as usize]);
        let d = b - a;
        let k = (v - a).dot(d) / d.length_squared().max(1e-30);
        (0.0..=1.0).contains(&k) && v.distance(a + d * k) <= reach
    };
    for p in m.polys.iter().filter(|p| !p.hidden && p.v.len() > 2) {
        let n = p.v.len();
        for i in 0..n {
            let v = p.v[i];
            on[v as usize] |= t.vverts[v as usize].len() == 2 && straight(p.v[(i + n - 1) % n], v, p.v[(i + 1) % n]);
        }
    }
    for c in &m.curves {
        c.v.windows(3).for_each(|w| on[w[1] as usize] |= straight(w[0], w[1], w[2]));
    }
    m.sel_v = (0..m.pos.len() as u32).filter(|v| on[*v as usize]).collect();
}

/// Edges that cut a flat four-sided shape into two triangles. `keep` spares the borders of materials, parts and sets.
pub fn diagonal(m: &mut Mesh, flat: f32, max: f32, keep: [bool; 3]) {
    let t = m.topo();
    let mut l = vec![];
    for (i, p) in t.epolys.iter().enumerate() {
        let [a, b] = p[..] else { continue };
        let (p, q) = (&m.polys[a as usize], &m.polys[b as usize]);
        if p.v.len() != 3 || q.v.len() != 3 || p.hidden || q.hidden || m.normal(a as usize).dot(m.normal(b as usize)) <= 0.0 {
            continue;
        }
        if keep[0] && p.mat != q.mat || keep[1] && p.part != q.part || keep[2] && p.tag != q.tag || bulge(m, a, b) > flat {
            continue;
        }
        let e = t.edges[i];
        let tip = |v: &[u32]| v.iter().copied().find(|v| *v != e.0 && *v != e.1);
        let (Some(x), Some(y)) = (tip(&p.v), tip(&q.v)) else { continue };
        let at = |v: u32| m.pos[v as usize];
        let corner = |a: u32, v: u32, b: u32| (at(a) - at(v)).angle_between(at(b) - at(v)).to_degrees();
        // At the ends of the edge the corners of both triangles add up.
        let all = [corner(x, e.0, e.1) + corner(y, e.0, e.1), corner(x, e.1, e.0) + corner(y, e.1, e.0), corner(e.0, x, e.1), corner(e.0, y, e.1)];
        if all.iter().any(|c| *c > max) {
            continue;
        }
        l.push((all.iter().map(|c| (c - 90.0).abs()).sum::<f32>(), i, a, b));
    }
    // The best shapes first; every triangle belongs to one shape only.
    l.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut taken = vec![false; m.polys.len()];
    m.sel_e.clear();
    for (_, i, a, b) in l {
        if !taken[a as usize] && !taken[b as usize] {
            (taken[a as usize], taken[b as usize]) = (true, true);
            m.sel_e.push(t.edges[i]);
        }
    }
}

/// Everything inside a closed loop: the smaller side of each body that the loop cuts in two.
pub fn close_loop(m: &mut Mesh, mode: Mode) -> Result<(), String> {
    if m.sel_count(mode) == 0 {
        return Err("Select something first".into());
    }
    let mode = mode.comp();
    // Two neighbours stand for the whole loop; a loop drawn by hand may be closed already.
    if mode == Mode::Poly && m.sel_p.len() == 2 {
        crate::sel::select_loop(m, mode)?;
    }
    let t = m.topo();
    let wall_p = if mode == Mode::Poly { m.poly_flags(&m.sel_p) } else { vec![false; m.polys.len()] };
    let on = m.vert_flags(&m.sel_v);
    let picked: Set<E> = m.sel_e.iter().copied().collect();
    let wall_e = |e: &E| match mode {
        Mode::Edge => picked.contains(e),
        Mode::Vert => on[e.0 as usize] && on[e.1 as usize],
        _ => false,
    };
    let n = m.polys.len();
    let (mut body, mut piece) = (crate::ops::Uf::new(n), crate::ops::Uf::new(n));
    let mut touched = vec![];
    for (e, p) in t.edges.iter().zip(&t.epolys) {
        for w in p.windows(2) {
            body.join(w[0], w[1]);
            if wall_e(e) || wall_p[w[0] as usize] || wall_p[w[1] as usize] {
                touched.push(w[0]);
            } else {
                piece.join(w[0], w[1]);
            }
        }
    }
    let cut: Set<u32> = touched.into_iter().map(|p| body.find(p)).collect();
    // How many polygons every piece of a body has.
    let mut sizes: Map<(u32, u32), usize> = Map::default();
    for p in (0..n as u32).filter(|p| !wall_p[*p as usize]) {
        let b = body.find(p);
        if cut.contains(&b) {
            *sizes.entry((b, piece.find(p))).or_default() += 1;
        }
    }
    let mut inside: Set<u32> = Set::default();
    for b in &cut {
        let mut l: Vec<(usize, u32)> = sizes.iter().filter(|s| s.0.0 == *b).map(|s| (*s.1, s.0.1)).collect();
        l.sort();
        l.pop();
        inside.extend(l.into_iter().map(|x| x.1));
    }
    let new: Vec<u32> = (0..n as u32).filter(|p| !wall_p[*p as usize] && !m.polys[*p as usize].hidden && inside.contains(&piece.find(*p))).collect();
    if new.is_empty() {
        return Err("The selected loop does not close around anything".into());
    }
    match mode {
        Mode::Poly => add(&mut m.sel_p, new),
        Mode::Edge => {
            let l = new.iter().flat_map(|p| sides(&m.polys[*p as usize].v)).collect();
            add(&mut m.sel_e, l);
        }
        _ => {
            let l = new.iter().flat_map(|p| m.polys[*p as usize].v.clone()).collect();
            add(&mut m.sel_v, l);
        }
    }
    Ok(())
}

/// Parts by a weight at every point. `part` 0 all corners, 1 any, 2 their average; `mix` 0 add, 1 set, 2 remove.
pub fn by_value(m: &mut Mesh, mode: Mode, w: &[f32], least: f32, part: usize, mix: usize) {
    let ok = |l: &[u32]| {
        let mut x = l.iter().map(|v| w[*v as usize]);
        match part {
            0 => x.all(|x| x >= least),
            1 => x.any(|x| x >= least),
            _ => x.sum::<f32>() / l.len().max(1) as f32 >= least,
        }
    };
    fn put<T: PartialEq + Copy + std::hash::Hash + Eq>(l: &mut Vec<T>, new: Vec<T>, mix: usize) {
        match mix {
            0 => add(l, new),
            1 => *l = new,
            _ => {
                let s: std::collections::HashSet<T> = new.into_iter().collect();
                l.retain(|x| !s.contains(x));
            }
        }
    }
    match mode.comp() {
        Mode::Vert => {
            let l = (0..m.pos.len() as u32).filter(|v| ok(&[*v])).collect();
            put(&mut m.sel_v, l, mix);
        }
        Mode::Edge => {
            let l = m.topo().edges.into_iter().filter(|e| ok(&[e.0, e.1])).collect();
            put(&mut m.sel_e, l, mix);
        }
        _ => {
            let l = (0..m.polys.len() as u32).filter(|p| !m.polys[*p as usize].hidden && ok(&m.polys[*p as usize].v)).collect();
            put(&mut m.sel_p, l, mix);
        }
    }
}

/// Puts the selected parts into a set of this name, or takes them out of it.
pub fn assign(m: &mut Mesh, mode: Mode, name: &str, off: bool) -> Result<(), String> {
    if name.is_empty() {
        return Err("Give the set a name".into());
    }
    if m.sel_count(mode) == 0 {
        return Err("Select something first".into());
    }
    let kind = match mode.comp() {
        Mode::Vert => 0,
        Mode::Edge => 1,
        _ => 2,
    };
    let Some(k) = m.sets.iter().position(|s| s.name == name && s.mode == kind) else {
        if off {
            return Err(format!("There is no set \"{name}\" of this kind"));
        }
        if m.sets.iter().any(|s| s.name == name) {
            return Err(format!("\"{name}\" already holds another kind of part"));
        }
        return store(m, mode, name);
    };
    match kind {
        0 => {
            let l = m.sel_v.clone();
            let s = &mut m.sets[k].v;
            if off { s.retain(|v| !l.contains(v)) } else { add(s, l) }
        }
        1 => {
            let l = m.sel_e.clone();
            let mut s: Vec<E> = m.sets[k].v.as_chunks::<2>().0.iter().map(|c| ek(c[0], c[1])).collect();
            if off { s.retain(|e| !l.contains(e)) } else { add(&mut s, l) }
            m.sets[k].v = s.into_iter().flat_map(|e| [e.0, e.1]).collect();
        }
        _ => {
            let bit = 1 << m.sets[k].bit;
            for p in m.sel_p.clone() {
                let t = &mut m.polys[p as usize].tag;
                *t = if off { *t & !bit } else { *t | bit };
            }
        }
    }
    Ok(())
}
/// Adds what a set holds to the selection, or takes it out. Says which kind of part it is.
pub fn use_set(m: &mut Mesh, k: usize, off: bool) -> Option<Mode> {
    m.sets.get(k)?;
    let old = (m.sel_v.clone(), m.sel_e.clone(), m.sel_p.clone());
    let mode = recall(m, k);
    fn mix<T: PartialEq + Copy + std::hash::Hash + Eq>(now: &mut Vec<T>, mut old: Vec<T>, off: bool) {
        if off { old.retain(|x| !now.contains(x)) } else { add(&mut old, now.clone()) }
        *now = old;
    }
    match mode {
        Mode::Vert => mix(&mut m.sel_v, old.0, off),
        Mode::Edge => mix(&mut m.sel_e, old.1, off),
        _ => mix(&mut m.sel_p, old.2, off),
    }
    Some(mode)
}
/// Forgets a set; the parts it held stay.
pub fn drop_set(m: &mut Mesh, k: usize) {
    if k < m.sets.len() {
        let s = m.sets.remove(k);
        if s.mode == 2 {
            m.polys.iter_mut().for_each(|p| p.tag &= !(1 << s.bit));
        }
    }
}
