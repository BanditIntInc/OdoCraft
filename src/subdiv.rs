//! Catmull-Clark subdivision, for the live smooth display and for the Subdivide commands.
use crate::mesh::*;
use glam::{Vec2, Vec3};

/// A refined surface that still knows which cage polygon and edge each part came from.
/// The first `cage` points are the cage points, in the same order.
pub struct Fine {
    pub pos: Vec<Vec3>,
    pub quads: Vec<[u32; 4]>,
    pub parent: Vec<u32>,
    pub lines: Vec<(E, Vec<u32>)>,
    /// Texture position of every quad corner; empty when nothing is mapped.
    pub uv: Vec<Vec2>,
}

struct Level {
    pos: Vec<Vec3>,
    faces: Vec<u32>,
    start: Vec<u32>,
    parent: Vec<u32>,
    crease: Map<E, f32>,
    lines: Vec<(E, Vec<u32>)>,
    uv: Vec<Vec2>,
}

struct Rules {
    vert: Vec<Vec3>,
    edges: Vec<E>,
    eid: Map<E, u32>,
    epos: Vec<Vec3>,
    fpos: Vec<Vec3>,
}

/// New places for points, edges and faces after one smoothing step.
fn rules(pos: &[Vec3], faces: &[u32], start: &[u32], crease: &Map<E, f32>) -> Rules {
    let nf = start.len() - 1;
    let face = |f: usize| &faces[start[f] as usize..start[f + 1] as usize];
    let fpos: Vec<Vec3> =
        (0..nf).map(|f| face(f).iter().map(|v| pos[*v as usize]).sum::<Vec3>() / face(f).len() as f32).collect();
    let mut edges: Vec<E> = Vec::with_capacity(faces.len() / 2 + 8);
    let mut eid: Map<E, u32> = Map::with_capacity_and_hasher(faces.len() / 2 + 8, Default::default());
    let mut esum: Vec<(Vec3, u32)> = Vec::with_capacity(faces.len() / 2 + 8);
    let mut fsum = vec![(Vec3::ZERO, 0u32); pos.len()];
    for f in 0..nf {
        let v = face(f);
        for i in 0..v.len() {
            let e = ek(v[i], v[(i + 1) % v.len()]);
            let id = *eid.entry(e).or_insert_with(|| {
                edges.push(e);
                esum.push((Vec3::ZERO, 0));
                edges.len() as u32 - 1
            }) as usize;
            esum[id].0 += fpos[f];
            esum[id].1 += 1;
            let s = &mut fsum[v[i] as usize];
            s.0 += fpos[f];
            s.1 += 1;
        }
    }
    let mut epos = Vec::with_capacity(edges.len());
    // Per point: sum of edge middles, number of edges, sum of sharp neighbours, sharp count, sharpness.
    let mut vs = vec![(Vec3::ZERO, 0u32, Vec3::ZERO, 0u32, 0f32); pos.len()];
    for (i, e) in edges.iter().enumerate() {
        let (a, b) = (pos[e.0 as usize], pos[e.1 as usize]);
        let mid = (a + b) * 0.5;
        let w = if esum[i].1 != 2 { 1.0 } else { crease.get(e).copied().unwrap_or(0.0).clamp(0.0, 1.0) };
        let soft = (a + b + esum[i].0) / (2.0 + esum[i].1 as f32);
        epos.push(soft.lerp(mid, w));
        for (v, o) in [(e.0, b), (e.1, a)] {
            let s = &mut vs[v as usize];
            s.0 += mid;
            s.1 += 1;
            if w > 0.0 {
                s.2 += o;
                s.3 += 1;
                s.4 += w;
            }
        }
    }
    let vert = (0..pos.len())
        .map(|i| {
            let (p, s, f) = (pos[i], &vs[i], &fsum[i]);
            if s.1 == 0 {
                return p;
            }
            let n = s.1 as f32;
            let soft = if f.1 > 0 { (f.0 / f.1 as f32 + s.0 / n * 2.0 + p * (n - 3.0)) / n } else { p };
            match s.3 {
                0 | 1 => soft,
                2 => soft.lerp((p * 6.0 + s.2) / 8.0, s.4 / 2.0),
                k => soft.lerp(p, (s.4 / k as f32).min(1.0)),
            }
        })
        .collect();
    Rules { vert, edges, eid, epos, fpos }
}

fn refine(l: &Level) -> Level {
    let r = rules(&l.pos, &l.faces, &l.start, &l.crease);
    let (nv, ne) = (l.pos.len() as u32, r.edges.len() as u32);
    let mut pos = r.vert;
    pos.extend(&r.epos);
    pos.extend(&r.fpos);
    let mut faces = Vec::with_capacity(l.faces.len() * 4);
    let mut parent = Vec::with_capacity(l.faces.len());
    let mut uv = vec![];
    for f in 0..l.parent.len() {
        let v = &l.faces[l.start[f] as usize..l.start[f + 1] as usize];
        let k = v.len();
        for i in 0..k {
            let next = nv + r.eid[&ek(v[i], v[(i + 1) % k])];
            let prev = nv + r.eid[&ek(v[(i + k - 1) % k], v[i])];
            faces.extend([v[i], next, nv + ne + f as u32, prev]);
            parent.push(l.parent[f]);
            if !l.uv.is_empty() {
                let t = &l.uv[l.start[f] as usize..l.start[f + 1] as usize];
                let mid = t.iter().sum::<Vec2>() / k as f32;
                uv.extend([t[i], (t[i] + t[(i + 1) % k]) * 0.5, mid, (t[i] + t[(i + k - 1) % k]) * 0.5]);
            }
        }
    }
    let start = (0..=parent.len() as u32).map(|i| i * 4).collect();
    let mut crease = Map::default();
    for (e, w) in &l.crease {
        if let Some(i) = r.eid.get(e) {
            crease.insert(ek(e.0, nv + i), *w);
            crease.insert(ek(e.1, nv + i), *w);
        }
    }
    let lines = l
        .lines
        .iter()
        .map(|(e, p)| {
            let mut o = Vec::with_capacity(p.len() * 2);
            for w in p.windows(2) {
                o.push(w[0]);
                o.push(nv + r.eid[&ek(w[0], w[1])]);
            }
            o.push(*p.last().unwrap());
            (*e, o)
        })
        .collect();
    Level { pos, faces, start, parent, crease, lines, uv }
}

/// Smooths the subdivision polygons of a mesh `levels` times.
pub fn subdivide(m: &Mesh, levels: u32) -> Fine {
    let mut l = Level {
        pos: m.pos.clone(),
        faces: vec![],
        start: vec![0],
        parent: vec![],
        crease: m.crease.clone(),
        lines: vec![],
        uv: vec![],
    };
    let mapped = m.has_uv();
    let mut seen: Set<E> = Set::default();
    for (i, p) in m.polys.iter().enumerate().filter(|(_, p)| p.subd && !p.hidden && p.v.len() >= 3) {
        l.faces.extend(&p.v);
        if mapped {
            l.uv.extend(p.uvs().unwrap_or_else(|| vec![Vec2::splat(f32::NAN); p.v.len()]));
        }
        l.start.push(l.faces.len() as u32);
        l.parent.push(i as u32);
        for j in 0..p.v.len() {
            let e = ek(p.v[j], p.v[(j + 1) % p.v.len()]);
            if seen.insert(e) {
                l.lines.push((e, vec![e.0, e.1]));
            }
        }
    }
    for _ in 0..levels.max(1) {
        l = refine(&l);
    }
    Fine { quads: l.faces.as_chunks::<4>().0.to_vec(), pos: l.pos, parent: l.parent, lines: l.lines, uv: l.uv }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How {
    /// Splits every polygon but keeps the shape.
    Flat,
    /// Rounds the shape through the existing points.
    Smooth,
    /// Catmull-Clark, as in the live display.
    Sds,
}

/// Splits the listed polygons into quads for good.
pub fn subdivide_mesh(m: &mut Mesh, list: &[u32], how: How) {
    let inside = m.poly_flags(list);
    let mut faces = vec![];
    let mut start = vec![0u32];
    for p in &m.polys {
        faces.extend(&p.v);
        start.push(faces.len() as u32);
    }
    let r = rules(&m.pos, &faces, &start, &m.crease);
    let nrm: Vec<Vec3> = if how == How::Smooth {
        let mut n = vec![Vec3::ZERO; m.pos.len()];
        for i in 0..m.polys.len() {
            let q = m.normal(i);
            m.polys[i].v.iter().for_each(|v| n[*v as usize] += q);
        }
        n.iter().map(|n| n.normalize_or_zero()).collect()
    } else {
        vec![]
    };
    let mut cut: Vec<u32> = vec![u32::MAX; r.edges.len()];
    let old = m.pos.clone();
    let mut edge_point = |m: &mut Mesh, e: E| -> u32 {
        let i = r.eid[&e] as usize;
        if cut[i] == u32::MAX {
            let (a, b) = (old[e.0 as usize], old[e.1 as usize]);
            let mid = (a + b) * 0.5;
            cut[i] = m.add_vert(match how {
                How::Flat => mid,
                How::Sds => r.epos[i],
                How::Smooth => {
                    let (na, nb) = (nrm[e.0 as usize], nrm[e.1 as usize]);
                    mid - (na * (b - a).dot(na) + nb * (a - b).dot(nb)) / 8.0
                }
            });
        }
        cut[i]
    };
    let mut keep = vec![true; m.polys.len()];
    let was: Set<u32> = m.sel_p.iter().copied().collect();
    let mut sel = vec![];
    for &p in list {
        let q = m.polys[p as usize].clone();
        let k = q.v.len();
        let map = q.uvs();
        if k < 3 {
            continue;
        }
        let e: Vec<u32> = (0..k).map(|i| edge_point(m, ek(q.v[i], q.v[(i + 1) % k]))).collect();
        let c = match how {
            How::Smooth => {
                let ec = e.iter().map(|v| m.pos[*v as usize]).sum::<Vec3>() / k as f32;
                ec + (ec - r.fpos[p as usize]) * 0.5
            }
            _ => r.fpos[p as usize],
        };
        let c = m.add_vert(c);
        keep[p as usize] = false;
        for i in 0..k {
            let n = m.add_poly(vec![q.v[i], e[i], c, e[(i + k - 1) % k]], &q);
            if let Some(t) = &map {
                let mid = t.iter().sum::<Vec2>() / k as f32;
                m.polys[n as usize].set_uvs(&[t[i], (t[i] + t[(i + 1) % k]) * 0.5, mid, (t[i] + t[(i + k - 1) % k]) * 0.5]);
            }
            if was.contains(&p) {
                sel.push(n);
            }
        }
    }
    if how == How::Sds {
        let mut done = vec![false; old.len()];
        for p in list {
            for v in &faces[start[*p as usize] as usize..start[*p as usize + 1] as usize] {
                if !std::mem::replace(&mut done[*v as usize], true) {
                    m.pos[*v as usize] = r.vert[*v as usize];
                }
            }
        }
    }
    // Neighbours that stay whole take over the new points on shared edges.
    for (i, p) in m.polys.iter_mut().enumerate().take(inside.len()) {
        if !inside[i] {
            let k = p.v.len();
            for j in 0..k {
                let (a, b) = (p.v[j], p.v[(j + 1) % k]);
                let c = cut[r.eid[&ek(a, b)] as usize];
                if let (true, Some(x), Some(y)) = (c != u32::MAX, p.uv_of(a), p.uv_of(b)) {
                    p.uv.push((c, (x + y) * 0.5));
                }
            }
            p.v = (0..k)
                .flat_map(|j| {
                    let c = cut[r.eid[&ek(p.v[j], p.v[(j + 1) % k])] as usize];
                    [p.v[j], c]
                })
                .filter(|v| *v != u32::MAX)
                .collect();
        }
    }
    for (e, w) in m.crease.clone() {
        if let Some(i) = r.eid.get(&e) {
            let c = cut[*i as usize];
            if c != u32::MAX {
                m.crease.remove(&e);
                m.crease.insert(ek(e.0, c), w);
                m.crease.insert(ek(e.1, c), w);
            }
        }
    }
    keep.resize(m.polys.len(), true);
    m.sel_p = sel;
    m.sel_e.clear();
    m.sel_v.clear();
    m.retain_polys(&keep);
}
