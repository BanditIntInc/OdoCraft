//! Basic shapes. All lengths are metres; `axis` is 0 X, 1 Y, 2 Z.
use crate::mesh::*;
use crate::ops::{flip, signed_volume};
use glam::Vec3;
use std::f32::consts::{PI, TAU};

/// Places a point given in "axis is up" form: the second value runs along the axis.
fn put(axis: usize, u: f32, along: f32, w: f32) -> Vec3 {
    match axis {
        0 => Vec3::new(along, w, u),
        1 => Vec3::new(u, along, -w),
        _ => Vec3::new(u, w, along),
    }
}

/// Closed shapes face outward whatever order they were built in.
fn outward(mut m: Mesh) -> Mesh {
    if signed_volume(&m, None) < 0.0 {
        let all: Vec<u32> = (0..m.polys.len() as u32).collect();
        flip(&mut m, &all);
    }
    m
}

pub fn cube(center: Vec3, size: Vec3, segs: [usize; 3], radius: f32, rsegs: usize) -> Mesh {
    let half = size.abs() * 0.5;
    let flat: Vec<usize> = (0..3).filter(|a| half[*a] <= 1e-9).collect();
    let mut m = Mesh::default();
    if flat.len() > 1 {
        return m;
    }
    let r = if flat.is_empty() { radius.clamp(0.0, half.min_element()) } else { 0.0 };
    let k = rsegs.max(1).div_ceil(2);
    let list = |a: usize| -> Vec<f32> {
        let h = half[a];
        if h <= 1e-9 {
            return vec![0.0];
        }
        let n = segs[a].max(1);
        let mut l = vec![];
        if r > 0.0 {
            for i in 0..k {
                l.push(-(h - r) - r * (PI / 4.0 * (1.0 - i as f32 / k as f32)).tan());
            }
        }
        for i in 0..=n {
            l.push(-(h - r) + 2.0 * (h - r) * i as f32 / n as f32);
        }
        if r > 0.0 {
            for i in 1..=k {
                l.push((h - r) + r * (PI / 4.0 * i as f32 / k as f32).tan());
            }
            if h - r < 1e-6 {
                // Fully round: the straight part has no length left.
                l.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
            }
        }
        l
    };
    let ax = [list(0), list(1), list(2)];
    let mut ids: Map<(u32, u32, u32), u32> = Map::default();
    for w in 0..3 {
        if !flat.is_empty() && flat[0] != w {
            continue;
        }
        let (u, v) = ((w + 1) % 3, (w + 2) % 3);
        let sides: &[bool] = if flat.is_empty() { &[true, false] } else { &[true] };
        for &top in sides {
            let iw = if top { ax[w].len() - 1 } else { 0 };
            for i in 0..ax[u].len() - 1 {
                for j in 0..ax[v].len() - 1 {
                    let mut c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                    if !top {
                        c.reverse();
                    }
                    let q = c
                        .iter()
                        .map(|(a, b)| {
                            let mut t = [0usize; 3];
                            t[u] = *a;
                            t[v] = *b;
                            t[w] = iw;
                            *ids.entry((t[0] as u32, t[1] as u32, t[2] as u32)).or_insert_with(|| {
                                let mut p = Vec3::new(ax[0][t[0]], ax[1][t[1]], ax[2][t[2]]);
                                if r > 0.0 {
                                    let inner = p.clamp(-(half - r), half - r);
                                    p = inner + (p - inner).normalize_or_zero() * r;
                                }
                                m.pos.push(center + p);
                                m.pos.len() as u32 - 1
                            })
                        })
                        .collect();
                    m.polys.push(Poly { v: q, ..Default::default() });
                }
            }
        }
    }
    m
}

/// A shape turned around an axis from a profile of (radius factor, height factor).
fn lathe(center: Vec3, rad: Vec3, axis: usize, sides: usize, prof: &[(f32, f32)], caps: (bool, bool), rim: f32) -> Mesh {
    let mut m = Mesh::default();
    let sides = sides.max(3);
    let mut rows: Vec<Vec<u32>> = vec![];
    for (r, h) in prof {
        if *r <= 1e-9 {
            m.pos.push(center + put(axis, 0.0, *h, 0.0) * rad);
            rows.push(vec![m.pos.len() as u32 - 1]);
        } else {
            rows.push(
                (0..sides)
                    .map(|i| {
                        let a = TAU * i as f32 / sides as f32;
                        m.pos.push(center + put(axis, a.cos() * r, *h, a.sin() * r) * rad);
                        m.pos.len() as u32 - 1
                    })
                    .collect(),
            );
        }
    }
    let at = |r: &Vec<u32>, i: usize| r[i % r.len()];
    for w in rows.windows(2) {
        for i in 0..sides {
            let v = tidy_loop(&[at(&w[0], i), at(&w[0], i + 1), at(&w[1], i + 1), at(&w[1], i)]);
            if v.len() >= 3 {
                m.polys.push(Poly { v, ..Default::default() });
            }
        }
    }
    for (on, row, rev) in [(caps.0, &rows[0], true), (caps.1, rows.last().unwrap(), false)] {
        if on && row.len() > 2 {
            let mut v = row.clone();
            if rev {
                v.reverse();
            }
            if rim > 0.0 {
                (0..v.len()).for_each(|i| {
                    m.crease.insert(ek(v[i], v[(i + 1) % v.len()]), rim);
                });
            }
            m.polys.push(Poly { v, ..Default::default() });
        }
    }
    outward(m)
}

pub fn sphere(center: Vec3, rad: Vec3, axis: usize, sides: usize, segs: usize) -> Mesh {
    let n = segs.max(2);
    let prof: Vec<(f32, f32)> = (0..=n)
        .map(|i| {
            let a = PI * i as f32 / n as f32;
            (if i == 0 || i == n { 0.0 } else { a.sin() }, -a.cos())
        })
        .collect();
    lathe(center, rad, axis, sides, &prof, (false, false), 0.0)
}

/// Ball made of quads only: a cube grid blown up to a sphere.
pub fn quad_ball(center: Vec3, rad: Vec3, order: usize) -> Mesh {
    let n = order.max(1);
    let mut m = cube(Vec3::ZERO, Vec3::splat(2.0), [n; 3], 0.0, 1);
    for p in &mut m.pos {
        // Even angular steps keep the quads similar in size.
        let q = *p * (PI / 4.0);
        let t = Vec3::new(q.x.tan(), q.y.tan(), q.z.tan());
        *p = center + t.normalize() * rad;
    }
    m
}

/// Ball made of triangles: a divided icosahedron.
pub fn tri_ball(center: Vec3, rad: Vec3, order: usize) -> Mesh {
    let n = order.max(1);
    let g = (1.0 + 5f32.sqrt()) / 2.0;
    let c: Vec<Vec3> = [
        (-1.0, g, 0.0), (1.0, g, 0.0), (-1.0, -g, 0.0), (1.0, -g, 0.0), (0.0, -1.0, g), (0.0, 1.0, g),
        (0.0, -1.0, -g), (0.0, 1.0, -g), (g, 0.0, -1.0), (g, 0.0, 1.0), (-g, 0.0, -1.0), (-g, 0.0, 1.0),
    ]
    .iter()
    .map(|p| Vec3::new(p.0, p.1, p.2))
    .collect();
    let f = [
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    let mut m = Mesh::default();
    let mut ids: Map<(u32, u32, u32), u32> = Map::default();
    for t in f {
        let mut at = |i: usize, j: usize| {
            let k = n - i - j;
            let p = (c[t[0]] * k as f32 + c[t[1]] * i as f32 + c[t[2]] * j as f32) / n as f32;
            let q = (p * 4096.0).round();
            let key = (q.x as i32 as u32, q.y as i32 as u32, q.z as i32 as u32);
            *ids.entry(key).or_insert_with(|| {
                m.pos.push(center + p.normalize() * rad);
                m.pos.len() as u32 - 1
            })
        };
        let mut tris = vec![];
        for i in 0..n {
            for j in 0..n - i {
                tris.push(vec![at(i, j), at(i + 1, j), at(i, j + 1)]);
                if i + j + 2 <= n {
                    tris.push(vec![at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
                }
            }
        }
        m.polys.extend(tris.into_iter().map(|v| Poly { v, ..Default::default() }));
    }
    outward(m)
}

pub fn cylinder(center: Vec3, rad: Vec3, axis: usize, sides: usize, segs: usize, caps: (bool, bool), rim: f32) -> Mesh {
    let n = segs.max(1);
    let prof: Vec<(f32, f32)> = (0..=n).map(|i| (1.0, -1.0 + 2.0 * i as f32 / n as f32)).collect();
    lathe(center, rad, axis, sides, &prof, caps, rim)
}

pub fn cone(center: Vec3, rad: Vec3, axis: usize, sides: usize, segs: usize, cap: bool, rim: f32) -> Mesh {
    let n = segs.max(1);
    let prof: Vec<(f32, f32)> =
        (0..=n).map(|i| i as f32 / n as f32).map(|t| (if t >= 1.0 { 0.0 } else { 1.0 - t }, -1.0 + 2.0 * t)).collect();
    lathe(center, rad, axis, sides, &prof, (cap, false), rim)
}

pub fn capsule(center: Vec3, rad: Vec3, axis: usize, sides: usize, segs: usize, end_segs: usize, end: f32) -> Mesh {
    let half = rad[axis].abs().max(1e-6);
    let e = (end / half).clamp(0.0, 1.0);
    let (n, k) = (segs.max(1), end_segs.max(1));
    let mut prof = vec![];
    for i in 0..k {
        let a = PI * 0.5 * i as f32 / k as f32;
        prof.push((if i == 0 { 0.0 } else { a.sin() }, -(1.0 - e) - e * a.cos()));
    }
    for i in 0..=n {
        prof.push((1.0, -(1.0 - e) + 2.0 * (1.0 - e) * i as f32 / n as f32));
    }
    let top: Vec<(f32, f32)> = prof[..k].iter().rev().map(|(r, h)| (*r, -*h)).collect();
    prof.extend(top);
    prof.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-7 && (a.1 - b.1).abs() < 1e-7);
    lathe(center, rad, axis, sides, &prof, (false, false), 0.0)
}

/// `rad` is the thickness of the tube, `hole` the ring radius in multiples of it.
/// Bulge pushes the round cross-section towards a box (positive) or pinches it (negative).
pub fn torus(center: Vec3, rad: Vec3, axis: usize, sides: usize, segs: usize, hole: f32, bulge: (f32, f32)) -> Mesh {
    let mut m = Mesh::default();
    let (n, k) = (sides.max(3), segs.max(3));
    let pw = |v: f32, b: f32| v.signum() * v.abs().powf(1.0 / (1.0 + b).max(0.2));
    for i in 0..n {
        let a = TAU * i as f32 / n as f32;
        for j in 0..k {
            let b = TAU * j as f32 / k as f32;
            let r = hole + pw(b.cos(), bulge.1);
            m.pos.push(center + put(axis, a.cos() * r, pw(b.sin(), bulge.0), a.sin() * r) * rad);
        }
    }
    for i in 0..n {
        for j in 0..k {
            let id = |i: usize, j: usize| ((i % n) * k + j % k) as u32;
            m.polys.push(Poly { v: vec![id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)], ..Default::default() });
        }
    }
    outward(m)
}
