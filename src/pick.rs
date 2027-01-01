//! Selection by meaning: hard edges, flat areas, paths, patterns and stored sets.
use crate::mesh::*;
use glam::Vec3;

/// Edges where the surface bends more than an angle.
pub fn sharp(m: &mut Mesh, degrees: f32) {
    let t = m.topo();
    let c = degrees.to_radians().cos();
    m.sel_e = t
        .edges
        .iter()
        .enumerate()
        .filter(|(i, _)| match t.epolys[*i][..] {
            [a, b] => m.normal(a as usize).dot(m.normal(b as usize)) < c,
            _ => true,
        })
        .map(|e| *e.1)
        .collect();
}

/// Grows over neighbours that lie in the same plane (polygons) or line (points and edges).
pub fn level(m: &mut Mesh, mode: Mode, degrees: f32) {
    let t = m.topo();
    let c = degrees.to_radians().cos();
    match mode.comp() {
        Mode::Poly => {
            let mut have = m.poly_flags(&m.sel_p);
            let mut i = 0;
            while i < m.sel_p.len() {
                let p = m.sel_p[i];
                i += 1;
                let v = &m.polys[p as usize].v;
                for j in 0..v.len() {
                    for q in t.polys_of(ek(v[j], v[(j + 1) % v.len()])) {
                        if !have[*q as usize] && !m.polys[*q as usize].hidden && m.normal(p as usize).dot(m.normal(*q as usize)) >= c {
                            have[*q as usize] = true;
                            m.sel_p.push(*q);
                        }
                    }
                }
            }
        }
        Mode::Edge => {
            let mut have: Set<E> = m.sel_e.iter().copied().collect();
            let mut i = 0;
            while i < m.sel_e.len() {
                let e = m.sel_e[i];
                i += 1;
                let d = (m.pos[e.1 as usize] - m.pos[e.0 as usize]).normalize_or_zero();
                for v in [e.0, e.1] {
                    for w in &t.vverts[v as usize] {
                        let f = ek(v, *w);
                        let g = (m.pos[*w as usize] - m.pos[v as usize]).normalize_or_zero();
                        if g.dot(d).abs() >= c && have.insert(f) {
                            m.sel_e.push(f);
                        }
                    }
                }
            }
        }
        _ => {
            let [a, b] = m.sel_v[..] else { return };
            let d = (m.pos[b as usize] - m.pos[a as usize]).normalize_or_zero();
            let o = m.pos[a as usize];
            m.sel_v = (0..m.pos.len() as u32)
                .filter(|v| {
                    let p = m.pos[*v as usize] - o;
                    *v == a || *v == b || p.normalize_or_zero().dot(d).abs() >= c.max(0.99999)
                })
                .collect();
        }
    }
}

/// The shortest way over the surface between the last two selected parts.
pub fn between(m: &mut Mesh, mode: Mode) -> Result<(), String> {
    route(m, mode, false)
}
/// The same, or all the way from the first selected part to the last.
pub fn route(m: &mut Mesh, mode: Mode, whole: bool) -> Result<(), String> {
    let from = |k: usize| if whole { 0 } else { k - 2 };
    let t = m.topo();
    let bad = || Err("Select two parts of the same surface first".to_string());
    let walk = |n: usize, a: u32, b: u32, near: &dyn Fn(u32) -> Vec<(u32, f32)>| -> Option<Vec<u32>> {
        let mut d = vec![f32::INFINITY; n];
        let mut from = vec![u32::MAX; n];
        let mut heap = std::collections::BinaryHeap::new();
        d[a as usize] = 0.0;
        heap.push((std::cmp::Reverse(ordered(0.0)), a));
        while let Some((k, v)) = heap.pop() {
            if v == b {
                break;
            }
            if k.0 > ordered(d[v as usize]) {
                continue;
            }
            for (w, l) in near(v) {
                let e = d[v as usize] + l;
                if e < d[w as usize] {
                    d[w as usize] = e;
                    from[w as usize] = v;
                    heap.push((std::cmp::Reverse(ordered(e)), w));
                }
            }
        }
        let mut o = vec![b];
        while *o.last().unwrap() != a {
            let f = from[*o.last().unwrap() as usize];
            if f == u32::MAX {
                return None;
            }
            o.push(f);
        }
        o.reverse();
        Some(o)
    };
    let steps = |v: u32| t.vverts[v as usize].iter().map(|w| (*w, m.pos[v as usize].distance(m.pos[*w as usize]))).collect::<Vec<_>>();
    match mode.comp() {
        Mode::Vert => {
            let k = m.sel_v.len();
            if k < 2 {
                return bad();
            }
            let Some(l) = walk(m.pos.len(), m.sel_v[from(k)], m.sel_v[k - 1], &steps) else { return bad() };
            add(&mut m.sel_v, l);
        }
        Mode::Edge => {
            let k = m.sel_e.len();
            if k < 2 {
                return bad();
            }
            let (a, b) = (m.sel_e[from(k)], m.sel_e[k - 1]);
            let len = |l: &Vec<u32>| l.windows(2).map(|w| m.pos[w[0] as usize].distance(m.pos[w[1] as usize])).sum::<f32>();
            let l = [(a.0, b.0), (a.0, b.1), (a.1, b.0), (a.1, b.1)]
                .into_iter()
                .filter_map(|(x, y)| walk(m.pos.len(), x, y, &steps))
                .min_by(|x, y| len(x).total_cmp(&len(y)));
            let Some(l) = l else { return bad() };
            let l = l.windows(2).map(|w| ek(w[0], w[1])).collect();
            add(&mut m.sel_e, l);
        }
        _ => {
            let k = m.sel_p.len();
            if k < 2 {
                return bad();
            }
            let c: Vec<Vec3> = (0..m.polys.len()).map(|p| m.poly_center(p)).collect();
            let near = |p: u32| {
                let v = &m.polys[p as usize].v;
                (0..v.len()).flat_map(|i| t.polys_of(ek(v[i], v[(i + 1) % v.len()])).to_vec()).filter(|q| *q != p).map(|q| (q, c[p as usize].distance(c[q as usize]))).collect()
            };
            let Some(l) = walk(m.polys.len(), m.sel_p[from(k)], m.sel_p[k - 1], &near) else { return bad() };
            add(&mut m.sel_p, l);
        }
    }
    Ok(())
}
fn ordered(x: f32) -> u64 {
    // Positive floats sort like their bits.
    x.to_bits() as u64
}
pub fn add<T: PartialEq + Copy + std::hash::Hash + Eq>(l: &mut Vec<T>, more: Vec<T>) {
    let mut have: std::collections::HashSet<T> = l.iter().copied().collect();
    l.extend(more.into_iter().filter(|x| have.insert(*x)));
}

/// Repeats the step between the last two selected parts, or takes the last one back.
pub fn pattern(m: &mut Mesh, mode: Mode, more: bool) -> Result<(), String> {
    if !more {
        match mode.comp() {
            Mode::Vert => drop(m.sel_v.pop()),
            Mode::Edge => drop(m.sel_e.pop()),
            _ => drop(m.sel_p.pop()),
        }
        return Ok(());
    }
    let t = m.topo();
    let none = || Err("Select two parts that show the pattern first".to_string());
    // Edges follow the loop or ring both lie on; points and polygons go straight on.
    let next = |list: Vec<u32>, near: &dyn Fn(u32) -> Vec<u32>, at: &dyn Fn(u32) -> Vec3| -> Option<u32> {
        let k = list.len();
        let (a, b) = (*list.get(k.wrapping_sub(2))?, *list.last()?);
        // How many steps lie between the two?
        let mut dist: Map<u32, u32> = Map::default();
        dist.insert(a, 0);
        let mut row = vec![a];
        while !dist.contains_key(&b) && !row.is_empty() {
            let mut r = vec![];
            for v in &row {
                for w in near(*v) {
                    if !dist.contains_key(&w) {
                        dist.insert(w, dist[v] + 1);
                        r.push(w);
                    }
                }
            }
            row = r;
        }
        let n = *dist.get(&b)?;
        let mut dir = (at(b) - at(a)).normalize_or_zero();
        let mut now = b;
        let mut seen: Set<u32> = [a, b].into_iter().collect();
        for _ in 0..n {
            let w = near(now).into_iter().filter(|w| !seen.contains(w)).max_by(|x, y| {
                let d = |w: u32| (at(w) - at(now)).normalize_or_zero().dot(dir);
                d(*x).total_cmp(&d(*y))
            })?;
            dir = (at(w) - at(now)).normalize_or_zero();
            seen.insert(w);
            now = w;
        }
        Some(now)
    };
    match mode.comp() {
        Mode::Vert => {
            let n = next(m.sel_v.clone(), &|v| t.vverts[v as usize].clone(), &|v| m.pos[v as usize]);
            let Some(n) = n else { return none() };
            add(&mut m.sel_v, vec![n]);
        }
        Mode::Edge => {
            let ids: Vec<u32> = m.sel_e.iter().filter_map(|e| t.eid.get(e).copied()).collect();
            let near = |e: u32| -> Vec<u32> {
                let e = t.edges[e as usize];
                // Along the loop, and across to the opposite side of quads.
                let mut l: Vec<u32> = [e.0, e.1].iter().flat_map(|v| t.vverts[*v as usize].iter().map(|w| t.eid[&ek(*v, *w)]).collect::<Vec<_>>()).collect();
                for p in t.polys_of(e) {
                    let v = &m.polys[*p as usize].v;
                    if v.len() == 4 {
                        let i = (0..4).find(|i| ek(v[*i], v[(i + 1) % 4]) == e).unwrap();
                        l.push(t.eid[&ek(v[(i + 2) % 4], v[(i + 3) % 4])]);
                    }
                }
                l.retain(|x| t.edges[*x as usize] != e);
                l
            };
            let mid = |e: u32| (m.pos[t.edges[e as usize].0 as usize] + m.pos[t.edges[e as usize].1 as usize]) * 0.5;
            let Some(n) = next(ids, &near, &mid) else { return none() };
            add(&mut m.sel_e, vec![t.edges[n as usize]]);
        }
        _ => {
            let near = |p: u32| {
                let v = &m.polys[p as usize].v;
                (0..v.len()).flat_map(|i| t.polys_of(ek(v[i], v[(i + 1) % v.len()])).to_vec()).filter(|q| *q != p).collect()
            };
            let Some(n) = next(m.sel_p.clone(), &near, &|p| m.poly_center(p as usize)) else { return none() };
            add(&mut m.sel_p, vec![n]);
        }
    }
    Ok(())
}

/// Everything a falloff touches.
pub fn by_weight(m: &mut Mesh, mode: Mode, w: &[f32]) {
    let on = |v: u32| w[v as usize] > 0.001;
    match mode.comp() {
        Mode::Vert => m.sel_v = (0..m.pos.len() as u32).filter(|v| on(*v)).collect(),
        Mode::Edge => m.sel_e = m.topo().edges.into_iter().filter(|e| on(e.0) && on(e.1)).collect(),
        _ => m.sel_p = (0..m.polys.len() as u32).filter(|p| m.polys[*p as usize].v.iter().all(|v| on(*v))).collect(),
    }
}

// ---------------------------------------------------------------- stored selections

pub fn store(m: &mut Mesh, mode: Mode, name: &str) -> Result<(), String> {
    if m.sel_count(mode) == 0 {
        return Err("Select something first".into());
    }
    m.sets.retain(|s| s.name != name);
    let mut s = SelSet { name: name.into(), ..Default::default() };
    match mode.comp() {
        Mode::Vert => s.v = m.sel_v.clone(),
        Mode::Edge => {
            s.mode = 1;
            s.v = m.sel_e.iter().flat_map(|e| [e.0, e.1]).collect();
        }
        _ => {
            s.mode = 2;
            let Some(b) = (0..32u8).find(|b| !m.sets.iter().any(|s| s.mode == 2 && s.bit == *b)) else {
                return Err("There are already 32 polygon sets; delete one first".into());
            };
            s.bit = b;
            m.polys.iter_mut().for_each(|p| p.tag &= !(1 << b));
            for p in m.sel_p.clone() {
                m.polys[p as usize].tag |= 1 << b;
            }
        }
    }
    m.sets.push(s);
    Ok(())
}
/// Selects a stored set and says which kind of part it holds.
pub fn recall(m: &mut Mesh, k: usize) -> Mode {
    let s = m.sets[k].clone();
    match s.mode {
        0 => {
            m.sel_v = s.v;
            Mode::Vert
        }
        1 => {
            m.sel_e = s.v.as_chunks::<2>().0.iter().map(|c| ek(c[0], c[1])).collect();
            m.prune_edges();
            Mode::Edge
        }
        _ => {
            m.sel_p = (0..m.polys.len() as u32).filter(|p| m.polys[*p as usize].tag >> s.bit & 1 == 1).collect();
            Mode::Poly
        }
    }
}
