//! Selection commands: grow, loops, rings, converting between points, edges and polygons.
use crate::mesh::*;
use crate::ops::{Uf, edge_ring};

pub fn all(m: &mut Mesh, mode: Mode) {
    match mode.comp() {
        Mode::Vert => {
            let h = m.hidden_verts();
            m.sel_v = (0..m.pos.len() as u32).filter(|v| !h[*v as usize]).collect()
        }
        Mode::Edge => m.sel_e = visible_edges(m),
        _ => m.sel_p = (0..m.polys.len() as u32).filter(|p| !m.polys[*p as usize].hidden).collect(),
    }
}
fn visible_edges(m: &Mesh) -> Vec<E> {
    let mut seen = Set::default();
    let mut out = vec![];
    for p in m.polys.iter().filter(|p| !p.hidden) {
        for i in 0..p.v.len() {
            let e = ek(p.v[i], p.v[(i + 1) % p.v.len()]);
            if seen.insert(e) {
                out.push(e);
            }
        }
    }
    out
}

pub fn invert(m: &mut Mesh, mode: Mode) {
    let (v, e, p): (Set<u32>, Set<E>, Set<u32>) =
        (m.sel_v.iter().copied().collect(), m.sel_e.iter().copied().collect(), m.sel_p.iter().copied().collect());
    all(m, mode);
    match mode.comp() {
        Mode::Vert => m.sel_v.retain(|x| !v.contains(x)),
        Mode::Edge => m.sel_e.retain(|x| !e.contains(x)),
        _ => m.sel_p.retain(|x| !p.contains(x)),
    }
}

/// Everything joined to the selection.
pub fn connected(m: &mut Mesh, mode: Mode) {
    let mut uf = Uf::new(m.pos.len());
    for p in m.polys.iter().filter(|p| !p.hidden) {
        p.v.iter().for_each(|v| uf.join(p.v[0], *v));
    }
    let roots: Set<u32> = m.sel_as_verts(mode).into_iter().map(|v| uf.find(v)).collect();
    all(m, mode);
    match mode.comp() {
        Mode::Vert => m.sel_v.retain(|v| roots.contains(&uf.find(*v))),
        Mode::Edge => m.sel_e.retain(|e| roots.contains(&uf.find(e.0))),
        _ => {
            let polys = &m.polys;
            m.sel_p.retain(|p| polys[*p as usize].v.first().is_some_and(|v| roots.contains(&uf.find(*v))))
        }
    }
}

pub fn grow(m: &mut Mesh, mode: Mode) {
    if m.sel_count(mode) == 0 {
        return;
    }
    let f = m.vert_flags(&m.sel_as_verts(mode));
    match mode.comp() {
        Mode::Vert => {
            let mut have = f.clone();
            for e in visible_edges(m) {
                for (a, b) in [(e.0, e.1), (e.1, e.0)] {
                    if f[a as usize] && !have[b as usize] {
                        have[b as usize] = true;
                        m.sel_v.push(b);
                    }
                }
            }
        }
        Mode::Edge => {
            let have: Set<E> = m.sel_e.iter().copied().collect();
            let more = visible_edges(m).into_iter().filter(|e| !have.contains(e) && (f[e.0 as usize] || f[e.1 as usize]));
            m.sel_e.extend(more.collect::<Vec<_>>());
        }
        _ => {
            let have = m.poly_flags(&m.sel_p);
            for (i, p) in m.polys.iter().enumerate() {
                if !have[i] && !p.hidden && p.v.iter().any(|v| f[*v as usize]) {
                    m.sel_p.push(i as u32);
                }
            }
        }
    }
}

pub fn shrink(m: &mut Mesh, mode: Mode) {
    // Whatever touches something unselected goes.
    let mut out = m.clone();
    invert(&mut out, mode);
    let f = m.vert_flags(&out.sel_as_verts(mode));
    match mode.comp() {
        Mode::Vert => {
            let t = m.topo();
            m.sel_v.retain(|v| !t.vverts[*v as usize].iter().any(|w| f[*w as usize]));
        }
        Mode::Edge => m.sel_e.retain(|e| !f[e.0 as usize] && !f[e.1 as usize]),
        _ => {
            let polys = &m.polys;
            m.sel_p.retain(|p| !polys[*p as usize].v.iter().any(|v| f[*v as usize]));
        }
    }
}

/// Follows an edge straight on through four-way crossings, or along a border.
pub fn edge_loop(t: &Topo, start: E) -> Vec<E> {
    let mut out = vec![start];
    let mut seen: Set<E> = [start].into_iter().collect();
    let border = t.polys_of(start).len() == 1;
    for (mut prev, mut v) in [(start.0, start.1), (start.1, start.0)] {
        loop {
            let e = ek(prev, v);
            let nb = &t.vverts[v as usize];
            let next = if border {
                nb.iter().copied().find(|w| *w != prev && t.polys_of(ek(v, *w)).len() == 1)
            } else {
                if nb.len() != 4 {
                    break;
                }
                let mine = t.polys_of(e);
                nb.iter().copied().find(|w| *w != prev && !t.polys_of(ek(v, *w)).iter().any(|p| mine.contains(p)))
            };
            let Some(w) = next else { break };
            if !seen.insert(ek(v, w)) {
                break;
            }
            out.push(ek(v, w));
            prev = v;
            v = w;
        }
    }
    out
}

pub fn select_loop(m: &mut Mesh, mode: Mode) -> Result<(), String> {
    let t = m.topo();
    match mode.comp() {
        Mode::Edge => {
            let mut seen = Set::default();
            let mut out = vec![];
            for e in &m.sel_e {
                for l in edge_loop(&t, *e) {
                    if seen.insert(l) {
                        out.push(l);
                    }
                }
            }
            m.sel_e = out;
        }
        Mode::Vert => {
            let f = m.vert_flags(&m.sel_v);
            let pairs: Vec<E> = t.edges.iter().copied().filter(|e| f[e.0 as usize] && f[e.1 as usize]).collect();
            if pairs.is_empty() {
                return Err("Select two neighbouring vertices to start a loop".into());
            }
            let mut have = f;
            for e in pairs {
                for l in edge_loop(&t, e) {
                    for v in [l.0, l.1] {
                        if !std::mem::replace(&mut have[v as usize], true) {
                            m.sel_v.push(v);
                        }
                    }
                }
            }
        }
        _ => {
            let mut have = m.poly_flags(&m.sel_p);
            let mut any = false;
            for i in 0..t.edges.len() {
                // `have` holds the selection as it grows, so it answers membership in O(1).
                if let [a, b] = t.epolys[i][..]
                    && have[a as usize]
                    && have[b as usize]
                {
                    any = true;
                    let (_, quads, _) = edge_ring(m, &t, t.edges[i]);
                    for q in quads {
                        if !std::mem::replace(&mut have[q as usize], true) {
                            m.sel_p.push(q);
                        }
                    }
                }
            }
            if !any {
                return Err("Select two neighbouring polygons to start a loop".into());
            }
        }
    }
    Ok(())
}

pub fn ring(m: &mut Mesh) {
    let t = m.topo();
    let mut seen = Set::default();
    let mut out = vec![];
    for e in m.sel_e.clone() {
        for (a, b) in edge_ring(m, &t, e).0 {
            if seen.insert(ek(a, b)) {
                out.push(ek(a, b));
            }
        }
    }
    m.sel_e = out;
}

/// Moves an edge selection over to the neighbouring loop.
pub fn step_loop(m: &mut Mesh, forward: bool) {
    let t = m.topo();
    let mut out = vec![];
    let mut seen = Set::default();
    for (c, closed) in crate::ops::chains(&m.sel_e) {
        // Always the same side for the same loop, whatever its stored direction.
        let turn = (c[1] < c[0]) != forward;
        let n = c.len();
        for i in 0..if closed { n } else { n - 1 } {
            let (a, b) = (c[i], c[(i + 1) % n]);
            let (a, b) = if turn { (b, a) } else { (a, b) };
            let Some(p) = t.he.get(&(a, b)) else { continue };
            let v = &m.polys[*p as usize].v;
            if v.len() == 4 {
                let j = v.iter().position(|x| *x == a).unwrap();
                let e = ek(v[(j + 2) % 4], v[(j + 3) % 4]);
                if seen.insert(e) {
                    out.push(e);
                }
            }
        }
    }
    if !out.is_empty() {
        m.sel_e = out;
    }
}

/// Carries the selection over to another component type.
pub fn convert(m: &mut Mesh, from: Mode, to: Mode) {
    let f = m.vert_flags(&m.sel_as_verts(from));
    match to.comp() {
        Mode::Vert => m.sel_v = m.sel_as_verts(from),
        Mode::Edge => {
            m.sel_e = if from.comp() == Mode::Poly {
                let mut seen = Set::default();
                let mut l = vec![];
                for p in &m.sel_p {
                    let v = &m.polys[*p as usize].v;
                    for i in 0..v.len() {
                        let e = ek(v[i], v[(i + 1) % v.len()]);
                        if seen.insert(e) {
                            l.push(e);
                        }
                    }
                }
                l
            } else {
                visible_edges(m).into_iter().filter(|e| f[e.0 as usize] && f[e.1 as usize]).collect()
            }
        }
        _ => {
            m.sel_p = if from.comp() == Mode::Edge {
                let t = m.topo();
                let mut seen = Set::default();
                m.sel_e.iter().flat_map(|e| t.polys_of(*e).to_vec()).filter(|p| !m.polys[*p as usize].hidden && seen.insert(*p)).collect()
            } else {
                (0..m.polys.len() as u32).filter(|p| !m.polys[*p as usize].hidden && m.polys[*p as usize].v.iter().all(|v| f[*v as usize])).collect()
            }
        }
    }
}

/// Edges around the selected polygons.
pub fn boundary(m: &mut Mesh) {
    let f = if m.sel_p.is_empty() { vec![true; m.polys.len()] } else { m.poly_flags(&m.sel_p) };
    m.sel_e = crate::ops::boundary_edges(m, &f).into_iter().map(|e| ek(e.0, e.1)).collect();
}

/// Adds the mirror partner of everything selected.
pub fn mirror_pick(m: &mut Mesh, mode: Mode, axis: usize) {
    let size = m.bounds_all().map(|(a, b)| (b - a).length()).unwrap_or(1.0).max(1e-6);
    let tol = size * 1e-4;
    let mut order: Vec<u32> = (0..m.pos.len() as u32).collect();
    order.sort_by(|a, b| m.pos[*a as usize][axis].total_cmp(&m.pos[*b as usize][axis]));
    let partner = |v: u32| -> Option<u32> {
        let mut q = m.pos[v as usize];
        q[axis] = -q[axis];
        let from = order.partition_point(|x| m.pos[*x as usize][axis] < q[axis] - tol);
        order[from..].iter().copied().take_while(|x| m.pos[*x as usize][axis] <= q[axis] + tol).find(|x| m.pos[*x as usize].distance(q) <= tol)
    };
    match mode.comp() {
        Mode::Vert => {
            let have: Set<u32> = m.sel_v.iter().copied().collect();
            let more: Vec<u32> = m.sel_v.iter().filter_map(|v| partner(*v)).filter(|v| !have.contains(v)).collect();
            m.sel_v.extend(more);
        }
        Mode::Edge => {
            let have: Set<E> = m.sel_e.iter().copied().collect();
            let t = m.topo();
            let more: Vec<E> = m
                .sel_e
                .iter()
                .filter_map(|e| Some(ek(partner(e.0)?, partner(e.1)?)))
                .filter(|e| !have.contains(e) && t.eid.contains_key(e))
                .collect();
            m.sel_e.extend(more);
        }
        _ => {
            let have = m.poly_flags(&m.sel_p);
            let key = |v: &[u32]| {
                let mut k = v.to_vec();
                k.sort_unstable();
                k
            };
            let index: std::collections::HashMap<Vec<u32>, u32> =
                m.polys.iter().enumerate().map(|(i, p)| (key(&p.v), i as u32)).collect();
            let more: Vec<u32> = m
                .sel_p
                .iter()
                .filter_map(|p| {
                    let v: Option<Vec<u32>> = m.polys[*p as usize].v.iter().map(|v| partner(*v)).collect();
                    index.get(&key(&v?)).copied()
                })
                .filter(|p| !have[*p as usize] && !m.polys[*p as usize].hidden)
                .collect();
            m.sel_p.extend(more);
        }
    }
}
