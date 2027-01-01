//! Polygon mesh: points, polygons, selections and the helpers every tool uses.
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// Small, fast hasher for integer keys.
#[derive(Default, Clone, Copy)]
pub struct Fx(u64);
impl Hasher for Fx {
    fn finish(&self) -> u64 {
        self.0.rotate_left(26)
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(*b as u64);
        }
    }
    fn write_u32(&mut self, v: u32) {
        self.write_u64(v as u64);
    }
    fn write_i32(&mut self, v: i32) {
        self.write_u64(v as u32 as u64);
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }
}
pub type Map<K, V> = HashMap<K, V, BuildHasherDefault<Fx>>;
pub type Set<K> = HashSet<K, BuildHasherDefault<Fx>>;

/// An undirected edge, always stored as (smaller, larger).
pub type E = (u32, u32);
pub fn ek(a: u32, b: u32) -> E {
    if a < b { (a, b) } else { (b, a) }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Mode {
    Vert,
    Edge,
    Poly,
    Mat,
    Item,
}
impl Mode {
    /// The component type the mode works on; material mode selects polygons.
    pub fn comp(self) -> Mode {
        if self == Mode::Mat { Mode::Poly } else { self }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Poly {
    pub v: Vec<u32>,
    /// Where each corner sits on the texture, looked up by point. A list that
    /// misses a corner counts as "not mapped".
    pub uv: Vec<(u32, Vec2)>,
    pub mat: u16,
    pub part: u16,
    /// One bit for every selection set the polygon is in.
    pub tag: u32,
    pub subd: bool,
    pub hidden: bool,
}

impl Poly {
    pub fn uv_of(&self, v: u32) -> Option<Vec2> {
        self.uv.iter().find(|u| u.0 == v).map(|u| u.1)
    }
    pub fn uvs(&self) -> Option<Vec<Vec2>> {
        if self.uv.is_empty() { None } else { self.v.iter().map(|v| self.uv_of(*v)).collect() }
    }
    pub fn set_uvs(&mut self, l: &[Vec2]) {
        self.uv = self.v.iter().copied().zip(l.iter().copied()).collect();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Line {
    /// Runs smoothly through its points.
    #[default]
    Curve,
    /// Point, handle, handle, point, handle, handle, point...
    Bezier,
    BSpline,
}
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Curve {
    pub kind: Line,
    pub v: Vec<u32>,
    pub closed: bool,
}
/// A number for every point: painted weights, masks, bone influence.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct VMap {
    pub name: String,
    pub val: Vec<f32>,
}
/// A stored selection. Points are single entries, edges are pairs; polygons carry a bit instead.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct SelSet {
    pub name: String,
    /// 0 points, 1 edges, 2 polygons
    pub mode: u8,
    pub v: Vec<u32>,
    pub bit: u8,
}

#[derive(Clone, Default, Debug)]
pub struct Mesh {
    pub pos: Vec<Vec3>,
    pub polys: Vec<Poly>,
    pub sel_v: Vec<u32>,
    pub sel_e: Vec<E>,
    pub sel_p: Vec<u32>,
    pub crease: Map<E, f32>,
    pub curves: Vec<Curve>,
    pub maps: Vec<VMap>,
    pub sets: Vec<SelSet>,
    /// Names of the parts from number 1 on; number 0 is "Default".
    pub parts: Vec<String>,
}

/// Neighbour tables, built when needed.
pub struct Topo {
    pub edges: Vec<E>,
    pub eid: Map<E, u32>,
    pub epolys: Vec<Vec<u32>>,
    pub vpolys: Vec<Vec<u32>>,
    pub vverts: Vec<Vec<u32>>,
    /// Directed edge -> polygon that walks it in that direction.
    pub he: Map<(u32, u32), u32>,
    /// Edges walked twice in the same direction or shared by more than two polygons.
    pub bad: Set<E>,
}
impl Topo {
    pub fn polys_of(&self, e: E) -> &[u32] {
        self.eid.get(&e).map(|i| self.epolys[*i as usize].as_slice()).unwrap_or(&[])
    }
}

pub fn newell(pts: impl Iterator<Item = Vec3> + Clone) -> Vec3 {
    let mut n = Vec3::ZERO;
    let mut it = pts.clone();
    let Some(first) = it.next() else { return n };
    let mut prev = first;
    // Relative to the first point, which keeps precision far from the origin.
    for p in it {
        n += (prev - first).cross(p - first);
        prev = p;
    }
    n
}

impl Mesh {
    pub fn add_poly(&mut self, v: Vec<u32>, like: &Poly) -> u32 {
        let uv = like.uv.iter().filter(|u| v.contains(&u.0)).copied().collect();
        self.polys.push(Poly { v, uv, mat: like.mat, part: like.part, tag: like.tag, subd: like.subd, hidden: false });
        self.polys.len() as u32 - 1
    }
    pub fn add_vert(&mut self, p: Vec3) -> u32 {
        self.pos.push(p);
        self.pos.len() as u32 - 1
    }
    /// Adds another mesh and returns (first new point, first new polygon).
    pub fn append(&mut self, o: &Mesh) -> (u32, u32) {
        let (bv, bp) = (self.pos.len() as u32, self.polys.len() as u32);
        self.pad_maps();
        for m in &o.maps {
            if !self.maps.iter().any(|x| x.name == m.name) {
                self.maps.push(VMap { name: m.name.clone(), val: vec![0.0; bv as usize] });
            }
        }
        for m in &mut self.maps {
            match o.maps.iter().find(|x| x.name == m.name) {
                Some(x) => m.val.extend((0..o.pos.len()).map(|i| x.val.get(i).copied().unwrap_or(0.0))),
                None => m.val.resize(m.val.len() + o.pos.len(), 0.0),
            }
        }
        for c in &o.curves {
            self.curves.push(Curve { v: c.v.iter().map(|v| v + bv).collect(), ..c.clone() });
        }
        self.pos.extend_from_slice(&o.pos);
        // Each source part is looked up once here, not once per polygon.
        let mut ids: HashMap<u16, u16> = HashMap::new();
        for p in &o.polys {
            let mut q = p.clone();
            if q.part > 0 && !o.parts.is_empty() {
                let src = q.part;
                q.part = *ids.entry(src).or_insert_with(|| self.part_id(&o.part_name(src)));
            }
            q.v.iter_mut().for_each(|v| *v += bv);
            q.uv.iter_mut().for_each(|u| u.0 += bv);
            q.tag = 0;
            self.polys.push(q);
        }
        for (e, w) in &o.crease {
            self.crease.insert((e.0 + bv, e.1 + bv), *w);
        }
        (bv, bp)
    }
    pub fn part_name(&self, k: u16) -> String {
        match (k, self.parts.get((k as usize).wrapping_sub(1))) {
            (0, _) => "Default".into(),
            (_, Some(n)) if !n.is_empty() => n.clone(),
            _ => format!("Part {k}"),
        }
    }
    /// The number of a part with this name, which is made when it is new.
    pub fn part_id(&mut self, name: &str) -> u16 {
        let most = self.polys.iter().map(|p| p.part as usize).max().unwrap_or(0).max(self.parts.len());
        if let Some(k) = (0..=most).find(|k| self.part_name(*k as u16) == name) {
            return k as u16;
        }
        let Ok(k) = u16::try_from(most + 1) else {
            // No number is left above the top one: reuse the lowest number no polygon has.
            let used: HashSet<u16> = self.polys.iter().map(|p| p.part).collect();
            let Some(k) = (1..=u16::MAX).find(|k| !used.contains(k)) else { return 0 };
            let i = k as usize - 1;
            if i < self.parts.len() {
                self.parts[i] = name.into();
            } else {
                self.parts.resize(i, String::new());
                self.parts.push(name.into());
            }
            return k;
        };
        self.parts.resize(most, String::new());
        self.parts.push(name.into());
        k
    }
    /// Names of all parts in use.
    pub fn parts_used(&self) -> Vec<String> {
        let mut l: Vec<u16> = self.polys.iter().map(|p| p.part).collect();
        l.sort_unstable();
        l.dedup();
        l.into_iter().map(|k| self.part_name(k)).collect()
    }
    /// Gives the points new numbers: `order[new]` is the old number.
    pub fn reorder(&mut self, order: &[u32]) {
        self.pad_maps();
        let mut to = vec![0u32; order.len()];
        order.iter().enumerate().for_each(|(new, old)| to[*old as usize] = new as u32);
        self.pos = order.iter().map(|v| self.pos[*v as usize]).collect();
        self.maps.iter_mut().for_each(|m| m.val = order.iter().map(|v| m.val[*v as usize]).collect());
        for p in &mut self.polys {
            p.v.iter_mut().for_each(|v| *v = to[*v as usize]);
            p.uv.iter_mut().for_each(|u| u.0 = to.get(u.0 as usize).copied().unwrap_or(u32::MAX));
        }
        self.curves.iter_mut().flat_map(|c| &mut c.v).for_each(|v| *v = to[*v as usize]);
        self.sets.iter_mut().flat_map(|s| &mut s.v).for_each(|v| *v = to[*v as usize]);
        self.sel_v.iter_mut().for_each(|v| *v = to[*v as usize]);
        let me = |e: E| ek(to[e.0 as usize], to[e.1 as usize]);
        self.sel_e.iter_mut().for_each(|e| *e = me(*e));
        self.crease = self.crease.iter().map(|(e, w)| (me(*e), *w)).collect();
    }
    /// Points made since the maps were filled get "unknown", which `uv::carry` fills in.
    pub fn pad_maps(&mut self) {
        let n = self.pos.len();
        self.maps.iter_mut().for_each(|m| m.val.resize(n, f32::NAN));
    }
    pub fn map(&self, name: &str) -> Option<&VMap> {
        self.maps.iter().find(|m| m.name == name)
    }
    pub fn weight(&self, name: &str, v: usize) -> f32 {
        self.map(name).and_then(|m| m.val.get(v)).copied().filter(|x| x.is_finite()).unwrap_or(0.0)
    }
    pub fn map_mut(&mut self, name: &str) -> &mut VMap {
        self.pad_maps();
        let i = self.maps.iter().position(|m| m.name == name).unwrap_or_else(|| {
            self.maps.push(VMap { name: name.into(), val: vec![0.0; self.pos.len()] });
            self.maps.len() - 1
        });
        &mut self.maps[i]
    }
    pub fn has_uv(&self) -> bool {
        self.polys.iter().any(|p| !p.uv.is_empty())
    }
    /// The curves with a selected point, or all of them when no curve point is selected.
    pub fn work_curves(&self) -> Vec<usize> {
        let f = self.vert_flags(&self.sel_v);
        let l: Vec<usize> = (0..self.curves.len()).filter(|c| self.curves[*c].v.iter().any(|v| f[*v as usize])).collect();
        if l.is_empty() { (0..self.curves.len()).collect() } else { l }
    }
    pub fn topo(&self) -> Topo {
        let n: usize = self.polys.iter().map(|p| p.v.len()).sum();
        let mut t = Topo {
            edges: Vec::with_capacity(n / 2 + 1),
            eid: Map::with_capacity_and_hasher(n / 2 + 1, Default::default()),
            epolys: Vec::with_capacity(n / 2 + 1),
            vpolys: vec![vec![]; self.pos.len()],
            vverts: vec![vec![]; self.pos.len()],
            he: Map::with_capacity_and_hasher(n, Default::default()),
            bad: Set::default(),
        };
        for (pi, p) in self.polys.iter().enumerate() {
            let k = p.v.len();
            for i in 0..k {
                let (a, b) = (p.v[i], p.v[(i + 1) % k]);
                t.vpolys[a as usize].push(pi as u32);
                if k < 2 || (k == 2 && i == 1) {
                    continue;
                }
                let e = ek(a, b);
                let id = *t.eid.entry(e).or_insert_with(|| {
                    t.edges.push(e);
                    t.epolys.push(vec![]);
                    t.vverts[a as usize].push(b);
                    t.vverts[b as usize].push(a);
                    t.edges.len() as u32 - 1
                });
                t.epolys[id as usize].push(pi as u32);
                if t.epolys[id as usize].len() > 2 || t.he.insert((a, b), pi as u32).is_some() {
                    t.bad.insert(e);
                }
            }
        }
        t
    }
    /// Unit normal, zero for polygons without area.
    pub fn normal(&self, p: usize) -> Vec3 {
        newell(self.polys[p].v.iter().map(|v| self.pos[*v as usize])).normalize_or_zero()
    }
    pub fn area(&self, p: usize) -> f32 {
        newell(self.polys[p].v.iter().map(|v| self.pos[*v as usize])).length() * 0.5
    }
    pub fn poly_center(&self, p: usize) -> Vec3 {
        let v = &self.polys[p].v;
        v.iter().map(|v| self.pos[*v as usize]).sum::<Vec3>() / v.len().max(1) as f32
    }
    pub fn has_subd(&self) -> bool {
        self.polys.iter().any(|p| p.subd)
    }
    pub fn used(&self) -> Vec<bool> {
        let mut u = vec![false; self.pos.len()];
        for p in &self.polys {
            for v in &p.v {
                u[*v as usize] = true;
            }
        }
        for v in self.curves.iter().flat_map(|c| &c.v) {
            u[*v as usize] = true;
        }
        u
    }
    /// Points that belong only to hidden polygons.
    pub fn hidden_verts(&self) -> Vec<bool> {
        let mut h = vec![false; self.pos.len()];
        if !self.polys.iter().any(|p| p.hidden) {
            return h;
        }
        for p in self.polys.iter().filter(|p| p.hidden) {
            p.v.iter().for_each(|v| h[*v as usize] = true);
        }
        for p in self.polys.iter().filter(|p| !p.hidden) {
            p.v.iter().for_each(|v| h[*v as usize] = false);
        }
        h
    }

    // ----- what a tool works on: the selection, or everything when nothing is selected
    pub fn work_polys(&self) -> Vec<u32> {
        if self.sel_p.is_empty() {
            (0..self.polys.len() as u32).filter(|p| !self.polys[*p as usize].hidden).collect()
        } else {
            self.sel_p.clone()
        }
    }
    pub fn sel_count(&self, m: Mode) -> usize {
        match m.comp() {
            Mode::Vert => self.sel_v.len(),
            Mode::Edge => self.sel_e.len(),
            _ => self.sel_p.len(),
        }
    }
    /// Points touched by the selection of this mode only (empty when nothing is selected).
    pub fn sel_as_verts(&self, m: Mode) -> Vec<u32> {
        let mut seen = vec![false; self.pos.len()];
        let mut out = vec![];
        let mut add = |v: u32| {
            if !std::mem::replace(&mut seen[v as usize], true) {
                out.push(v)
            }
        };
        match m.comp() {
            Mode::Vert => self.sel_v.iter().for_each(|v| add(*v)),
            Mode::Edge => self.sel_e.iter().for_each(|e| {
                add(e.0);
                add(e.1)
            }),
            _ => self.sel_p.iter().for_each(|p| self.polys[*p as usize].v.iter().for_each(|v| add(*v))),
        }
        out
    }
    pub fn work_verts(&self, m: Mode) -> Vec<u32> {
        if self.sel_count(m) == 0 {
            let h = self.hidden_verts();
            return (0..self.pos.len() as u32).filter(|v| !h[*v as usize]).collect();
        }
        self.sel_as_verts(m)
    }
    pub fn poly_flags(&self, list: &[u32]) -> Vec<bool> {
        let mut f = vec![false; self.polys.len()];
        list.iter().for_each(|p| f[*p as usize] = true);
        f
    }
    pub fn vert_flags(&self, list: &[u32]) -> Vec<bool> {
        let mut f = vec![false; self.pos.len()];
        list.iter().for_each(|p| f[*p as usize] = true);
        f
    }
    pub fn clear_sel(&mut self) {
        self.sel_v.clear();
        self.sel_e.clear();
        self.sel_p.clear();
    }
    pub fn bounds(&self, verts: &[u32]) -> Option<(Vec3, Vec3)> {
        let mut it = verts.iter().map(|v| self.pos[*v as usize]);
        let f = it.next()?;
        Some(it.fold((f, f), |(a, b), p| (a.min(p), b.max(p))))
    }
    pub fn bounds_all(&self) -> Option<(Vec3, Vec3)> {
        let mut it = self.pos.iter().copied();
        let f = it.next()?;
        Some(it.fold((f, f), |(a, b), p| (a.min(p), b.max(p))))
    }

    // ----- cleaning up after an edit
    /// Keeps the polygons for which `keep` is true and renumbers the selection.
    pub fn retain_polys(&mut self, keep: &[bool]) {
        let mut map = vec![u32::MAX; self.polys.len()];
        let mut n = 0;
        for (i, k) in keep.iter().enumerate() {
            if *k {
                map[i] = n;
                n += 1;
            }
        }
        let mut i = 0;
        self.polys.retain(|_| {
            i += 1;
            keep[i - 1]
        });
        self.sel_p = self.sel_p.iter().map(|p| map[*p as usize]).filter(|p| *p != u32::MAX).collect();
        self.prune_edges();
    }
    /// Removes selected or creased edges that no longer exist.
    pub fn prune_edges(&mut self) {
        if self.sel_e.is_empty() && self.crease.is_empty() {
            return;
        }
        let mut have: Set<E> = Set::default();
        for p in &self.polys {
            for i in 0..p.v.len() {
                have.insert(ek(p.v[i], p.v[(i + 1) % p.v.len()]));
            }
        }
        self.sel_e.retain(|e| have.contains(e));
        self.crease.retain(|e, _| have.contains(e));
    }
    /// Removes points no polygon uses any more. Points that were already loose stay.
    pub fn drop_orphans(&mut self, used_before: &[bool]) {
        let used = self.used();
        let keep: Vec<bool> =
            (0..self.pos.len()).map(|i| used[i] || (i < used_before.len() && !used_before[i])).collect();
        self.retain_verts(&keep);
    }
    pub fn retain_verts(&mut self, keep: &[bool]) {
        if keep.iter().all(|k| *k) {
            return;
        }
        self.pad_maps();
        let mut map = vec![u32::MAX; self.pos.len()];
        let mut n = 0u32;
        for i in 0..self.pos.len() {
            if keep[i] {
                map[i] = n;
                self.pos[n as usize] = self.pos[i];
                self.maps.iter_mut().for_each(|m| m.val[n as usize] = m.val[i]);
                n += 1;
            }
        }
        self.pos.truncate(n as usize);
        self.maps.iter_mut().for_each(|m| m.val.truncate(n as usize));
        for p in &mut self.polys {
            p.v.iter_mut().for_each(|v| *v = map[*v as usize]);
            p.uv.iter_mut().for_each(|u| u.0 = map.get(u.0 as usize).copied().unwrap_or(u32::MAX));
            p.uv.retain(|u| u.0 != u32::MAX);
        }
        for c in &mut self.curves {
            let k = c.v.len();
            c.v.iter_mut().for_each(|v| *v = map[*v as usize]);
            c.v.retain(|v| *v != u32::MAX);
            // A Bezier curve that lost single handles goes on as a plain curve.
            if c.v.len() != k && c.kind == Line::Bezier {
                c.kind = Line::Curve;
            }
        }
        self.curves.retain(|c| c.v.len() >= 2);
        for s in &mut self.sets {
            let step = if s.mode == 1 { 2 } else { 1 };
            s.v = s.v.chunks(step).filter(|c| c.iter().all(|v| map[*v as usize] != u32::MAX)).flat_map(|c| c.iter().map(|v| map[*v as usize]).collect::<Vec<_>>()).collect();
        }
        let me = |e: E| (map[e.0 as usize], map[e.1 as usize]);
        self.sel_v = self.sel_v.iter().map(|v| map[*v as usize]).filter(|v| *v != u32::MAX).collect();
        self.sel_e = self.sel_e.iter().map(|e| me(*e)).filter(|e| e.0 != u32::MAX && e.1 != u32::MAX).collect();
        self.crease =
            self.crease.iter().map(|(e, w)| (me(*e), *w)).filter(|(e, _)| e.0 != u32::MAX && e.1 != u32::MAX).collect();
    }
    /// Replaces points by others (`map[v]` = new point) and drops polygons that collapse.
    pub fn weld(&mut self, map: &[u32], keep_single: bool) {
        let used = self.used();
        for p in &mut self.polys {
            p.v.iter_mut().for_each(|v| *v = map[*v as usize]);
            p.v = tidy_loop(&p.v);
            p.uv.iter_mut().for_each(|u| u.0 = map.get(u.0 as usize).copied().unwrap_or(u32::MAX));
        }
        for c in &mut self.curves {
            c.v.iter_mut().for_each(|v| *v = map[*v as usize]);
            if c.kind != Line::Bezier {
                c.v.dedup();
            }
        }
        for s in &mut self.sets {
            s.v.iter_mut().for_each(|v| *v = map[*v as usize]);
        }
        let me = |e: E| ek(map[e.0 as usize], map[e.1 as usize]);
        let mut seen = Set::default();
        self.sel_v = self.sel_v.iter().map(|v| map[*v as usize]).filter(|v| seen.insert(*v)).collect();
        let mut seen = Set::default();
        self.sel_e = self.sel_e.iter().map(|e| me(*e)).filter(|e| e.0 != e.1 && seen.insert(*e)).collect();
        self.crease = self.crease.iter().map(|(e, w)| (me(*e), *w)).filter(|(e, _)| e.0 != e.1).collect();
        let keep: Vec<bool> = self.polys.iter().map(|p| p.v.len() >= 3 || (keep_single && p.v.len() == 1)).collect();
        self.retain_polys(&keep);
        // Welded-away points go, points that were loose and not welded stay.
        let now = self.used();
        let keep: Vec<bool> =
            (0..self.pos.len()).map(|i| now[i] || (map[i] == i as u32 && !used[i])).collect();
        self.retain_verts(&keep);
    }

    /// Splits a polygon into triangles, given as positions in its corner list.
    pub fn triangulate(&self, p: usize) -> Vec<[usize; 3]> {
        let v = &self.polys[p].v;
        let pts: Vec<Vec3> = v.iter().map(|v| self.pos[*v as usize]).collect();
        triangulate(&pts)
    }
}

/// Removes repeated neighbours from a corner loop.
pub fn tidy_loop(v: &[u32]) -> Vec<u32> {
    let mut o: Vec<u32> = Vec::with_capacity(v.len());
    for x in v {
        if o.last() != Some(x) {
            o.push(*x);
        }
    }
    while o.len() > 1 && o.first() == o.last() {
        o.pop();
    }
    // A spike (a, b, a) encloses nothing.
    let mut i = 0;
    while o.len() >= 3 && i < o.len() {
        let n = o.len();
        if o[i] == o[(i + 2) % n] {
            let (a, b) = ((i + 1) % n, (i + 2) % n);
            o.remove(a.max(b));
            o.remove(a.min(b));
            i = 0;
        } else {
            i += 1;
        }
    }
    o
}

pub fn triangulate(pts: &[Vec3]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return vec![];
    }
    if n == 3 {
        return vec![[0, 1, 2]];
    }
    let nrm = newell(pts.iter().copied()).normalize_or_zero();
    let turn = |a: usize, b: usize, c: usize| (pts[b] - pts[a]).cross(pts[c] - pts[b]).dot(nrm);
    if n == 4 {
        let (d02, d13) = (pts[0].distance_squared(pts[2]), pts[1].distance_squared(pts[3]));
        // The diagonal must run through the reflex corner if there is one.
        let ok02 = turn(3, 0, 1) < 0.0 || turn(1, 2, 3) < 0.0;
        let ok13 = turn(0, 1, 2) < 0.0 || turn(2, 3, 0) < 0.0;
        return if (d02 <= d13 * 1.0001 && !ok13) || ok02 {
            vec![[0, 1, 2], [0, 2, 3]]
        } else {
            vec![[0, 1, 3], [1, 2, 3]]
        };
    }
    let mut idx: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity(n - 2);
    while idx.len() > 3 {
        let m = idx.len();
        let mut best: Option<(f32, usize)> = None;
        for i in 0..m {
            let (a, b, c) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            let t = turn(a, b, c);
            if t <= 1e-12 {
                continue;
            }
            let inside = idx.iter().any(|&q| {
                q != a && q != b && q != c && {
                    let s = |x: usize, y: usize| (pts[y] - pts[x]).cross(pts[q] - pts[x]).dot(nrm);
                    s(a, b) >= 0.0 && s(b, c) >= 0.0 && s(c, a) >= 0.0
                        && pts[q] != pts[a] && pts[q] != pts[b] && pts[q] != pts[c]
                }
            });
            if inside {
                continue;
            }
            // Prefer well shaped ears.
            let l = pts[a].distance_squared(pts[b]) + pts[b].distance_squared(pts[c]) + pts[c].distance_squared(pts[a]);
            let q = t / l.max(1e-20);
            if best.is_none_or(|(bq, _)| q > bq) {
                best = Some((q, i));
            }
            if m > 64 {
                break;
            }
        }
        let i = best.map(|b| b.1).unwrap_or(0);
        out.push([idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]]);
        idx.remove(i);
    }
    out.push([idx[0], idx[1], idx[2]]);
    out
}
