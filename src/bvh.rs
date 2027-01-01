//! Finds what a ray hits first. Used for picking in the view and for rendering.
use glam::Vec3;

#[derive(Clone, Copy)]
struct Node {
    lo: Vec3,
    hi: Vec3,
    /// First triangle for leaves, first child for inner nodes.
    at: u32,
    count: u32,
}
#[derive(Default)]
pub struct Bvh {
    nodes: Vec<Node>,
    /// Corner and two sides of every triangle, in tree order.
    tris: Vec<[Vec3; 3]>,
    pub ids: Vec<u32>,
}
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub t: f32,
    pub tri: u32,
    pub u: f32,
    pub v: f32,
}

impl Bvh {
    pub fn build(tri: &[[Vec3; 3]]) -> Bvh {
        let mut ids: Vec<u32> = (0..tri.len() as u32).collect();
        let mid: Vec<Vec3> = tri.iter().map(|t| (t[0].min(t[1]).min(t[2]) + t[0].max(t[1]).max(t[2])) * 0.5).collect();
        let mut nodes = vec![Node { lo: Vec3::ZERO, hi: Vec3::ZERO, at: 0, count: tri.len() as u32 }];
        let mut todo = vec![(0usize, 0usize, tri.len())];
        while let Some((n, a, b)) = todo.pop() {
            let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
            let (mut cl, mut ch) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
            for i in &ids[a..b] {
                for p in tri[*i as usize] {
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
                cl = cl.min(mid[*i as usize]);
                ch = ch.max(mid[*i as usize]);
            }
            nodes[n] = Node { lo, hi, at: a as u32, count: (b - a) as u32 };
            let ext = ch - cl;
            if b - a <= 4 || ext.max_element() <= 0.0 {
                continue;
            }
            // Try twelve slabs on every axis and keep the cheapest cut.
            const B: usize = 12;
            let area = |l: Vec3, h: Vec3| {
                let d = (h - l).max(Vec3::ZERO);
                d.x * d.y + d.y * d.z + d.z * d.x
            };
            let mut best = (f32::INFINITY, 0usize, 0usize);
            for ax in 0..3 {
                if ext[ax] <= 0.0 {
                    continue;
                }
                let mut bins = [(Vec3::INFINITY, Vec3::NEG_INFINITY, 0usize); B];
                for i in &ids[a..b] {
                    let k = (((mid[*i as usize][ax] - cl[ax]) / ext[ax] * B as f32) as usize).min(B - 1);
                    for p in tri[*i as usize] {
                        bins[k].0 = bins[k].0.min(p);
                        bins[k].1 = bins[k].1.max(p);
                    }
                    bins[k].2 += 1;
                }
                let mut right = [(0f32, 0usize); B];
                let mut acc = (Vec3::INFINITY, Vec3::NEG_INFINITY, 0usize);
                for k in (1..B).rev() {
                    acc = (acc.0.min(bins[k].0), acc.1.max(bins[k].1), acc.2 + bins[k].2);
                    right[k] = (area(acc.0, acc.1), acc.2);
                }
                let mut acc = (Vec3::INFINITY, Vec3::NEG_INFINITY, 0usize);
                for k in 0..B - 1 {
                    acc = (acc.0.min(bins[k].0), acc.1.max(bins[k].1), acc.2 + bins[k].2);
                    let r = right[k + 1];
                    if acc.2 > 0 && r.1 > 0 {
                        let c = area(acc.0, acc.1) * acc.2 as f32 + r.0 * r.1 as f32;
                        if c < best.0 {
                            best = (c, ax, k);
                        }
                    }
                }
            }
            let (_, ax, k) = best;
            let mut m = a;
            if best.0.is_finite() {
                for i in a..b {
                    let q = (((mid[ids[i] as usize][ax] - cl[ax]) / ext[ax] * B as f32) as usize).min(B - 1);
                    if q <= k {
                        ids.swap(i, m);
                        m += 1;
                    }
                }
            }
            if m == a || m == b {
                m = (a + b) / 2;
            }
            let c = nodes.len();
            nodes.push(nodes[n]);
            nodes.push(nodes[n]);
            nodes[n].at = c as u32;
            nodes[n].count = 0;
            todo.push((c, a, m));
            todo.push((c + 1, m, b));
        }
        let tris = ids
            .iter()
            .map(|i| {
                let t = tri[*i as usize];
                [t[0], t[1] - t[0], t[2] - t[0]]
            })
            .collect();
        Bvh { nodes, tris, ids }
    }

    /// The nearest place on any triangle: (distance, triangle, place).
    pub fn closest(&self, p: Vec3, max: f32) -> Option<(f32, u32, Vec3)> {
        if self.tris.is_empty() {
            return None;
        }
        let gap = |n: &Node| (n.lo - p).max(p - n.hi).max(Vec3::ZERO).length_squared();
        let mut best = (if max.is_finite() { max * max } else { f32::INFINITY }, None);
        let mut stack = [(0u32, 0f32); 96];
        stack[0].1 = gap(&self.nodes[0]);
        let mut n = 1;
        while n > 0 {
            n -= 1;
            let (i, d) = stack[n];
            if d > best.0 {
                continue;
            }
            let node = &self.nodes[i as usize];
            if node.count == 0 {
                let (a, b) = (node.at, node.at + 1);
                let (da, db) = (gap(&self.nodes[a as usize]), gap(&self.nodes[b as usize]));
                let (x, y) = if da <= db { ((a, da), (b, db)) } else { ((b, db), (a, da)) };
                for k in [y, x] {
                    if k.1 <= best.0 && n < 96 {
                        stack[n] = k;
                        n += 1;
                    }
                }
                continue;
            }
            for i in node.at..node.at + node.count {
                let [a, e1, e2] = self.tris[i as usize];
                let q = near_tri(p, a, a + e1, a + e2);
                let d = q.distance_squared(p);
                if d <= best.0 {
                    best = (d, Some((self.ids[i as usize], q)));
                }
            }
        }
        best.1.map(|(t, q)| (best.0.sqrt(), t, q))
    }
    /// All triangles whose boxes touch a box.
    pub fn touching(&self, lo: Vec3, hi: Vec3, out: &mut Vec<u32>) {
        if self.tris.is_empty() {
            return;
        }
        let mut stack = vec![0u32];
        while let Some(i) = stack.pop() {
            let n = &self.nodes[i as usize];
            if n.lo.cmpgt(hi).any() || n.hi.cmplt(lo).any() {
                continue;
            }
            if n.count == 0 {
                stack.extend([n.at, n.at + 1]);
                continue;
            }
            for k in n.at..n.at + n.count {
                let [a, e1, e2] = self.tris[k as usize];
                let (b, c) = (a + e1, a + e2);
                if !(a.min(b).min(c).cmpgt(hi).any() || a.max(b).max(c).cmplt(lo).any()) {
                    out.push(self.ids[k as usize]);
                }
            }
        }
    }
    /// Is a place inside the closed surface? Three odd directions vote.
    pub fn inside(&self, p: Vec3) -> bool {
        let dirs = [Vec3::new(0.8123, 0.4217, 0.4031), Vec3::new(-0.3391, 0.7717, 0.5381), Vec3::new(0.2713, -0.5519, 0.7885)];
        let odd = |d: Vec3| {
            let (mut t, mut n) = (0.0, 0);
            while let Some(h) = self.hit(p, d, t, f32::INFINITY, false) {
                n += 1;
                t = h.t * 1.000_001 + 1e-7;
                if n > 4000 {
                    break;
                }
            }
            n % 2 == 1
        };
        let (a, b) = (odd(dirs[0]), odd(dirs[1]));
        if a == b { a } else { odd(dirs[2]) }
    }

    /// First hit between `min` and `max`; with `any` the first one found is good enough.
    pub fn hit(&self, o: Vec3, d: Vec3, min: f32, max: f32, any: bool) -> Option<Hit> {
        if self.tris.is_empty() {
            return None;
        }
        let inv = d.recip();
        let mut best: Option<Hit> = None;
        let mut far = max;
        let slab = |n: &Node, far: f32| -> f32 {
            let (a, b) = ((n.lo - o) * inv, (n.hi - o) * inv);
            let near = a.min(b).max_element().max(min);
            let out = a.max(b).min_element().min(far);
            // A hair of slack keeps flat boxes from being missed.
            if near <= out * 1.000_001 + 1e-9 { near } else { f32::INFINITY }
        };
        let mut stack = [0u32; 96];
        let mut n = 1;
        while n > 0 {
            n -= 1;
            let node = &self.nodes[stack[n] as usize];
            if slab(node, far) == f32::INFINITY {
                continue;
            }
            if node.count == 0 {
                let (a, b) = (node.at, node.at + 1);
                let (da, db) = (slab(&self.nodes[a as usize], far), slab(&self.nodes[b as usize], far));
                let ((a, da), (b, db)) = if da <= db { ((a, da), (b, db)) } else { ((b, db), (a, da)) };
                if db < f32::INFINITY && n < 95 {
                    stack[n] = b;
                    n += 1;
                }
                if da < f32::INFINITY && n < 95 {
                    stack[n] = a;
                    n += 1;
                }
                continue;
            }
            for i in node.at..node.at + node.count {
                let [p, e1, e2] = self.tris[i as usize];
                let q = d.cross(e2);
                let det = e1.dot(q);
                if det.abs() < 1e-20 {
                    continue;
                }
                let f = 1.0 / det;
                let s = o - p;
                let u = f * s.dot(q);
                if !(-1e-6..=1.000_001).contains(&u) {
                    continue;
                }
                let r = s.cross(e1);
                let v = f * d.dot(r);
                if v < -1e-6 || u + v > 1.000_001 {
                    continue;
                }
                let t = f * e2.dot(r);
                if t > min && t < far {
                    far = t;
                    best = Some(Hit { t, tri: self.ids[i as usize], u, v });
                    if any {
                        return best;
                    }
                }
            }
        }
        best
    }
}

pub fn near_tri(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3).max(1e-30));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6).max(1e-30));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-30));
    }
    let k = 1.0 / (va + vb + vc);
    if !k.is_finite() {
        return a;
    }
    a + ab * (vb * k) + ac * (vc * k)
}
/// How much each corner counts at a place on (or near) a triangle; may reach beyond it.
pub fn bary(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> [f32; 3] {
    let (e, f, g) = (b - a, c - a, p - a);
    let (d00, d01, d11, d20, d21) = (e.dot(e), e.dot(f), f.dot(f), g.dot(e), g.dot(f));
    let k = d00 * d11 - d01 * d01;
    if k.abs() < 1e-24 {
        return [1.0, 0.0, 0.0];
    }
    let (v, w) = ((d11 * d20 - d01 * d21) / k, (d00 * d21 - d01 * d20) / k);
    [1.0 - v - w, v, w]
}
