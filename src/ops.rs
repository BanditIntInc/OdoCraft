//! Operations that change the structure of a mesh: bevels, extrusions, slices, bridges and so on.
use crate::mesh::*;
use glam::{Mat3, Quat, Vec3};

pub struct Uf(Vec<u32>);
impl Uf {
    pub fn new(n: usize) -> Self {
        Uf((0..n as u32).collect())
    }
    pub fn find(&mut self, mut a: u32) -> u32 {
        while self.0[a as usize] != a {
            self.0[a as usize] = self.0[self.0[a as usize] as usize];
            a = self.0[a as usize];
        }
        a
    }
    pub fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.find(a), self.find(b));
        // The smaller number stays the representative, so results are stable.
        if a < b {
            self.0[b as usize] = a
        } else {
            self.0[a as usize] = b
        }
    }
}

// ---------------------------------------------------------------- polygon shifts

#[derive(Clone, Copy)]
pub enum Along {
    /// Every polygon moves this far along its own normal (corners are mitred).
    Normal(f32),
    /// Everything moves by the same vector.
    Fixed(Vec3),
}

pub struct Shift<'a> {
    pub along: Along,
    pub inset: f32,
    pub scale: f32,
    pub segs: usize,
    /// Leave a flipped copy behind, which gives a shell its other side.
    pub keep_base: bool,
    /// Do two neighbouring selected polygons stay connected?
    pub joined: &'a dyn Fn(u32, u32) -> bool,
}

/// Bevel, inset, extrude, smooth shift and thicken are all this one operation.
pub fn shift_polys(m: &mut Mesh, list: &[u32], s: &Shift) {
    if list.is_empty() {
        return;
    }
    let used = m.used();
    let t = m.topo();
    let inside = m.poly_flags(list);
    let mut start: Map<u32, u32> = Map::default();
    let mut n = 0u32;
    for p in list {
        start.insert(*p, n);
        n += m.polys[*p as usize].v.len() as u32;
    }
    // Which corners share a moved point?
    let mut uf = Uf::new(n as usize);
    let mut open: Set<(u32, u32)> = Set::default();
    let corner = |p: u32, v: u32| start[&p] + m.polys[p as usize].v.iter().position(|x| *x == v).unwrap() as u32;
    let mut regions = Uf::new(m.polys.len());
    for p in list {
        let v = &m.polys[*p as usize].v;
        for i in 0..v.len() {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            let e = ek(a, b);
            let q = t.polys_of(e).iter().copied().find(|q| q != p);
            match q {
                Some(q) if inside[q as usize] && !t.bad.contains(&e) && (s.joined)(*p, q) => {
                    uf.join(corner(*p, a), corner(q, a));
                    uf.join(corner(*p, b), corner(q, b));
                    regions.join(*p, q);
                }
                _ => {
                    open.insert((*p, i as u32));
                }
            }
        }
    }
    // Centre of every connected region, for the scale setting.
    let mut centers: Map<u32, (Vec3, f32)> = Map::default();
    for p in list {
        let c = centers.entry(regions.find(*p)).or_insert((Vec3::ZERO, 0.0));
        c.0 += m.poly_center(*p as usize);
        c.1 += 1.0;
    }
    struct Group {
        v: u32,
        normals: Vec<Vec3>,
        next: Vec3,
        prev: Vec3,
        has: (bool, bool),
        region: u32,
    }
    let mut groups: Map<u32, Group> = Map::default();
    let mut order = vec![];
    for p in list {
        let v = &m.polys[*p as usize].v;
        let k = v.len();
        let nrm = m.normal(*p as usize);
        for i in 0..k {
            let r = uf.find(start[p] + i as u32);
            let region = regions.find(*p);
            let g = groups.entry(r).or_insert_with(|| {
                order.push(r);
                Group { v: v[i], normals: vec![], next: Vec3::ZERO, prev: Vec3::ZERO, has: (false, false), region }
            });
            g.normals.push(nrm);
            let at = m.pos[v[i] as usize];
            if open.contains(&(*p, i as u32)) {
                g.next = m.pos[v[(i + 1) % k] as usize] - at;
                g.has.0 = true;
            }
            if open.contains(&(*p, ((i + k - 1) % k) as u32)) {
                g.prev = m.pos[v[(i + k - 1) % k] as usize] - at;
                g.has.1 = true;
            }
        }
    }
    let segs = s.segs.max(1);
    let mut rings: Map<u32, Vec<u32>> = Map::default();
    for r in &order {
        let g = &groups[r];
        let n = g.normals.iter().sum::<Vec3>().normalize_or_zero();
        let mut d = match s.along {
            Along::Fixed(v) => v,
            Along::Normal(x) => {
                let c = g.normals.iter().map(|q| q.dot(n)).sum::<f32>() / g.normals.len() as f32;
                n * (x / c.max(0.15))
            }
        };
        if s.inset != 0.0 && (g.has.0 || g.has.1) {
            let na = n.cross(g.next).normalize_or_zero();
            let nb = n.cross(-g.prev).normalize_or_zero();
            d += match g.has {
                (true, true) => (na + nb) * (s.inset / (1.0 + na.dot(nb)).max(0.08)),
                (true, false) => na * s.inset,
                _ => nb * s.inset,
            };
        }
        let at = m.pos[g.v as usize];
        if s.scale != 1.0 {
            let c = centers[&g.region];
            d += (at - c.0 / c.1) * (s.scale - 1.0);
        }
        let mut ring = vec![g.v];
        for k in 1..=segs {
            ring.push(m.add_vert(at + d * (k as f32 / segs as f32)));
        }
        rings.insert(*r, ring);
    }
    let mut new = vec![];
    let mut creases = vec![];
    for p in list {
        let old = m.polys[*p as usize].clone();
        let map = old.uvs();
        let k = old.v.len();
        let ring = |uf: &mut Uf, i: usize| rings[&uf.find(start[p] + i as u32)].clone();
        for i in 0..k {
            let (ra, rb) = (ring(&mut uf, i), ring(&mut uf, (i + 1) % k));
            if let Some(w) = m.crease.get(&ek(old.v[i], old.v[(i + 1) % k])) {
                creases.push((ek(ra[segs], rb[segs]), *w));
            }
            if open.contains(&(*p, i as u32)) {
                for j in 0..segs {
                    let mut q = Poly { v: vec![ra[j], rb[j], rb[j + 1], ra[j + 1]], hidden: false, uv: vec![], ..old.clone() };
                    if let Some(t) = &map {
                        // The new side continues the picture past the old edge.
                        let (a, b) = (t[i], t[(i + 1) % k]);
                        let (pa, pb) = (m.pos[ra[j] as usize], m.pos[rb[j] as usize]);
                        let l = (m.pos[ra[j + 1] as usize] - pa).length() / (pb - pa).length().max(1e-9);
                        let out = (b - a).perp() * -l.min(1.0);
                        q.set_uvs(&[a + out * j as f32, b + out * j as f32, b + out * (j + 1) as f32, a + out * (j + 1) as f32]);
                    }
                    new.push(q);
                }
            }
        }
        m.polys[*p as usize].v = (0..k).map(|i| ring(&mut uf, i)[segs]).collect();
        if let Some(t) = &map {
            m.polys[*p as usize].set_uvs(t);
        }
        if s.keep_base {
            let mut b = old;
            b.v.reverse();
            new.push(b);
        }
    }
    m.polys.extend(new);
    m.crease.extend(creases);
    m.drop_orphans(&used);
    m.prune_edges();
}

// ---------------------------------------------------------------- vertex fans

/// The polygons around a point in counter-clockwise order.
pub struct Fan {
    /// (polygon, outgoing neighbour, incoming neighbour)
    pub corners: Vec<(u32, u32, u32)>,
    pub closed: bool,
}

pub fn fan(m: &Mesh, t: &Topo, v: u32) -> Option<Fan> {
    let vp = &t.vpolys[v as usize];
    if vp.is_empty() || t.vverts[v as usize].iter().any(|w| t.bad.contains(&ek(v, *w))) {
        return None;
    }
    let nb = |p: u32| {
        let q = &m.polys[p as usize].v;
        let i = q.iter().position(|x| *x == v).unwrap();
        (q[(i + 1) % q.len()], q[(i + q.len() - 1) % q.len()])
    };
    // Start after a border if there is one.
    let first = vp.iter().copied().find(|p| !t.he.contains_key(&(nb(*p).0, v))).unwrap_or(vp[0]);
    let mut corners = vec![];
    let mut p = first;
    loop {
        let (a, b) = nb(p);
        corners.push((p, a, b));
        match t.he.get(&(v, b)) {
            Some(q) if *q == first => {
                return (corners.len() == vp.len()).then_some(Fan { corners, closed: true });
            }
            Some(q) if corners.len() <= vp.len() => p = *q,
            Some(_) => return None,
            None => return (corners.len() == vp.len()).then_some(Fan { corners, closed: false }),
        }
    }
}

// ---------------------------------------------------------------- edge bevel

fn profile(l: Vec3, r: Vec3, ctrl: Vec3, n: usize, depth: f32) -> Vec<Vec3> {
    let (a, b) = ((l - ctrl).normalize_or_zero(), (r - ctrl).normalize_or_zero());
    // A rational curve with this weight is an exact circular arc for equal arm lengths.
    let w = ((1.0 - a.dot(b)).max(0.0) * 0.5).sqrt();
    (1..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            // Spread the points evenly over the arc angle instead of the raw parameter.
            let half = w.clamp(0.0, 1.0).acos();
            let t = if half > 1e-3 {
                let x = ((2.0 * t - 1.0) * half).tan() / half.tan();
                (x + 1.0) * 0.5
            } else {
                t
            };
            let (b0, b1, b2) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t) * w, t * t);
            let p = (l * b0 + ctrl * b1 + r * b2) / (b0 + b1 + b2).max(1e-9);
            let c = l.lerp(r, i as f32 / n as f32);
            c + (p - c) * depth
        })
        .collect()
}

/// Solves for the sphere closest to all points; returns it only when they really lie on one.
fn fit_sphere(pts: &[Vec3]) -> Option<(Vec3, f32)> {
    let o = pts.iter().sum::<Vec3>() / pts.len() as f32;
    let ext = pts.iter().map(|p| p.distance(o)).fold(0.0, f32::max);
    if ext <= 0.0 {
        return None;
    }
    let mut a = [[0f64; 5]; 4];
    for p in pts {
        let q = (*p - o) / ext;
        let row = [q.x as f64, q.y as f64, q.z as f64, 1.0, q.length_squared() as f64];
        for i in 0..4 {
            for j in 0..5 {
                a[i][j] += row[i] * row[j];
            }
        }
    }
    for i in 0..4 {
        let p = (i..4).max_by(|x, y| a[*x][i].abs().total_cmp(&a[*y][i].abs())).unwrap();
        a.swap(i, p);
        if a[i][i].abs() < 1e-7 {
            return None;
        }
        for r in 0..4 {
            if r != i {
                let f = a[r][i] / a[i][i];
                for c in i..5 {
                    a[r][c] -= f * a[i][c];
                }
            }
        }
    }
    let x: Vec<f32> = (0..4).map(|i| (a[i][4] / a[i][i]) as f32).collect();
    let c = Vec3::new(x[0], x[1], x[2]) * 0.5;
    let r = (x[3] + c.length_squared()).max(0.0).sqrt();
    let err = pts.iter().map(|p| (((*p - o) / ext).distance(c) - r).abs()).fold(0.0, f32::max);
    (err < 0.02 && r < 8.0).then_some((c * ext + o, r * ext))
}

/// Replaces edges by a flat or rounded band. Returns false when no selected edge can be bevelled.
pub fn bevel_edges(m: &mut Mesh, edges: &[E], width: f32, level: usize, depth: f32) -> bool {
    let t = m.topo();
    let n = if level == 0 { 1 } else { 2 * level };
    let used = m.used();
    let mut fans: Map<u32, Option<Fan>> = Map::default();
    let mut list: Vec<E> = vec![];
    let mut seen: Set<E> = Set::default();
    for e in edges {
        if t.polys_of(*e).len() != 2 || t.bad.contains(e) || !seen.insert(*e) {
            continue;
        }
        let ok = [e.0, e.1].iter().all(|v| fans.entry(*v).or_insert_with(|| fan(m, &t, *v)).is_some());
        if ok {
            list.push(*e);
        }
    }
    if list.is_empty() {
        return false;
    }
    if width == 0.0 {
        return true;
    }
    let sel: Set<E> = list.iter().copied().collect();
    let mut verts: Vec<u32> = vec![];
    let mut seen: Set<u32> = Set::default();
    for e in &list {
        for v in [e.0, e.1] {
            if seen.insert(v) {
                verts.push(v);
            }
        }
    }
    // (polygon, point) -> what replaces that corner
    let mut corner: Map<(u32, u32), Vec<u32>> = Map::default();
    // (point, other end) -> curve across the band, counter-clockwise side first
    let mut curve: Map<(u32, u32), Vec<u32>> = Map::default();
    let mut caps: Vec<(Vec<u32>, u32)> = vec![];
    for &v in &verts {
        let f = fans[&v].as_ref().unwrap();
        let at = m.pos[v as usize];
        let dir = |m: &Mesh, w: u32| (m.pos[w as usize] - at).normalize_or_zero();
        // Spokes in counter-clockwise order; polygon i lies between spoke i and i+1.
        let mut spokes: Vec<u32> = f.corners.iter().map(|c| c.1).collect();
        if !f.closed {
            spokes.push(f.corners.last().unwrap().2);
        }
        let ns = spokes.len();
        let np = f.corners.len();
        let marked: Vec<usize> = (0..ns).filter(|i| sel.contains(&ek(v, spokes[*i]))).collect();
        let k = marked.len();
        let slide = |m: &mut Mesh, w: u32| {
            let l = m.pos[w as usize].distance(at);
            m.add_vert(at + dir(m, w) * width.min(l * 0.999))
        };
        // One new point per gap between neighbouring bevelled edges.
        let gap = |m: &mut Mesh, from: Option<usize>, to: Option<usize>| -> u32 {
            let free: Vec<usize> = {
                let a = from.map(|x| x + 1).unwrap_or(0);
                let mut b = to.unwrap_or(ns);
                if f.closed && from.is_some() && b < a {
                    b += ns;
                }
                (a..b).map(|x| x % ns).collect()
            };
            match (free.len(), from, to) {
                (0, Some(a), Some(b)) => {
                    let (da, db) = (dir(m, spokes[a]), dir(m, spokes[b % ns]));
                    let s = da.cross(db).length();
                    let d = if s > 0.05 { (da + db) * (width / s) } else {
                        // Nearly straight: go sideways inside the polygon.
                        let nrm = m.normal(f.corners[a % np].0 as usize);
                        nrm.cross(da) * width
                    };
                    m.add_vert(at + d)
                }
                (1, _, _) => slide(m, spokes[free[0]]),
                (_, None, _) => slide(m, spokes[0]),
                (_, _, None) => slide(m, spokes[ns - 1]),
                _ => {
                    let d: Vec3 = free.iter().map(|i| dir(m, spokes[*i])).sum();
                    m.add_vert(at + d.normalize_or_zero() * width)
                }
            }
        };
        let like = f.corners[0].0;
        if k == 1 && f.closed {
            let s = marked[0];
            let free: Vec<usize> = (1..ns).map(|i| (s + i) % ns).collect();
            let a = slide(m, spokes[free[0]]);
            let b = if free.len() == 1 { a } else { slide(m, spokes[*free.last().unwrap()]) };
            let line = curve_points(m, a, b, v, spokes[s], n, depth, true);
            corner.insert((f.corners[s].0, v), vec![a]);
            corner.insert((f.corners[(s + np - 1) % np].0, v), vec![b]);
            match free.len() {
                1 => {}
                2 => {
                    let mut r = line.clone();
                    r.reverse();
                    corner.insert((f.corners[free[0]].0, v), r);
                }
                _ => {
                    corner.insert((f.corners[free[0]].0, v), vec![v, a]);
                    corner.insert((f.corners[free[free.len() - 2]].0, v), vec![b, v]);
                    let mut cap = line.clone();
                    cap.reverse();
                    cap.push(v);
                    caps.push((cap, like));
                }
            }
            curve.insert((v, spokes[s]), line);
            continue;
        }
        // The gap after each marked spoke; open fans have one more before the first.
        let mut after = vec![0u32; k];
        let mut before = vec![0u32; k];
        if f.closed {
            for i in 0..k {
                let w = gap(m, Some(marked[i]), Some(marked[(i + 1) % k]));
                after[i] = w;
                before[(i + 1) % k] = w;
            }
        } else {
            let first = gap(m, None, Some(marked[0]));
            before[0] = first;
            for i in 0..k {
                let w = gap(m, Some(marked[i]), marked.get(i + 1).copied());
                after[i] = w;
                if i + 1 < k {
                    before[i + 1] = w;
                }
            }
        }
        // Corner points for every polygon around v.
        for i in 0..np {
            let j = marked.iter().rposition(|s| *s <= i);
            let w = match j {
                Some(j) => after[j],
                None if f.closed => after[k - 1],
                None => before[0],
            };
            corner.insert((f.corners[i].0, v), vec![w]);
        }
        let through = k == 2 && f.closed;
        let mut shared: Option<Vec<u32>> = None;
        for i in 0..k {
            let line = match (&shared, through) {
                (Some(l), true) => {
                    let mut r = l.clone();
                    r.reverse();
                    r
                }
                _ => curve_points(m, after[i], before[i], v, spokes[marked[i]], n, depth, !through),
            };
            if through {
                shared = Some(line.clone());
            }
            curve.insert((v, spokes[marked[i]]), line);
        }
        if k >= 3 && f.closed {
            let lines: Vec<Vec<u32>> = marked.iter().map(|s| curve[&(v, spokes[*s])].clone()).collect();
            if n == 1 {
                caps.push(((0..k).map(|i| before[i]).collect(), like));
            } else {
                round_cap(m, &lines, &mut caps, like, at);
            }
        } else if k >= 2 && !f.closed {
            let mut c = vec![];
            for i in 0..k {
                let mut l = curve[&(v, spokes[marked[i]])].clone();
                l.reverse();
                l.pop();
                c.extend(l);
            }
            c.push(after[k - 1]);
            caps.push((c, like));
        }
    }
    let first_new = m.polys.len();
    for (p, q) in m.polys.iter_mut().enumerate() {
        if q.v.iter().any(|v| corner.contains_key(&(p as u32, *v))) {
            let v: Vec<u32> = q.v.iter().flat_map(|v| corner.get(&(p as u32, *v)).cloned().unwrap_or(vec![*v])).collect();
            q.v = tidy_loop(&v);
        }
    }
    for e in &list {
        let (a, b) = *e;
        let Some(p1) = t.he.get(&(a, b)) else { continue };
        let like = m.polys[*p1 as usize].clone();
        let pa = &curve[&(a, b)];
        let mut pb = curve[&(b, a)].clone();
        pb.reverse();
        for k in 0..n {
            let v = tidy_loop(&[pb[k], pa[k], pa[k + 1], pb[k + 1]]);
            if v.len() >= 3 {
                m.add_poly(v, &like);
            }
        }
    }
    for (c, like) in caps {
        let v = tidy_loop(&c);
        if v.len() >= 3 {
            let l = m.polys[like as usize].clone();
            m.add_poly(v, &l);
        }
    }
    let keep: Vec<bool> = m.polys.iter().map(|p| p.v.len() >= 3).collect();
    m.sel_e.clear();
    m.sel_v.clear();
    m.sel_p = (first_new as u32..m.polys.len() as u32).collect();
    if keep.contains(&false) {
        m.retain_polys(&keep);
    }
    m.drop_orphans(&used);
    m.prune_edges();
    true
}

/// Points of the band's cross-section at `v`, from `a` to `b` (both included).
fn curve_points(m: &mut Mesh, a: u32, b: u32, v: u32, other: u32, n: usize, depth: f32, project: bool) -> Vec<u32> {
    let (l, r, at) = (m.pos[a as usize], m.pos[b as usize], m.pos[v as usize]);
    if a == b {
        return vec![a; n + 1];
    }
    let mut ctrl = at;
    if project {
        let d = (m.pos[other as usize] - at).normalize_or_zero();
        ctrl = at + d * ((l + r) * 0.5 - at).dot(d);
    }
    let mut out = vec![a];
    for p in profile(l, r, ctrl, n, depth) {
        out.push(m.add_vert(p));
    }
    out.push(b);
    out
}

/// Fills the corner between three or more rounded bands with a grid of quads.
fn round_cap(m: &mut Mesh, lines: &[Vec<u32>], caps: &mut Vec<(Vec<u32>, u32)>, like: u32, at: Vec3) {
    let k = lines.len();
    let n = lines[0].len() - 1;
    let h = n / 2;
    let rim: Vec<Vec3> = lines.iter().flatten().map(|v| m.pos[*v as usize]).collect();
    let ball = fit_sphere(&rim);
    let place = |p: Vec3| match ball {
        Some((c, r)) => c + (p - c).normalize_or_zero() * r,
        None => p,
    };
    let mids: Vec<Vec3> = lines.iter().map(|l| m.pos[l[h] as usize]).collect();
    let mut c = mids.iter().sum::<Vec3>() / k as f32;
    if ball.is_none() {
        // Keep the corner as full as its bands.
        let flat = lines.iter().map(|l| (m.pos[l[0] as usize] + m.pos[l[n] as usize]) * 0.5).sum::<Vec3>() / k as f32;
        c += (c - flat) * 0.35;
        if (c - flat).dot(at - flat) < 0.0 {
            c = flat;
        }
    }
    let c = place(c);
    let center = m.add_vert(c);
    // Spokes from each band's middle to the centre.
    let mut spoke: Vec<Vec<u32>> = vec![];
    for i in 0..k {
        let mut s = vec![lines[i][h]];
        for j in 1..h {
            s.push(m.add_vert(place(mids[i].lerp(c, j as f32 / h as f32))));
        }
        s.push(center);
        spoke.push(s);
    }
    for i in 0..k {
        // Patch at the gap between line i (its counter-clockwise end) and line i+1.
        let j = (i + 1) % k;
        let u: Vec<u32> = (0..=h).map(|x| lines[i][x]).collect();
        let w: Vec<u32> = (0..=h).map(|x| lines[j][n - x]).collect();
        let mut g = vec![vec![0u32; h + 1]; h + 1];
        for a in 0..=h {
            for b in 0..=h {
                g[a][b] = if b == 0 {
                    u[a]
                } else if a == 0 {
                    w[b]
                } else if a == h {
                    spoke[i][b]
                } else if b == h {
                    spoke[j][a]
                } else {
                    let (s, t) = (a as f32 / h as f32, b as f32 / h as f32);
                    let q = |x: u32| m.pos[x as usize];
                    let ruled = q(u[a]).lerp(q(spoke[j][a]), t) + q(w[b]).lerp(q(spoke[i][b]), s);
                    let bil = q(u[0]).lerp(q(u[h]), s).lerp(q(w[h]).lerp(c, s), t);
                    let p = place(ruled - bil);
                    m.add_vert(p)
                };
            }
        }
        for a in 0..h {
            for b in 0..h {
                caps.push((vec![g[a][b], g[a][b + 1], g[a + 1][b + 1], g[a + 1][b]], like));
            }
        }
    }
}

/// Cuts the corners off at points.
pub fn bevel_verts(m: &mut Mesh, list: &[u32], width: f32) {
    if width == 0.0 {
        return;
    }
    let t = m.topo();
    let used = m.used();
    let mut corner: Map<(u32, u32), Vec<u32>> = Map::default();
    let mut caps = vec![];
    let old = m.pos.clone();
    let chosen = m.vert_flags(list);
    for &v in list {
        let Some(f) = fan(m, &t, v) else { continue };
        let at = old[v as usize];
        let mut mk = |w: u32| {
            let d = old[w as usize] - at;
            let max = if chosen[w as usize] { 0.4999 } else { 0.999 };
            m.pos.push(at + d.normalize_or_zero() * width.min(d.length() * max));
            m.pos.len() as u32 - 1
        };
        let mut p: Vec<u32> = f.corners.iter().map(|c| mk(c.1)).collect();
        if !f.closed {
            p.push(mk(f.corners.last().unwrap().2));
        }
        for (i, c) in f.corners.iter().enumerate() {
            corner.insert((c.0, v), vec![p[(i + 1) % p.len()], p[i]]);
        }
        caps.push((p, f.corners[0].0));
    }
    for (i, q) in m.polys.iter_mut().enumerate() {
        q.v = q.v.iter().flat_map(|v| corner.get(&(i as u32, *v)).cloned().unwrap_or(vec![*v])).collect();
    }
    for (c, like) in caps {
        if c.len() >= 3 {
            let l = m.polys[like as usize].clone();
            m.add_poly(c, &l);
        }
    }
    m.clear_sel();
    m.drop_orphans(&used);
    m.prune_edges();
}

/// Pulls points out into spikes along their normals, with a ring of new points around them.
pub fn extrude_verts(m: &mut Mesh, list: &[u32], width: f32, shift: f32) {
    let t = m.topo();
    let mut todo = vec![];
    for &v in list {
        if let Some(f) = fan(m, &t, v) {
            let n: Vec3 = f.corners.iter().map(|c| m.normal(c.0 as usize)).sum();
            todo.push((v, f, n.normalize_or_zero()));
        }
    }
    let old = m.pos.clone();
    let mut corner: Map<(u32, u32), (u32, u32)> = Map::default();
    for (v, f, n) in &todo {
        let at = old[*v as usize];
        let mut mk = |w: u32| {
            let d = old[w as usize] - at;
            m.pos.push(at + d.normalize_or_zero() * width.min(d.length() * 0.4999));
            m.pos.len() as u32 - 1
        };
        let mut p: Vec<u32> = f.corners.iter().map(|c| mk(c.1)).collect();
        if !f.closed {
            p.push(mk(f.corners.last().unwrap().2));
        }
        for (i, c) in f.corners.iter().enumerate() {
            corner.insert((c.0, *v), (p[(i + 1) % p.len()], p[i]));
        }
        m.pos[*v as usize] = at + *n * shift;
    }
    let mut tris = vec![];
    for (i, q) in m.polys.iter_mut().enumerate() {
        let like = q.clone();
        q.v = q
            .v
            .iter()
            .flat_map(|v| match corner.get(&(i as u32, *v)) {
                Some((a, b)) => {
                    tris.push((vec![*a, *v, *b], like.clone()));
                    vec![*a, *b]
                }
                None => vec![*v],
            })
            .collect();
    }
    for (v, like) in tris {
        m.add_poly(v, &like);
    }
    m.prune_edges();
}

// ---------------------------------------------------------------- slicing

/// Puts points onto edges. The lists run from the edge's smaller point to its larger one.
pub fn insert_on_edges(m: &mut Mesh, cuts: &Map<E, Vec<u32>>, skip: &Set<u32>) {
    for (i, p) in m.polys.iter_mut().enumerate() {
        if skip.contains(&(i as u32)) {
            continue;
        }
        let k = p.v.len();
        let mut out = Vec::with_capacity(k);
        for i in 0..k {
            let (a, b) = (p.v[i], p.v[(i + 1) % k]);
            out.push(a);
            if let Some(c) = cuts.get(&ek(a, b)) {
                if let (Some(s), Some(t)) = (p.uv_of(a), p.uv_of(b)) {
                    let (x, y) = (m.pos[a as usize], m.pos[b as usize]);
                    let l = x.distance(y).max(1e-12);
                    p.uv.extend(c.iter().map(|v| (*v, s.lerp(t, (m.pos[*v as usize].distance(x) / l).min(1.0)))));
                }
                if a < b {
                    out.extend(c)
                } else {
                    out.extend(c.iter().rev())
                }
            }
        }
        if out.len() != k {
            p.v = out;
        }
    }
}

pub fn split_creases(m: &mut Mesh, cuts: &Map<E, Vec<u32>>) {
    for (e, c) in cuts {
        if let Some(w) = m.crease.remove(e) {
            let mut l = vec![e.0];
            l.extend(c);
            l.push(e.1);
            for p in l.windows(2) {
                m.crease.insert(ek(p[0], p[1]), w);
            }
        }
    }
}

/// The band of quads crossed when cutting straight through an edge.
/// Edges come with a consistent direction, quads in between.
pub fn edge_ring(m: &Mesh, t: &Topo, start: E) -> (Vec<(u32, u32)>, Vec<u32>, bool) {
    let step = |p: u32, a: u32, b: u32| -> Option<(u32, u32)> {
        let v = &m.polys[p as usize].v;
        if v.len() != 4 || m.polys[p as usize].hidden {
            return None;
        }
        let i = v.iter().position(|x| *x == a)?;
        if v[(i + 1) % 4] == b {
            Some((v[(i + 3) % 4], v[(i + 2) % 4]))
        } else {
            Some((v[(i + 1) % 4], v[(i + 2) % 4]))
        }
    };
    let mut edges = vec![start];
    let mut quads: Vec<u32> = vec![];
    let mut seen: Set<u32> = Set::default();
    for (side, first) in t.polys_of(ek(start.0, start.1)).to_vec().into_iter().take(2).enumerate() {
        let (mut p, mut e) = (first, start);
        let mut run = vec![];
        loop {
            if seen.contains(&p) {
                break;
            }
            let Some(n) = step(p, e.0, e.1) else { break };
            seen.insert(p);
            if ek(n.0, n.1) == ek(start.0, start.1) {
                for (p, n) in run {
                    edges.push(n);
                    quads.push(p);
                }
                quads.push(p);
                return (edges, quads, true);
            }
            run.push((p, n));
            let Some(q) = t.polys_of(ek(n.0, n.1)).iter().find(|q| **q != p) else { break };
            p = *q;
            e = n;
        }
        for (p, n) in run {
            if side == 0 {
                edges.push(n);
                quads.push(p);
            } else {
                edges.insert(0, n);
                quads.insert(0, p);
            }
        }
    }
    (edges, quads, false)
}

/// Cuts around the bands that cross the given edges. The new edges become the selection.
pub fn loop_slice(m: &mut Mesh, edges: &[E], at: &[f32]) {
    if at.is_empty() {
        return;
    }
    let mut at = at.to_vec();
    at.sort_by(f32::total_cmp);
    let mut done: Set<E> = Set::default();
    let mut made: Vec<E> = vec![];
    for &e in edges {
        if done.contains(&e) {
            continue;
        }
        let t = m.topo();
        if !t.eid.contains_key(&e) {
            continue;
        }
        let (ring, quads, _) = edge_ring(m, &t, e);
        let mut cuts: Map<E, Vec<u32>> = Map::default();
        for (a, b) in &ring {
            done.insert(ek(*a, *b));
            let (pa, pb) = (m.pos[*a as usize], m.pos[*b as usize]);
            let mut l: Vec<u32> = at.iter().map(|t| m.add_vert(pa.lerp(pb, *t))).collect();
            if a > b {
                l.reverse();
            }
            cuts.insert(ek(*a, *b), l);
        }
        let get = |a: u32, b: u32| {
            let mut l = cuts[&ek(a, b)].clone();
            if a > b {
                l.reverse();
            }
            l
        };
        for &q in &quads {
            let v = m.polys[q as usize].v.clone();
            // Find the pair of opposite cut edges that belong to this ring.
            let r = if cuts.contains_key(&ek(v[0], v[1])) && cuts.contains_key(&ek(v[2], v[3])) { 0 } else { 1 };
            let (a, b, c, d) = (v[r], v[r + 1], v[(r + 2) % 4], v[(r + 3) % 4]);
            let (x, y) = (get(a, b), get(d, c));
            let like = m.polys[q as usize].clone();
            let sel = m.sel_p.contains(&q);
            let mut prev = (a, d);
            for i in 0..=x.len() {
                let next = if i < x.len() { (x[i], y[i]) } else { (b, c) };
                let loopv = vec![prev.0, next.0, next.1, prev.1];
                if i == 0 {
                    m.polys[q as usize].v = loopv;
                } else {
                    let n = m.add_poly(loopv, &like);
                    if sel {
                        m.sel_p.push(n);
                    }
                }
                if i < x.len() {
                    made.push(ek(next.0, next.1));
                }
                prev = next;
            }
        }
        insert_on_edges(m, &cuts, &quads.iter().copied().collect());
        split_creases(m, &cuts);
    }
    m.sel_e = made;
    m.sel_v.clear();
    m.prune_edges();
}

/// Cuts polygons with an endless plane. The cut edges become the edge selection.
pub fn plane_slice(m: &mut Mesh, list: &[u32], origin: Vec3, normal: Vec3) {
    let n = normal.normalize_or_zero();
    if n == Vec3::ZERO {
        return;
    }
    let size = m.bounds_all().map(|(a, b)| (b - a).length()).unwrap_or(1.0).max(1e-6);
    let eps = size * 1e-5;
    let dist: Vec<f32> = m.pos.iter().map(|p| (*p - origin).dot(n)).map(|d| if d.abs() < eps { 0.0 } else { d }).collect();
    let mut cuts: Map<E, Vec<u32>> = Map::default();
    for p in list {
        let v = m.polys[*p as usize].v.clone();
        for i in 0..v.len() {
            let e = ek(v[i], v[(i + 1) % v.len()]);
            let (da, db) = (dist[e.0 as usize], dist[e.1 as usize]);
            if da * db < 0.0 && !cuts.contains_key(&e) {
                let p = m.pos[e.0 as usize].lerp(m.pos[e.1 as usize], da / (da - db));
                let id = m.add_vert(p);
                cuts.insert(e, vec![id]);
            }
        }
    }
    insert_on_edges(m, &cuts, &Set::default());
    split_creases(m, &cuts);
    let on = |v: u32| v as usize >= dist.len() || dist[v as usize] == 0.0;
    let mut made = vec![];
    let chosen: Set<u32> = m.sel_p.iter().copied().collect();
    for &p in list {
        let pn = m.normal(p as usize);
        let line = pn.cross(n).normalize_or_zero();
        let v = m.polys[p as usize].v.clone();
        let mut hits: Vec<u32> = v.iter().copied().filter(|v| on(*v)).collect();
        if hits.len() < 2 || line == Vec3::ZERO {
            continue;
        }
        hits.sort_by(|a, b| m.pos[*a as usize].dot(line).total_cmp(&m.pos[*b as usize].dot(line)));
        let mut parts = vec![p];
        for w in hits.windows(2) {
            let (a, b) = (w[0], w[1]);
            for i in 0..parts.len() {
                let q = parts[i];
                if let Some(new) = split_poly_inside(m, q, a, b) {
                    parts.push(new);
                    made.push(ek(a, b));
                    if chosen.contains(&p) {
                        m.sel_p.push(new);
                    }
                    break;
                }
            }
        }
    }
    m.sel_v.clear();
    m.sel_e = made;
    m.prune_edges();
}

/// Splits a polygon between two of its points, if the line runs through its inside.
pub fn split_poly_inside(m: &mut Mesh, p: u32, a: u32, b: u32) -> Option<u32> {
    let v = &m.polys[p as usize].v;
    let k = v.len();
    let (i, j) = (v.iter().position(|x| *x == a)?, v.iter().position(|x| *x == b)?);
    if (i + 1) % k == j || (j + 1) % k == i {
        return None;
    }
    let mid = (m.pos[a as usize] + m.pos[b as usize]) * 0.5;
    let n = m.normal(p as usize);
    let inside = triangulate(&v.iter().map(|v| m.pos[*v as usize]).collect::<Vec<_>>()).iter().any(|t| {
        let q: Vec<Vec3> = t.iter().map(|i| m.pos[v[*i] as usize]).collect();
        let e = (q[1] - q[0]).length().max((q[2] - q[0]).length());
        (0..3).all(|i| (q[(i + 1) % 3] - q[i]).cross(mid - q[i]).dot(n) > -1e-5 * e * e)
    });
    if inside { split_poly(m, p, a, b) } else { None }
}

pub fn split_poly(m: &mut Mesh, p: u32, a: u32, b: u32) -> Option<u32> {
    let v = m.polys[p as usize].v.clone();
    let k = v.len();
    let (i, j) = (v.iter().position(|x| *x == a)?, v.iter().position(|x| *x == b)?);
    if i == j || (i + 1) % k == j || (j + 1) % k == i {
        return None;
    }
    let walk = |from: usize, to: usize| {
        let mut o = vec![v[from]];
        let mut x = from;
        while x != to {
            x = (x + 1) % k;
            o.push(v[x]);
        }
        o
    };
    let like = m.polys[p as usize].clone();
    m.polys[p as usize].v = walk(i, j);
    Some(m.add_poly(walk(j, i), &like))
}

/// Connects selected points that share a polygon.
pub fn connect_verts(m: &mut Mesh, list: &[u32]) -> usize {
    let mut made = vec![];
    let f = m.vert_flags(list);
    for p in 0..m.polys.len() {
        let hits: Vec<u32> = m.polys[p].v.iter().copied().filter(|v| f[*v as usize]).collect();
        if hits.len() == 2 {
            if split_poly(m, p as u32, hits[0], hits[1]).is_some() {
                made.push(ek(hits[0], hits[1]));
            }
        } else if hits.len() > 2 {
            let mut parts = vec![p as u32];
            for i in 0..hits.len() {
                let (a, b) = (hits[i], hits[(i + 1) % hits.len()]);
                if let Some(n) = parts.clone().iter().find_map(|q| split_poly(m, *q, a, b)) {
                    parts.push(n);
                    made.push(ek(a, b));
                }
            }
        }
    }
    let n = made.len();
    m.sel_e = made;
    n
}

/// Adds a point in the middle of each edge and returns the new points.
pub fn add_edge_points(m: &mut Mesh, edges: &[E], at: f32) -> Vec<u32> {
    let mut cuts: Map<E, Vec<u32>> = Map::default();
    let mut out = vec![];
    for e in edges {
        let p = m.pos[e.0 as usize].lerp(m.pos[e.1 as usize], at);
        let v = m.add_vert(p);
        cuts.insert(*e, vec![v]);
        out.push(v);
    }
    insert_on_edges(m, &cuts, &Set::default());
    split_creases(m, &cuts);
    m.sel_v = out.clone();
    m.prune_edges();
    out
}

// ---------------------------------------------------------------- edges outward, sweeps, bridges

/// Gives each edge the direction in which its polygon does not walk it, so new faces match.
fn face_dir(t: &Topo, e: E) -> (u32, u32) {
    if t.he.contains_key(&e) { (e.1, e.0) } else { e }
}

/// Grows new faces from edges; `place` moves the copies.
pub fn extend_edges(m: &mut Mesh, edges: &[E], place: impl Fn(Vec3) -> Vec3) {
    let t = m.topo();
    let mut copy: Map<u32, u32> = Map::default();
    let mut made = vec![];
    for e in edges {
        let (a, b) = face_dir(&t, *e);
        let mut c = |v: u32| {
            *copy.entry(v).or_insert_with(|| {
                m.pos.push(place(m.pos[v as usize]));
                m.pos.len() as u32 - 1
            })
        };
        let (a2, b2) = (c(a), c(b));
        let like = t.polys_of(*e).first().map(|p| m.polys[*p as usize].clone()).unwrap_or_default();
        m.add_poly(vec![a, b, b2, a2], &like);
        made.push(ek(a2, b2));
    }
    m.sel_e = made;
    m.sel_v.clear();
}

pub fn radial_sweep(m: &mut Mesh, mode: Mode, sides: usize, axis: Vec3, center: Vec3, start: f32, end: f32, offset: f32) {
    let t = m.topo();
    let whole = ((end - start).abs() - 360.0).abs() < 0.01 && offset == 0.0;
    let mut like = Poly::default();
    let polys = if mode.comp() == Mode::Poly || m.sel_e.is_empty() { m.sel_p.clone() } else { vec![] };
    let edges: Vec<(u32, u32)> = if !polys.is_empty() {
        like = m.polys[polys[0] as usize].clone();
        boundary_edges(m, &m.poly_flags(&polys))
    } else {
        m.sel_e.iter().map(|e| face_dir(&t, *e)).collect()
    };
    if edges.is_empty() {
        return;
    }
    if polys.is_empty()
        && let Some(p) = t.polys_of(ek(edges[0].0, edges[0].1)).first()
    {
        like = m.polys[*p as usize].clone();
    }
    // Chain edges run consistently so that all bands face the same way.
    let edges = if polys.is_empty() { orient_chain(&edges) } else { edges };
    let mut verts: Vec<u32> = vec![];
    let mut seen = Set::default();
    let mut all: Vec<u32> = edges.iter().flat_map(|e| [e.0, e.1]).collect();
    for p in &polys {
        all.extend(&m.polys[*p as usize].v);
    }
    for v in all {
        if seen.insert(v) {
            verts.push(v);
        }
    }
    let rot = |a: f32, p: Vec3, k: f32| center + Quat::from_axis_angle(axis, a.to_radians()) * (p - center) + axis * offset * k;
    let base: Vec<Vec3> = verts.iter().map(|v| m.pos[*v as usize]).collect();
    // Points on the axis stay single.
    let on_axis: Vec<bool> = base.iter().map(|p| (*p - center).cross(axis).length() < 1e-6 && offset == 0.0).collect();
    let n = sides.max(if whole { 3 } else { 1 });
    let mut rings: Vec<Map<u32, u32>> = vec![];
    for k in 0..if whole { n } else { n + 1 } {
        let f = k as f32 / n as f32;
        let ang = start + (end - start) * f;
        let mut r = Map::default();
        for (i, v) in verts.iter().enumerate() {
            let id = if k == 0 {
                m.pos[*v as usize] = rot(ang, base[i], 0.0);
                *v
            } else if on_axis[i] {
                *v
            } else {
                m.add_vert(rot(ang, base[i], f))
            };
            r.insert(*v, id);
        }
        rings.push(r);
    }
    let first_new = m.polys.len();
    for k in 0..n {
        let (r0, r1) = (&rings[k], &rings[(k + 1) % rings.len()]);
        for (a, b) in &edges {
            let v = tidy_loop(&[r0[a], r0[b], r1[b], r1[a]]);
            if v.len() >= 3 {
                m.add_poly(v, &like);
            }
        }
    }
    if !polys.is_empty() {
        // Decide by the first band whether the sweep turned the shape inside out.
        if whole {
            let mut keep = vec![true; m.polys.len()];
            polys.iter().for_each(|p| keep[*p as usize] = false);
            m.retain_polys(&keep);
        } else {
            let last = rings.last().unwrap().clone();
            for p in &polys {
                let q = m.polys[*p as usize].clone();
                m.polys[*p as usize].v.reverse();
                m.add_poly(q.v.iter().map(|v| last[v]).collect(), &q);
            }
        }
    }
    let _ = first_new;
    m.clear_sel();
    let vol: f32 = signed_volume(m, None);
    if whole && vol < 0.0 && polys.len() + edges.len() > 0 && m.topo().epolys.iter().all(|p| p.len() == 2) {
        m.polys.iter_mut().for_each(|p| p.v.reverse());
    }
}

/// Turns loose edges so that they follow each other.
fn orient_chain(edges: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = vec![];
    for c in chains(&edges.iter().map(|e| ek(e.0, e.1)).collect::<Vec<_>>()) {
        let given: Set<(u32, u32)> = edges.iter().copied().collect();
        let mut run: Vec<(u32, u32)> = c.0.windows(2).map(|w| (w[0], w[1])).collect();
        if c.1 {
            run.push((*c.0.last().unwrap(), c.0[0]));
        }
        let same = run.iter().filter(|e| given.contains(e)).count();
        if same * 2 < run.len() {
            run = run.iter().rev().map(|e| (e.1, e.0)).collect();
        }
        out.extend(run);
    }
    out
}

/// Orders loose edges into strings of points: (points, closed).
pub fn chains(edges: &[E]) -> Vec<(Vec<u32>, bool)> {
    let mut nb: Map<u32, Vec<u32>> = Map::default();
    for e in edges {
        nb.entry(e.0).or_default().push(e.1);
        nb.entry(e.1).or_default().push(e.0);
    }
    let mut left: Set<E> = edges.iter().copied().collect();
    let mut out = vec![];
    let mut starts: Vec<u32> = edges.iter().flat_map(|e| [e.0, e.1]).filter(|v| nb[v].len() != 2).collect();
    starts.extend(edges.iter().map(|e| e.0));
    for s in starts {
        loop {
            let Some(n) = nb[&s].iter().find(|n| left.contains(&ek(s, **n))) else { break };
            let mut c = vec![s, *n];
            left.remove(&ek(s, *n));
            while let Some(n) = {
                let v = *c.last().unwrap();
                if nb[&v].len() == 2 && v != s { nb[&v].iter().find(|n| left.contains(&ek(v, **n))) } else { None }
            } {
                left.remove(&ek(*c.last().unwrap(), *n));
                c.push(*n);
            }
            let closed = c.len() > 2 && c.first() == c.last();
            if closed {
                c.pop();
            }
            out.push((c, closed));
        }
    }
    out
}

/// Directed edges around a set of polygons.
pub fn boundary_edges(m: &Mesh, inside: &[bool]) -> Vec<(u32, u32)> {
    let mut have: Set<(u32, u32)> = Set::default();
    let mut list = vec![];
    for (i, p) in m.polys.iter().enumerate().filter(|(i, _)| inside[*i]) {
        let _ = i;
        for j in 0..p.v.len() {
            let e = (p.v[j], p.v[(j + 1) % p.v.len()]);
            have.insert(e);
            list.push(e);
        }
    }
    list.retain(|e| !have.contains(&(e.1, e.0)));
    list
}

pub fn loops_of(edges: &[(u32, u32)]) -> Vec<Vec<u32>> {
    let mut next: Map<u32, Vec<u32>> = Map::default();
    edges.iter().for_each(|e| next.entry(e.0).or_default().push(e.1));
    let mut out = vec![];
    for e in edges {
        let mut c = vec![];
        let mut v = e.0;
        while let Some(n) = next.get_mut(&v).and_then(|l| l.pop()) {
            c.push(v);
            v = n;
            if v == e.0 {
                break;
            }
        }
        if c.len() >= 3 && v == e.0 {
            out.push(c);
        }
    }
    out
}

/// Joins two polygons, two groups of polygons or two edge chains with a tunnel or band.
pub fn bridge(m: &mut Mesh, mode: Mode, segs: usize, twist: i32) -> Result<(), String> {
    let used = m.used();
    let (mut a, mut b, closed, like);
    if mode.comp() == Mode::Poly {
        let l = loops_of(&boundary_edges(m, &m.poly_flags(&m.sel_p)));
        if l.len() != 2 {
            return Err("Bridge needs two separate polygons or polygon groups".into());
        }
        like = m.polys[m.sel_p[0] as usize].clone();
        let mut keep = vec![true; m.polys.len()];
        m.sel_p.iter().for_each(|p| keep[*p as usize] = false);
        m.retain_polys(&keep);
        a = l[0].clone();
        b = l[1].clone();
        b.reverse();
        closed = true;
    } else {
        let c = chains(&m.sel_e);
        if c.len() != 2 || c[0].1 != c[1].1 {
            return Err("Bridge needs two edge loops or two rows of edges".into());
        }
        let t = m.topo();
        like = t.polys_of(m.sel_e[0]).first().map(|p| m.polys[*p as usize].clone()).unwrap_or_default();
        a = c[0].0.clone();
        b = c[1].0.clone();
        closed = c[0].1;
        // New faces must walk the first border the other way round than its polygon does.
        if t.he.contains_key(&(a[0], a[1])) {
            a.reverse();
        }
        let p = |v: &u32| m.pos[*v as usize];
        if closed {
            if t.he.contains_key(&(b[1], b[0])) {
                b.reverse();
            }
        } else if p(&a[0]).distance(p(&b[0])) + p(a.last().unwrap()).distance(p(b.last().unwrap()))
            > p(&a[0]).distance(p(b.last().unwrap())) + p(a.last().unwrap()).distance(p(&b[0]))
        {
            b.reverse();
        }
    }
    if closed {
        // Start both loops where the connecting lines are shortest.
        let (na, nb) = (a.len(), b.len());
        let cost = |s: usize| -> f32 {
            (0..na).map(|i| m.pos[a[i] as usize].distance_squared(m.pos[b[(s + i * nb / na) % nb] as usize])).sum()
        };
        let s = (0..nb).min_by(|x, y| cost(*x).total_cmp(&cost(*y))).unwrap();
        b.rotate_left((s as i32 + twist).rem_euclid(nb as i32) as usize);
        a.push(a[0]);
        b.push(b[0]);
    }
    // Walk both sides at equal pace; different counts give triangles in between.
    let (na, nb) = (a.len() - 1, b.len() - 1);
    let mut pairs = vec![(0usize, 0usize)];
    let (mut i, mut j) = (0, 0);
    while i < na || j < nb {
        let (fi, fj) = ((i + 1) as f32 / na as f32, (j + 1) as f32 / nb as f32);
        if (fi - fj).abs() < 0.5 / na.max(nb) as f32 {
            i += 1;
            j += 1;
        } else if (fi < fj && i < na) || j >= nb {
            i += 1;
        } else {
            j += 1;
        }
        pairs.push((i, j));
    }
    let segs = segs.max(1);
    let mut made: Map<(u32, u32), Vec<u32>> = Map::default();
    let mut line = |m: &mut Mesh, i: usize, j: usize| {
        let (x, y) = (a[i], b[j]);
        made.entry((x, y))
            .or_insert_with(|| {
                let mut l = vec![x];
                for k in 1..segs {
                    l.push(m.add_vert(m.pos[x as usize].lerp(m.pos[y as usize], k as f32 / segs as f32)));
                }
                l.push(y);
                l
            })
            .clone()
    };
    m.clear_sel();
    for w in pairs.windows(2) {
        let (l, r) = (line(m, w[0].0, w[0].1), line(m, w[1].0, w[1].1));
        for k in 0..segs {
            let v = tidy_loop(&[l[k], r[k], r[k + 1], l[k + 1]]);
            if v.len() >= 3 {
                let p = m.add_poly(v, &like);
                m.sel_p.push(p);
            }
        }
    }
    m.drop_orphans(&used);
    Ok(())
}

// ---------------------------------------------------------------- copies

pub fn mirror(m: &mut Mesh, polys: &[u32], axis: usize, center: f32, merge: bool, dist: f32) {
    let mut map: Map<u32, u32> = Map::default();
    let first = m.polys.len();
    for p in polys {
        let q = m.polys[*p as usize].clone();
        let mut v: Vec<u32> = vec![];
        for x in &q.v {
            let id = *map.entry(*x).or_insert_with(|| {
                let mut s = m.pos[*x as usize];
                s[axis] = 2.0 * center - s[axis];
                m.pos.push(s);
                m.pos.len() as u32 - 1
            });
            v.push(id);
        }
        v.reverse();
        let mut q = q;
        q.uv.iter_mut().for_each(|u| u.0 = map.get(&u.0).copied().unwrap_or(u32::MAX));
        m.add_poly(v, &q);
    }
    let cr: Vec<(E, f32)> =
        m.crease.iter().filter_map(|(e, w)| Some((ek(*map.get(&e.0)?, *map.get(&e.1)?), *w))).collect();
    m.crease.extend(cr);
    if merge {
        let mut to: Vec<u32> = (0..m.pos.len() as u32).collect();
        for (a, b) in &map {
            if m.pos[*a as usize].distance(m.pos[*b as usize]) <= dist {
                to[*b as usize] = *a;
                m.pos[*a as usize][axis] = center;
            }
        }
        // A polygon lying in the mirror plane would double up.
        let flat: Vec<bool> = (0..m.polys.len())
            .map(|i| i < first || !m.polys[i].v.iter().all(|v| to[*v as usize] != *v))
            .collect();
        m.retain_polys(&flat);
        m.weld(&to, false);
    }
}

pub fn copies(m: &mut Mesh, polys: &[u32], places: &[(Mat3, Vec3)]) {
    let src = extract(m, polys);
    for (r, t) in places {
        let mut c = src.clone();
        c.pos.iter_mut().for_each(|p| *p = *r * *p + *t);
        if r.determinant() < 0.0 {
            c.polys.iter_mut().for_each(|p| p.v.reverse());
        }
        m.append(&c);
    }
}

/// Copies polygons with their points into a mesh of their own.
pub fn extract(m: &Mesh, polys: &[u32]) -> Mesh {
    let mut o = Mesh { parts: m.parts.clone(), ..Default::default() };
    let mut map: Map<u32, u32> = Map::default();
    for p in polys {
        let q = &m.polys[*p as usize];
        let v = q
            .v
            .iter()
            .map(|v| {
                *map.entry(*v).or_insert_with(|| {
                    o.pos.push(m.pos[*v as usize]);
                    o.pos.len() as u32 - 1
                })
            })
            .collect();
        let uv = q.uv.iter().filter_map(|u| Some((*map.get(&u.0)?, u.1))).collect();
        o.polys.push(Poly { v, uv, hidden: false, ..q.clone() });
    }
    for k in &m.maps {
        let mut val = vec![0.0; o.pos.len()];
        map.iter().for_each(|(a, b)| val[*b as usize] = k.val.get(*a as usize).copied().unwrap_or(0.0));
        o.maps.push(VMap { name: k.name.clone(), val });
    }
    for (e, w) in &m.crease {
        if let (Some(a), Some(b)) = (map.get(&e.0), map.get(&e.1)) {
            o.crease.insert(ek(*a, *b), *w);
        }
    }
    o.prune_edges();
    o
}

// ---------------------------------------------------------------- cleaning, joining, removing

/// Joins points closer than `dist`. Returns how many went away.
pub fn merge_verts(m: &mut Mesh, list: &[u32], dist: f32, keep_single: bool) -> usize {
    let cell = dist.max(1e-7) * 1.0001;
    let key = |p: Vec3| {
        let q = (p / cell).floor();
        (q.x as i64 as u64, q.y as i64 as u64, q.z as i64 as u64)
    };
    let mut grid: Map<(u64, u64, u64), Vec<u32>> = Map::default();
    let mut to: Vec<u32> = (0..m.pos.len() as u32).collect();
    let mut gone = 0;
    for &v in list {
        let p = m.pos[v as usize];
        let k = key(p);
        let mut hit = None;
        'find: for x in -1i64..=1 {
            for y in -1i64..=1 {
                for z in -1i64..=1 {
                    let kk = (k.0.wrapping_add(x as u64), k.1.wrapping_add(y as u64), k.2.wrapping_add(z as u64));
                    if let Some(l) = grid.get(&kk) {
                        if let Some(w) = l.iter().find(|w| m.pos[**w as usize].distance(p) <= dist) {
                            hit = Some(*w);
                            break 'find;
                        }
                    }
                }
            }
        }
        match hit {
            Some(w) => {
                to[v as usize] = w;
                gone += 1;
            }
            None => grid.entry(k).or_default().push(v),
        }
    }
    if gone > 0 {
        m.weld(&to, keep_single);
    }
    gone
}

/// Moves groups of points together. `average` uses their middle, otherwise the last one's place.
pub fn join_verts(m: &mut Mesh, groups: &[Vec<u32>], average: bool) {
    let mut to: Vec<u32> = (0..m.pos.len() as u32).collect();
    for g in groups.iter().filter(|g| !g.is_empty()) {
        let last = *g.last().unwrap();
        if average {
            m.pos[last as usize] = g.iter().map(|v| m.pos[*v as usize]).sum::<Vec3>() / g.len() as f32;
        }
        g.iter().for_each(|v| to[*v as usize] = last);
    }
    m.weld(&to, false);
}

/// Points of the selection, grouped by what is connected.
pub fn clusters(m: &Mesh, mode: Mode) -> Vec<Vec<u32>> {
    let mut uf = Uf::new(m.pos.len());
    let verts = m.work_verts(mode);
    let none = m.sel_count(mode) == 0;
    match mode.comp() {
        _ if none => m.polys.iter().for_each(|p| p.v.iter().for_each(|v| uf.join(p.v[0], *v))),
        Mode::Vert => {
            let f = m.vert_flags(&verts);
            for p in &m.polys {
                for i in 0..p.v.len() {
                    let (a, b) = (p.v[i], p.v[(i + 1) % p.v.len()]);
                    if f[a as usize] && f[b as usize] {
                        uf.join(a, b);
                    }
                }
            }
        }
        Mode::Edge => m.sel_e.iter().for_each(|e| uf.join(e.0, e.1)),
        _ => m.sel_p.iter().for_each(|p| {
            let v = &m.polys[*p as usize].v;
            v.iter().for_each(|x| uf.join(v[0], *x))
        }),
    }
    let mut out: Vec<Vec<u32>> = vec![];
    let mut at: Map<u32, usize> = Map::default();
    for v in verts {
        let r = uf.find(v);
        let i = *at.entry(r).or_insert_with(|| {
            out.push(vec![]);
            out.len() - 1
        });
        out[i].push(v);
    }
    out
}

/// Delete: selected parts disappear together with every polygon that touches them.
pub fn delete(m: &mut Mesh, mode: Mode) {
    let used = m.used();
    let mut keep = vec![true; m.polys.len()];
    match mode.comp() {
        Mode::Vert => {
            let f = m.vert_flags(&m.sel_v);
            for (i, p) in m.polys.iter().enumerate() {
                keep[i] = !p.v.iter().any(|v| f[*v as usize]);
            }
            m.retain_polys(&keep);
            let now = m.used();
            let k: Vec<bool> = (0..m.pos.len()).map(|i| !f[i] && (now[i] || !used[i])).collect();
            m.sel_v.clear();
            m.retain_verts(&k);
        }
        Mode::Edge => {
            let t = m.topo();
            for e in &m.sel_e {
                t.polys_of(*e).iter().for_each(|p| keep[*p as usize] = false);
            }
            m.sel_e.clear();
            m.retain_polys(&keep);
            m.drop_orphans(&used);
        }
        _ => {
            m.sel_p.iter().for_each(|p| keep[*p as usize] = false);
            m.sel_p.clear();
            m.retain_polys(&keep);
            m.drop_orphans(&used);
        }
    }
}

/// Remove: selected parts disappear but the surface stays closed.
pub fn remove(m: &mut Mesh, mode: Mode) {
    let used = m.used();
    match mode.comp() {
        Mode::Vert => {
            let f = m.vert_flags(&m.sel_v);
            m.polys.iter_mut().for_each(|p| {
                p.v.retain(|v| !f[*v as usize]);
            });
            m.sel_v.clear();
            let keep: Vec<bool> = m.polys.iter().map(|p| p.v.len() >= 3).collect();
            m.retain_polys(&keep);
            let k: Vec<bool> = f.iter().map(|f| !f).collect();
            m.retain_verts(&k);
            let _ = used;
        }
        Mode::Edge => remove_edges(m, false),
        _ => delete(m, Mode::Poly),
    }
}
/// Dissolves the selected edges. Points left in the middle of a straight run go too, unless they are kept.
pub fn remove_edges(m: &mut Mesh, keep: bool) {
    let used = m.used();
            let ends = m.sel_as_verts(Mode::Edge);
            let t = m.topo();
            let mut uf = Uf::new(m.polys.len());
            for e in &m.sel_e {
                if let [a, b] = t.polys_of(*e) {
                    uf.join(*a, *b);
                }
            }
            let mut groups: Map<u32, Vec<u32>> = Map::default();
            for p in 0..m.polys.len() as u32 {
                groups.entry(uf.find(p)).or_default().push(p);
            }
            let sets: Vec<Vec<u32>> = groups.into_values().filter(|g| g.len() > 1).collect();
            m.sel_e.clear();
            merge_groups(m, &sets, false);
            // Points left in the middle of a straight run serve no purpose.
            let t = m.topo();
            let mut drop = vec![false; m.pos.len()];
            for v in ends {
                if let Some(n) = t.vverts.get(v as usize) {
                    drop[v as usize] = !keep && n.len() == 2;
                }
            }
            m.polys.iter_mut().for_each(|p| {
                if p.v.iter().filter(|v| !drop[**v as usize]).count() >= 3 {
                    p.v.retain(|v| !drop[*v as usize]);
                }
            });
            m.drop_orphans(&used);
            m.prune_edges();
}

/// Turns every group of touching polygons into one polygon.
pub fn merge_groups(m: &mut Mesh, groups: &[Vec<u32>], select: bool) {
    let mut keep = vec![true; m.polys.len()];
    let mut picked = vec![];
    for g in groups {
        let mut l = loops_of(&boundary_edges(m, &m.poly_flags(g)));
        if l.len() != 1 {
            continue;
        }
        g[1..].iter().for_each(|p| keep[*p as usize] = false);
        let uv: Vec<_> = g.iter().flat_map(|p| m.polys[*p as usize].uv.clone()).collect();
        m.polys[g[0] as usize].v = l.pop().unwrap();
        m.polys[g[0] as usize].uv = uv;
        picked.push(g[0]);
    }
    if select {
        m.sel_p = picked;
    }
    let used: Vec<bool> = vec![true; m.pos.len()];
    m.retain_polys(&keep);
    m.drop_orphans(&used);
}

pub fn merge_polys(m: &mut Mesh, list: &[u32]) {
    let f = m.poly_flags(list);
    let t = m.topo();
    let mut uf = Uf::new(m.polys.len());
    for e in &t.epolys {
        for w in e.windows(2) {
            if f[w[0] as usize] && f[w[1] as usize] {
                uf.join(w[0], w[1]);
            }
        }
    }
    let mut groups: Map<u32, Vec<u32>> = Map::default();
    list.iter().for_each(|p| groups.entry(uf.find(*p)).or_default().push(*p));
    let g: Vec<Vec<u32>> = groups.into_values().collect();
    merge_groups(m, &g, true);
}

pub fn triple(m: &mut Mesh, list: &[u32]) {
    let chosen: Set<u32> = m.sel_p.iter().copied().collect();
    for &p in list {
        let q = m.polys[p as usize].clone();
        if q.v.len() < 4 {
            continue;
        }
        for (i, t) in m.triangulate(p as usize).into_iter().enumerate() {
            let v: Vec<u32> = t.iter().map(|i| q.v[*i]).collect();
            if i == 0 {
                m.polys[p as usize].v = v;
            } else {
                let n = m.add_poly(v, &q);
                if chosen.contains(&p) {
                    m.sel_p.push(n);
                }
            }
        }
    }
}

/// Joins pairs of triangles into quads, best shaped pairs first.
pub fn quadruple(m: &mut Mesh, list: &[u32]) {
    let f = m.poly_flags(list);
    let t = m.topo();
    let mut c = vec![];
    for (i, ps) in t.epolys.iter().enumerate() {
        let [a, b] = ps[..] else { continue };
        if !f[a as usize] || !f[b as usize] || m.polys[a as usize].v.len() != 3 || m.polys[b as usize].v.len() != 3 {
            continue;
        }
        let flat = m.normal(a as usize).dot(m.normal(b as usize));
        if flat < 0.7 {
            continue;
        }
        if let [l] = &loops_of(&boundary_edges_of(m, &[a, b]))[..] {
            let k = l.len();
            let bad: f32 = (0..k)
                .map(|i| {
                    let p = |j: usize| m.pos[l[(i + j) % k] as usize];
                    (p(0) - p(1)).normalize_or_zero().dot((p(2) - p(1)).normalize_or_zero()).abs()
                })
                .sum();
            c.push((bad + (1.0 - flat) * 4.0, i, a, b, l.clone()));
        }
    }
    c.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut keep = vec![true; m.polys.len()];
    let mut taken = vec![false; m.polys.len()];
    for (_, _, a, b, l) in c {
        if l.len() == 4 && !taken[a as usize] && !taken[b as usize] {
            taken[a as usize] = true;
            taken[b as usize] = true;
            keep[b as usize] = false;
            let uv = m.polys[b as usize].uv.clone();
            m.polys[a as usize].uv.extend(uv);
            m.polys[a as usize].v = l;
        }
    }
    m.retain_polys(&keep);
}

pub fn boundary_edges_of(m: &Mesh, ps: &[u32]) -> Vec<(u32, u32)> {
    let mut l = vec![];
    for p in ps {
        let v = &m.polys[*p as usize].v;
        (0..v.len()).for_each(|i| l.push((v[i], v[(i + 1) % v.len()])));
    }
    let all: Vec<_> = l.clone();
    l.retain(|e| !all.contains(&(e.1, e.0)));
    l
}

/// Turns an edge inside the two polygons it separates.
pub fn spin_edges(m: &mut Mesh) {
    let list = m.sel_e.clone();
    let mut now = vec![];
    for e in list {
        let t = m.topo();
        let [p, q] = t.polys_of(e)[..] else {
            now.push(e);
            continue;
        };
        let l = loops_of(&boundary_edges_of(m, &[p, q]));
        let [l] = &l[..] else {
            now.push(e);
            continue;
        };
        let k = l.len();
        let (Some(i), Some(j)) = (l.iter().position(|v| *v == e.0), l.iter().position(|v| *v == e.1)) else { continue };
        let (i, j) = ((i + 1) % k, (j + 1) % k);
        let walk = |a: usize, b: usize| {
            let mut o = vec![l[a]];
            let mut x = a;
            while x != b {
                x = (x + 1) % k;
                o.push(l[x]);
            }
            o
        };
        m.polys[p as usize].v = walk(i, j);
        m.polys[q as usize].v = walk(j, i);
        let uv: Vec<_> = [p, q].iter().flat_map(|p| m.polys[*p as usize].uv.clone()).collect();
        m.polys[p as usize].uv = uv.clone();
        m.polys[q as usize].uv = uv;
        now.push(ek(l[i], l[j]));
    }
    m.sel_e = now;
    m.prune_edges();
}

pub fn flip(m: &mut Mesh, list: &[u32]) {
    list.iter().for_each(|p| m.polys[*p as usize].v.reverse());
}

pub fn signed_volume(m: &Mesh, only: Option<&[u32]>) -> f32 {
    let one = |i: usize| {
        let v = &m.polys[i].v;
        (1..v.len().saturating_sub(1))
            .map(|k| m.pos[v[0] as usize].dot(m.pos[v[k] as usize].cross(m.pos[v[k + 1] as usize])))
            .sum::<f32>()
            / 6.0
    };
    match only {
        Some(l) => l.iter().map(|i| one(*i as usize)).sum(),
        None => (0..m.polys.len()).map(one).sum(),
    }
}

/// Makes neighbouring polygons face the same way, outward for closed shapes.
pub fn unify(m: &mut Mesh, list: &[u32]) {
    let f = m.poly_flags(list);
    let t = m.topo();
    let mut seen = vec![false; m.polys.len()];
    for &s in list {
        if seen[s as usize] {
            continue;
        }
        let mut group = vec![s];
        let mut flipped = vec![false];
        seen[s as usize] = true;
        let mut i = 0;
        let mut closed = true;
        while i < group.len() {
            let p = group[i];
            let v = m.polys[p as usize].v.clone();
            for j in 0..v.len() {
                let (a, b) = (v[j], v[(j + 1) % v.len()]);
                let [x, y] = t.polys_of(ek(a, b))[..] else {
                    closed = false;
                    continue;
                };
                let q = if x == p { y } else { x };
                if seen[q as usize] || !f[q as usize] {
                    continue;
                }
                seen[q as usize] = true;
                let w = &m.polys[q as usize].v;
                let same = (0..w.len()).any(|k| w[k] == a && w[(k + 1) % w.len()] == b);
                if same {
                    m.polys[q as usize].v.reverse();
                }
                group.push(q);
                flipped.push(same);
            }
            i += 1;
        }
        // Open pieces follow the majority.
        let turn = if closed { signed_volume(m, Some(&group)) < 0.0 } else { flipped.iter().filter(|x| **x).count() * 2 > group.len() };
        if turn {
            flip(m, &group);
        }
    }
}

/// Makes a polygon from points in the order they were selected.
pub fn make_polygon(m: &mut Mesh, verts: &[u32], look: Vec3, like: &Poly) -> Result<u32, String> {
    let mut v = verts.to_vec();
    if v.len() < 3 {
        return Err("Select at least three points".into());
    }
    let t = m.topo();
    let same = (0..v.len()).filter(|i| t.he.contains_key(&(v[*i], v[(i + 1) % v.len()]))).count();
    let other = (0..v.len()).filter(|i| t.he.contains_key(&(v[(i + 1) % v.len()], v[*i]))).count();
    let n = newell(v.iter().map(|v| m.pos[*v as usize]));
    if same > other || (same == other && n.dot(look) > 0.0) {
        v.reverse();
    }
    let p = m.add_poly(v, like);
    m.sel_p = vec![p];
    Ok(p)
}

/// Closes holes that touch the selection (or all holes).
pub fn close_holes(m: &mut Mesh, mode: Mode) -> usize {
    let t = m.topo();
    let border: Vec<(u32, u32)> = t.he.keys().filter(|e| !t.he.contains_key(&(e.1, e.0))).map(|e| (e.1, e.0)).collect();
    let mut border = border;
    border.sort_unstable();
    let sel = m.vert_flags(&m.sel_as_verts(mode));
    let any = m.sel_count(mode) > 0;
    let mut n = 0;
    for l in loops_of(&border) {
        if any && l.iter().filter(|v| sel[**v as usize]).count() < 2 {
            continue;
        }
        let like = t.polys_of(ek(l[0], l[1])).first().map(|p| m.polys[*p as usize].clone()).unwrap_or_default();
        m.add_poly(l, &like);
        n += 1;
    }
    n
}

/// Gives every selected polygon (or polygon group) its own points.
pub fn split_off(m: &mut Mesh, mode: Mode) {
    if mode.comp() == Mode::Poly {
        let inside = m.poly_flags(&m.sel_p);
        let mut shared = vec![false; m.pos.len()];
        m.polys.iter().enumerate().filter(|(i, _)| !inside[*i]).for_each(|(_, p)| p.v.iter().for_each(|v| shared[*v as usize] = true));
        let mut map: Map<u32, u32> = Map::default();
        for p in m.sel_p.clone() {
            for i in 0..m.polys[p as usize].v.len() {
                let v = m.polys[p as usize].v[i];
                if shared[v as usize] {
                    let n = *map.entry(v).or_insert_with(|| {
                        m.pos.push(m.pos[v as usize]);
                        m.pos.len() as u32 - 1
                    });
                    m.polys[p as usize].v[i] = n;
                    m.polys[p as usize].uv.iter_mut().filter(|u| u.0 == v).for_each(|u| u.0 = n);
                }
            }
        }
    } else {
        let f = m.vert_flags(&m.sel_as_verts(mode));
        let mut first = vec![true; m.pos.len()];
        for p in 0..m.polys.len() {
            for i in 0..m.polys[p].v.len() {
                let v = m.polys[p].v[i];
                if f[v as usize] && !std::mem::replace(&mut first[v as usize], false) {
                    let n = m.add_vert(m.pos[v as usize]);
                    m.polys[p].v[i] = n;
                    m.polys[p].uv.iter_mut().filter(|u| u.0 == v).for_each(|u| u.0 = n);
                }
            }
        }
    }
    m.prune_edges();
}

/// Moves edges or points along the edges next to them.
pub fn slide(m: &mut Mesh, mode: Mode, amount: f32) {
    let t = m.topo();
    let mut push: Map<u32, (Vec3, Vec3)> = Map::default();
    let mut add = |v: u32, side: bool, d: Vec3| {
        let e = push.entry(v).or_insert((Vec3::ZERO, Vec3::ZERO));
        let slot = if side { &mut e.1 } else { &mut e.0 };
        if slot.length_squared() < d.length_squared() {
            *slot = d;
        }
    };
    if mode == Mode::Edge {
        let sel: Set<E> = m.sel_e.iter().copied().collect();
        for (c, closed) in chains(&m.sel_e) {
            let k = c.len();
            for i in 0..if closed { k } else { k - 1 } {
                let (a, b) = (c[i], c[(i + 1) % k]);
                for (x, y, side) in [(a, b, false), (b, a, true)] {
                    let Some(p) = t.he.get(&(x, y)) else { continue };
                    let v = &m.polys[*p as usize].v;
                    let n = v.len();
                    let j = v.iter().position(|q| *q == x).unwrap();
                    let (px, ny) = (v[(j + n - 1) % n], v[(j + 2) % n]);
                    if !sel.contains(&ek(px, x)) {
                        add(x, side, m.pos[px as usize] - m.pos[x as usize]);
                    }
                    if !sel.contains(&ek(ny, y)) {
                        add(y, side, m.pos[ny as usize] - m.pos[y as usize]);
                    }
                }
            }
        }
    } else {
        // Points slide along the neighbour edge that points most to one side.
        for v in m.sel_v.clone() {
            let d: Vec<Vec3> = t.vverts[v as usize].iter().map(|w| m.pos[*w as usize] - m.pos[v as usize]).collect();
            let key = |d: &Vec3| d.normalize_or_zero().dot(Vec3::new(1.0, 0.9, 0.8));
            if let Some(b) = d.iter().max_by(|a, b| key(a).total_cmp(&key(b))) {
                add(v, false, *b);
            }
            if let Some(b) = d.iter().min_by(|a, b| key(a).total_cmp(&key(b))) {
                add(v, true, *b);
            }
        }
    }
    for (v, (a, b)) in push {
        m.pos[v as usize] += if amount >= 0.0 { a * amount } else { b * -amount };
    }
}
