//! Checks for the second round: curves, cutting, fusion, texture maps, selections.
use crate::mesh::*;
use crate::subdiv::How;
use crate::{curve, cut, more, ops, pick, prims, sdf, subdiv, uv};
use crate::tools::Kind;
use glam::{Vec2, Vec3};

fn sound(m: &Mesh, what: &str) {
    for (i, p) in m.polys.iter().enumerate() {
        assert!(p.v.len() >= 3, "{what}: polygon {i} is too small");
        let s: std::collections::HashSet<_> = p.v.iter().collect();
        assert_eq!(s.len(), p.v.len(), "{what}: polygon {i} repeats a point {:?}", p.v);
        assert!(p.v.iter().all(|v| (*v as usize) < m.pos.len()), "{what}: corner out of range");
    }
    assert!(m.pos.iter().all(|p| p.is_finite()), "{what}: broken positions");
    let t = m.topo();
    assert!(t.bad.is_empty(), "{what}: {} inconsistent edges", t.bad.len());
}
fn closed(m: &Mesh, what: &str) {
    sound(m, what);
    let t = m.topo();
    let open = t.epolys.iter().filter(|p| p.len() != 2).count();
    assert_eq!(open, 0, "{what}: open edges");
}
fn cube(c: Vec3, s: Vec3) -> Mesh {
    prims::cube(c, s, [1; 3], 0.0, 1)
}
fn vol(m: &Mesh) -> f32 {
    ops::signed_volume(m, None)
}
fn near(a: f32, b: f32, what: &str) {
    assert!((a - b).abs() < 2e-3 * b.abs().max(1.0), "{what}: {a} is not {b}");
}

#[test]
fn boolean_boxes() {
    let a = cube(Vec3::ZERO, Vec3::ONE);
    // Through a corner, through the middle, sharing a side, and flush inside a side.
    for (i, (c, s)) in [
        (Vec3::splat(0.5), Vec3::ONE),
        (Vec3::ZERO, Vec3::new(0.4, 2.0, 0.4)),
        (Vec3::new(1.0, 0.0, 0.0), Vec3::ONE),
        (Vec3::new(0.0, 0.25, 0.0), Vec3::new(0.5, 0.5, 0.5)),
        (Vec3::new(0.3, 0.6, 0.1), Vec3::new(0.4, 0.5, 0.6)),
    ]
    .into_iter()
    .enumerate()
    {
        let b = cube(c, s);
        let o = (Vec3::splat(0.5).min(c + s * 0.5) - Vec3::splat(-0.5).max(c - s * 0.5)).max(Vec3::ZERO);
        let both = o.x * o.y * o.z;
        let (va, vb) = (1.0, s.x * s.y * s.z);
        for (op, want) in [(0, va + vb - both), (1, va - both), (2, both)] {
            if want < 1e-6 {
                assert!(cut::boolean(&a, &b, op).is_err());
                continue;
            }
            let m = cut::boolean(&a, &b, op).unwrap();
            let what = format!("case {i} {}", cut::OPS[op]);
            closed(&m, &what);
            near(vol(&m), want, &what);
            assert!(m.polys.len() < 40, "{what}: {} polygons", m.polys.len());
        }
    }
}

#[test]
fn boolean_round() {
    let a = cube(Vec3::ZERO, Vec3::ONE);
    let c = prims::cylinder(Vec3::ZERO, Vec3::new(0.3, 1.0, 0.3), 1, 32, 1, (true, true), 0.0);
    let hole = cut::boolean(&a, &c, 1).unwrap();
    closed(&hole, "hole");
    near(vol(&hole), 1.0 - vol(&c) * 0.5, "hole");
    assert!(hole.polys.len() < 60, "clean faces: {}", hole.polys.len());
    let s = prims::sphere(Vec3::new(0.31, 0.27, 0.42), Vec3::splat(0.45), 1, 24, 12);
    let (u, d, i) = (cut::boolean(&a, &s, 0).unwrap(), cut::boolean(&a, &s, 1).unwrap(), cut::boolean(&a, &s, 2).unwrap());
    for (m, n) in [(&u, "union"), (&d, "subtract"), (&i, "intersect")] {
        closed(m, n);
    }
    near(vol(&u), 1.0 + vol(&s) - vol(&i), "sums");
    near(vol(&d), 1.0 - vol(&i), "rest");
    let t = prims::torus(Vec3::new(0.1, 0.05, 0.0), Vec3::splat(0.15), 0, 32, 16, 2.0, (0.0, 0.0));
    let x = cut::boolean(&s, &t, 1).unwrap();
    closed(&x, "ball minus ring");
    // A second operation on a result works as well.
    let y = cut::boolean(&hole, &s, 0).unwrap();
    closed(&y, "again");
}

#[test]
fn drills_and_knives() {
    let a = cube(Vec3::ZERO, Vec3::ONE);
    let c = prims::cylinder(Vec3::ZERO, Vec3::new(0.3, 1.0, 0.3), 1, 16, 1, (true, true), 0.0);
    let all: Vec<u32> = (0..6).collect();
    let t = cut::drill(&a, &all, &c, 1, 0).unwrap();
    sound(&t, "tunnel");
    assert_eq!(t.topo().epolys.iter().filter(|p| p.len() == 1).count(), 32, "two round holes");
    let s = cut::drill(&a, &all, &c, 3, 1).unwrap();
    closed(&s, "stencil");
    near(vol(&s), 1.0, "stencil");
    assert_eq!(s.polys.iter().filter(|p| p.mat == 1).count(), 2);
    let k = cut::knife(&a, &all, cut::curtain(&[Vec3::new(-1.0, 0.1, 0.0), Vec3::new(0.1, 0.1, 0.0), Vec3::new(0.2, 1.0, 0.0)], Vec3::Z, 3.0)).unwrap();
    // A straight path needs its two ends only, a corner stays.
    let l: Vec<Vec3> = (0..=100).map(|i| Vec3::X * i as f32).chain((1..=50).map(|i| Vec3::new(100.0, i as f32, 0.0))).collect();
    assert_eq!(cut::lean(&l, 1e-3), [Vec3::ZERO, Vec3::X * 100.0, Vec3::new(100.0, 50.0, 0.0)]);
    // Hundreds of lines across each other would give more pieces than memory can hold: it says so instead.
    let net: Vec<[Vec3; 3]> = (0..600).flat_map(|i| {
        let t = i as f32 * 0.0052;
        let (d, o) = (Vec3::new(t.cos(), t.sin(), 0.0), Vec3::new(-t.sin(), t.cos(), 0.0) * (i % 37) as f32 * 0.01);
        cut::curtain(&[o - d * 4.0, o + d * 4.0], Vec3::Z, 3.0)
    }).collect();
    assert!(cut::knife(&a, &all, net).is_err());
    closed(&k, "knife");
    near(vol(&k), 1.0, "knife");
    assert!(k.polys.len() > 6 && k.polys.len() < 14, "{} polygons", k.polys.len());
    let p = cut::prism(&a, &[0], a.normal(0), 2.0);
    closed(&p, "prism");
    near(vol(&p).abs(), 4.0, "prism");
}

#[test]
fn fusion_and_retopology() {
    let a = cube(Vec3::ZERO, Vec3::ONE);
    let s = prims::sphere(Vec3::new(0.5, 0.5, 0.0), Vec3::splat(0.4), 1, 32, 16);
    let hard = vol(&cut::boolean(&a, &s, 0).unwrap());
    for op in 0..3 {
        let m = sdf::fuse(&a, &s, op, 0.1, 40).unwrap();
        closed(&m, "fusion");
        assert!(m.polys.iter().all(|p| p.v.len() == 4), "only quads");
        if op == 0 {
            assert!(vol(&m) > hard * 0.99 && vol(&m) < hard * 1.1, "{} against {hard}", vol(&m));
        }
    }
    // A body far too large for the grid is refused, not computed.
    let mut vast = a.clone();
    vast.pos.iter_mut().for_each(|p| *p *= 3e38);
    assert!(sdf::fuse(&vast, &vast, 0, 0.1, 40).is_err());
    assert!(sdf::fuse_all(&[(vast, 1)], 0.1, 40).is_err());
    let r = sdf::retopo(&a, 600, 30.0).unwrap();
    closed(&r, "retopology");
    assert!((300..1200).contains(&r.polys.len()), "{}", r.polys.len());
    assert!((vol(&r) - 1.0).abs() < 0.03, "{}", vol(&r));
}

#[test]
fn degenerate_shapes_are_refused() {
    let a = cube(Vec3::ZERO, Vec3::ONE);
    // A mesh whose polygons all have two corners has no body to fuse.
    let line = Mesh { pos: vec![Vec3::ZERO, Vec3::X], polys: vec![Poly { v: vec![0, 1], ..Default::default() }], ..Default::default() };
    assert!(sdf::fuse(&a, &line, 0, 0.1, 40).is_err());
    assert!(sdf::fuse(&line, &a, 0, 0.1, 40).is_err());
    assert!(sdf::fuse_all(&[(line.clone(), 1), (a.clone(), 2)], 0.1, 40).is_err());
    // Next to a main shape such a part is left out, whatever its role, and the rest is fused.
    for role in 1..=3 {
        let m = sdf::fuse_all(&[(a.clone(), 1), (line.clone(), role)], 0.1, 40).unwrap();
        assert!((vol(&m) - 1.0).abs() < 0.03, "role {role}: {}", vol(&m));
    }
    // Four coincident points enclose no area, so there is nothing to cover.
    let tri = |v: [u32; 3]| Poly { v: v.to_vec(), ..Default::default() };
    let tet = Mesh { pos: vec![Vec3::new(0.2, 0.3, 0.4); 4], polys: vec![tri([0, 1, 2]), tri([0, 3, 1]), tri([1, 3, 2]), tri([0, 2, 3])], ..Default::default() };
    assert!(sdf::retopo(&tet, 100, 0.0).is_err());
}

#[test]
fn growing_along_curves() {
    let path: Vec<Vec3> = (0..=16).map(|i| i as f32 / 16.0 * 3.0).map(|a| Vec3::new(a.cos(), a * 0.3, a.sin())).collect();
    let t = curve::tube(&path, false, (0.1, 0.05), 12, true);
    closed(&t, "tube");
    assert!(vol(&t) > 0.0);
    let ring: Vec<Vec3> = (0..24).map(|i| i as f32 / 24.0 * std::f32::consts::TAU).map(|a| Vec3::new(a.cos(), (2.0 * a).sin() * 0.3, a.sin())).collect();
    let t = curve::tube(&ring, true, (0.1, 0.1), 8, true);
    closed(&t, "closed tube");
    assert!(vol(&t) > 0.0);
    let mut m = cube(Vec3::ZERO, Vec3::ONE);
    m.sel_p = vec![0];
    let n = m.normal(0);
    curve::path_extrude(&mut m, Mode::Poly, &[Vec3::ZERO, n, n * 2.0 + n.any_orthonormal_vector()], 30.0, 0.5).unwrap();
    closed(&m, "path extrude");
    assert_eq!(m.polys.len(), 14);
    let mut m = Mesh::default();
    curve::add(&mut m, &ring, Line::Curve, true);
    let small: Vec<Vec3> = ring.iter().map(|p| *p * Vec3::new(0.4, 0.0, 0.4)).collect();
    m.curves.clear();
    curve::add(&mut m, &ring.iter().map(|p| *p * Vec3::new(1.0, 0.0, 1.0)).collect::<Vec<_>>(), Line::Curve, true);
    curve::add(&mut m, &small, Line::BSpline, true);
    assert!(curve::fill(&mut m, &[0, 1], &Poly::default()) >= 1);
    sound(&m, "fill with a hole");
    let area: f32 = (0..m.polys.len()).map(|p| m.area(p)).sum();
    assert!((area - std::f32::consts::PI * (1.0 - 0.16)).abs() < 0.08, "{area}");
    for k in [Line::Bezier, Line::BSpline, Line::Curve] {
        curve::convert(&mut m, &[0], k);
        assert_eq!(m.curves[0].kind, k);
        assert!(curve::sample(&m, &m.curves[0], 4).len() > 20);
    }
    let used = m.used();
    m.retain_verts(&used);
    assert!(m.curves.iter().all(|c| c.v.iter().all(|v| (*v as usize) < m.pos.len())));
    curve::loft(&mut m, &[0, 1], 12, 3, &Poly::default()).unwrap();
    assert_eq!(m.sel_p.len(), 36);
}

#[test]
fn letters() {
    for f in 0..curve::FONTS.len() {
        let m = curve::text("OdoCraft 8%&@", f, 1.0, 0.2, 4, Vec3::ZERO);
        closed(&m, curve::FONTS[f]);
        assert!(vol(&m) > 0.0, "{} faces outward", curve::FONTS[f]);
    }
    let flat = curve::text("Bo", 0, 1.0, 0.0, 6, Vec3::ZERO);
    assert!(flat.polys.len() < 14 && (0..flat.polys.len()).all(|p| flat.normal(p).z > 0.9));
}

#[test]
fn back_from_subdivision() {
    let a = prims::cube(Vec3::ZERO, Vec3::ONE, [3, 2, 1], 0.0, 1);
    for how in [How::Flat, How::Sds] {
        let mut m = a.clone();
        let l = m.work_polys();
        subdiv::subdivide_mesh(&mut m, &l, how);
        more::unsubdivide(&mut m).unwrap();
        closed(&m, "back");
        assert_eq!(m.polys.len(), a.polys.len());
    }
    let mut s = prims::sphere(Vec3::ZERO, Vec3::ONE, 1, 7, 5);
    assert!(more::unsubdivide(&mut s).is_err());
}

#[test]
fn fewer_polygons() {
    let a = prims::sphere(Vec3::ZERO, Vec3::ONE, 1, 48, 24);
    let mut m = a.clone();
    more::reduce(&mut m, 0.2).unwrap();
    closed(&m, "reduced");
    assert!(m.polys.len() < 480 && m.polys.len() > 400, "{}", m.polys.len());
    assert!((vol(&m) / vol(&a) - 1.0).abs() < 0.03, "{} {}", vol(&m), vol(&a));
}

#[test]
fn small_edits() {
    let grid = prims::cube(Vec3::ZERO, Vec3::ONE, [4; 3], 0.0, 1);
    let mut m = grid.clone();
    more::spike(&mut m, &[0, 5], 0.3);
    closed(&m, "spike");
    let mut m = grid.clone();
    let t = m.topo();
    let e = t.edges.iter().copied().find(|e| t.vverts[e.0 as usize].len() == 4 && t.vverts[e.1 as usize].len() == 4).unwrap();
    m.sel_e = vec![e];
    crate::sel::select_loop(&mut m, Mode::Edge).unwrap();
    let l = m.sel_e.clone();
    more::edge_extrude(&mut m, &l, 0.05, 0.2);
    closed(&m, "edge extrude");
    assert!(m.polys.len() > grid.polys.len());
    let mut m = cube(Vec3::ZERO, Vec3::ONE);
    let e = *m.topo().edges.first().unwrap();
    let corner = (m.pos[e.0 as usize], m.pos[e.1 as usize]);
    ops::bevel_edges(&mut m, &[e], 0.2, 0, 1.0);
    let t = m.topo();
    let across: Vec<E> = t.edges.iter().copied().filter(|e| (m.pos[e.0 as usize].distance(m.pos[e.1 as usize]) - 0.2 * 2f32.sqrt()).abs() < 1e-3).collect();
    assert_eq!(across.len(), 2);
    more::unbevel(&mut m, &across);
    closed(&m, "unbevel");
    assert_eq!(m.polys.len(), 6);
    for c in [corner.0, corner.1] {
        assert!(m.pos.iter().any(|p| p.distance(c) < 1e-4), "the corner is back");
    }
    let mut m = grid.clone();
    m.sel_p = (0..m.polys.len() as u32).filter(|p| m.poly_center(*p as usize).y > 0.49).collect();
    ops::delete(&mut m, Mode::Poly);
    let n = m.polys.len();
    more::fill_quads(&mut m, Mode::Edge, 0, false).unwrap();
    closed(&m, "fill quads");
    assert_eq!(m.polys.len(), n + 16);
    near(vol(&m), 1.0, "filled");
    let mut m = grid.clone();
    m.pos.iter_mut().filter(|p| p.x > 0.0).for_each(|p| p.y *= 1.5);
    more::symmetrize(&mut m, 0, 0.0, true);
    closed(&m, "symmetrize");
    for p in &m.pos {
        assert!(m.pos.iter().any(|q| q.distance(*p * Vec3::new(-1.0, 1.0, 1.0)) < 1e-4));
    }
    let mut m = grid.clone();
    let v = m.polys[0].v[0];
    more::tear(&mut m, &[v], 0.05);
    sound(&m, "tear");
    let v: Vec<u32> = grid.sel_as_verts(Mode::Poly);
    assert!(v.is_empty());
    let top: Vec<u32> = (0..grid.pos.len() as u32).filter(|v| grid.pos[*v as usize].y > 0.49).collect();
    let mut set = Kind::RadialAlign.defaults();
    set.set("size", 0.7);
    let mut some = grid.clone();
    some.sel_v = top.clone();
    let c = crate::align::radial(&some, &top, Mode::Vert, &set);
    assert_eq!(c.len(), top.len());
    let mid = c.iter().map(|c| c.1).sum::<Vec3>() / c.len() as f32;
    assert!(c.iter().all(|c| (c.1.distance(mid) - 0.7).abs() < 0.02));
    crate::align::linear(&grid, &top, Mode::Vert, &Kind::LinearAlign.defaults());
    more::relax(&grid, &top, 3, true, true);
}

#[test]
fn choosing_by_meaning() {
    let mut m = prims::cube(Vec3::ZERO, Vec3::ONE, [5; 3], 0.0, 1);
    pick::sharp(&mut m, 30.0);
    assert_eq!(m.sel_e.len(), 60, "the twelve hard edges");
    m.sel_p = vec![0];
    pick::level(&mut m, Mode::Poly, 5.0);
    assert_eq!(m.sel_p.len(), 25);
    let c = |m: &Mesh, p: Vec3| (0..m.pos.len() as u32).min_by(|a, b| m.pos[*a as usize].distance(p).total_cmp(&m.pos[*b as usize].distance(p))).unwrap();
    m.sel_v = vec![c(&m, Vec3::new(-0.5, 0.5, 0.5)), c(&m, Vec3::new(0.5, 0.5, 0.5))];
    pick::between(&mut m, Mode::Vert).unwrap();
    assert_eq!(m.sel_v.len(), 6);
    m.sel_v = vec![c(&m, Vec3::new(-0.5, 0.5, 0.1)), c(&m, Vec3::new(-0.1, 0.5, 0.1))];
    pick::pattern(&mut m, Mode::Vert, true).unwrap();
    assert!(m.pos[m.sel_v[2] as usize].distance(Vec3::new(0.3, 0.5, 0.1)) < 1e-4, "every second point");
    // Stored sets survive edits that renumber everything.
    m.sel_p = vec![3, 4];
    pick::store(&mut m, Mode::Poly, "two").unwrap();
    m.sel_e = vec![m.topo().edges[100]];
    pick::store(&mut m, Mode::Edge, "edge").unwrap();
    m.sel_p = vec![0];
    ops::delete(&mut m, Mode::Poly);
    m.clear_sel();
    assert_eq!(pick::recall(&mut m, 0), Mode::Poly);
    assert_eq!(m.sel_p, vec![2, 3]);
    assert_eq!(pick::recall(&mut m, 1), Mode::Edge);
    assert_eq!(m.sel_e.len(), 1);
}

fn overlap(m: &Mesh) -> f32 {
    // Texture area of all pieces against the area they really cover.
    let n = 300;
    let mut hits = vec![0u8; n * n];
    for p in &m.polys {
        let u = p.uvs().unwrap();
        for t in triangulate(&u.iter().map(|u| u.extend(0.0)).collect::<Vec<_>>()) {
            let t = t.map(|i| u[i]);
            let s = (t[1] - t[0]).perp_dot(t[2] - t[0]).signum();
            let (a, b) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
            for y in (a.y * n as f32) as usize..=((b.y * n as f32) as usize).min(n - 1) {
                for x in (a.x * n as f32) as usize..=((b.x * n as f32) as usize).min(n - 1) {
                    let q = (Vec2::new(x as f32, y as f32) + 0.5) / n as f32;
                    if (0..3).all(|i| (t[(i + 1) % 3] - t[i]).perp_dot(q - t[i]) * s > 1e-6) {
                        hits[y * n + x] += 1;
                    }
                }
            }
        }
    }
    hits.iter().filter(|h| **h > 1).count() as f32 / hits.iter().filter(|h| **h > 0).count().max(1) as f32
}

#[test]
fn texture_maps() {
    let shapes = [prims::cube(Vec3::ZERO, Vec3::ONE, [2; 3], 0.1, 2), prims::sphere(Vec3::ZERO, Vec3::ONE, 1, 24, 12), prims::torus(Vec3::ZERO, Vec3::splat(0.3), 1, 24, 12, 2.0, (0.0, 0.0))];
    for (i, s) in shapes.iter().enumerate() {
        for way in 0..5 {
            let mut m = s.clone();
            let l = m.work_polys();
            uv::project(&mut m, &l, way, 1).unwrap();
            assert!(m.polys.iter().all(|p| p.uvs().is_some_and(|u| u.iter().all(|u| u.is_finite()))));
            if way == 4 || (way == 1 && i < 2) {
                let (a, b) = uv::bounds(&m, &l).unwrap();
                assert!(a.min_element() > -1e-4 && b.max_element() < 1.0001, "{i} {way}: {a} {b}");
                assert!(overlap(&m) < 0.01, "shape {i} way {way}: overlap {}", overlap(&m));
            }
        }
    }
    // Half a ball opened along its rim keeps its angles.
    let mut m = prims::sphere(Vec3::ZERO, Vec3::ONE, 1, 24, 12);
    let keep: Vec<bool> = (0..m.polys.len()).map(|p| m.poly_center(p).y > 0.0).collect();
    m.retain_polys(&keep);
    let used = m.used();
    m.retain_verts(&used);
    let l = m.work_polys();
    uv::unwrap(&mut m, &l).unwrap();
    assert_eq!(uv::islands(&m, &l).len(), 1);
    assert!(overlap(&m) < 0.01);
    let mut worst = 0f32;
    for p in &m.polys {
        let u = p.uvs().unwrap();
        for i in 0..p.v.len() {
            let (a, b, c) = (i, (i + 1) % p.v.len(), (i + 2) % p.v.len());
            let q = |i: usize| m.pos[p.v[i] as usize];
            let x = (q(a) - q(b)).angle_between(q(c) - q(b));
            worst = worst.max((x - (u[a] - u[b]).angle_to(u[c] - u[b]).abs()).abs());
        }
    }
    assert!(worst < 0.2, "angles change by up to {worst}");
    assert!(uv::unwrap(&mut cube(Vec3::ZERO, Vec3::ONE), &[0, 1, 2, 3, 4, 5]).is_err(), "a closed box needs a seam");
}

#[test]
fn maps_survive_edits() {
    let mut a = prims::cube(Vec3::ZERO, Vec3::ONE, [3; 3], 0.0, 1);
    let l = a.work_polys();
    uv::project(&mut a, &l, 1, 1).unwrap();
    let n = a.pos.len();
    a.map_mut("Weight").val = (0..n).map(|i| a_x(i)).collect();
    let edits: [(&str, &dyn Fn(&mut Mesh)); 7] = [
        ("subdivide", &|m| {
            let l = m.work_polys();
            subdiv::subdivide_mesh(m, &l, How::Sds)
        }),
        ("triple", &|m| {
            let l = m.work_polys();
            ops::triple(m, &l)
        }),
        ("slice", &|m| {
            let l = m.work_polys();
            ops::plane_slice(m, &l, Vec3::splat(0.05), Vec3::new(1.0, 0.4, 0.2))
        }),
        ("bevel", &|m| {
            let e = m.topo().edges[7];
            ops::bevel_edges(m, &[e], 0.05, 2, 1.0)
        }),
        ("flip", &|m| {
            let l = m.work_polys();
            ops::flip(m, &l)
        }),
        ("mirror", &|m| {
            let l = m.work_polys();
            ops::mirror(m, &l, 0, 0.5, true, 0.001)
        }),
        ("boolean", &|m| *m = cut::boolean(m, &cube(Vec3::splat(0.5), Vec3::ONE), 1).unwrap()),
    ];
    for (name, f) in edits {
        let mut m = a.clone();
        f(&mut m);
        uv::carry(&a, &mut m);
        assert!(m.polys.iter().all(|p| p.uvs().is_some()), "{name}: every polygon stays mapped");
        assert!(m.maps[0].val.len() == m.pos.len() && m.maps[0].val.iter().all(|x| x.is_finite() && (-0.01..1.01).contains(x)), "{name}: weights");
    }
}
fn a_x(i: usize) -> f32 {
    (i % 11) as f32 / 10.0
}
