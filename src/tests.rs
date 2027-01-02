use crate::mesh::*;
use crate::ops::*;
use crate::tools::*;
use crate::{disp, io, prims, scene, sel, subdiv};
use glam::{Mat3, Vec3};

fn sound(m: &Mesh, what: &str) {
    for (i, p) in m.polys.iter().enumerate() {
        assert!(p.v.len() >= 3, "{what}: polygon {i} has {} corners", p.v.len());
        assert!(p.v.iter().all(|v| (*v as usize) < m.pos.len()), "{what}: corner out of range");
        let s: std::collections::HashSet<_> = p.v.iter().collect();
        assert_eq!(s.len(), p.v.len(), "{what}: polygon {i} repeats a point {:?}", p.v);
    }
    assert!(m.pos.iter().all(|p| p.is_finite()), "{what}: broken positions");
    assert!(m.topo().bad.is_empty(), "{what}: inconsistent edges");
    for p in &m.sel_p {
        assert!((*p as usize) < m.polys.len(), "{what}: selection");
    }
    let t = m.topo();
    assert!(m.sel_e.iter().all(|e| t.eid.contains_key(e)), "{what}: edge selection");
    assert!(m.sel_v.iter().all(|v| (*v as usize) < m.pos.len()), "{what}: point selection");
}
fn closed(m: &Mesh, what: &str) {
    sound(m, what);
    let t = m.topo();
    assert!(t.epolys.iter().all(|p| p.len() == 2), "{what}: has holes");
    assert!(signed_volume(m, None) > 0.0, "{what}: inside out {}", signed_volume(m, None));
    // Every point is used.
    assert!(m.used().iter().all(|u| *u), "{what}: loose points");
}
fn cube() -> Mesh {
    prims::cube(Vec3::ZERO, Vec3::ONE, [1; 3], 0.0, 1)
}
fn near(a: f32, b: f32) {
    assert!((a - b).abs() < 2e-3 * b.abs().max(1.0), "{a} is not {b}");
}
fn top(m: &Mesh) -> u32 {
    (0..m.polys.len()).max_by(|a, b| m.poly_center(*a).y.total_cmp(&m.poly_center(*b).y)).unwrap() as u32
}
fn run(k: Kind, m: &Mesh, mode: Mode, set: &[(&str, f32)]) -> Mesh {
    let mut p = k.defaults();
    for (a, b) in set {
        assert!(p.has(a), "{k:?} has no {a}");
        p.set(a, *b);
    }
    evaluate(k, m, &p, &Cx { mode, ..Default::default() }).unwrap()
}

/// Copies whose turn and size compound past the number range are refused, not placed at infinity.
#[test]
fn copies_that_grow_too_far_are_refused() {
    let mut p = Kind::Clone.defaults();
    p.set("count", 300.0);
    p.set("scale", 1.5);
    match crate::dup::places(Kind::Clone, &cube(), &p, &Cx::default()) {
        Ok(l) => assert!(l.iter().all(|(r, d)| r.x_axis.is_finite() && r.y_axis.is_finite() && r.z_axis.is_finite() && d.is_finite())),
        Err(e) => assert!(!e.is_empty()),
    }
}

#[test]
fn default_shapes() {
    let v = |k: Kind| {
        let m = prim_mesh(k, &k.defaults());
        closed(&m, k.label());
        (m.pos.len(), m.polys.len(), signed_volume(&m, None))
    };
    let c = v(Kind::Cube);
    assert_eq!((c.0, c.1), (8, 6));
    near(c.2, 1.0);
    let s = v(Kind::Sphere);
    assert_eq!((s.0, s.1), (2 + 24 * 11, 24 * 12));
    assert_eq!(v(Kind::Cylinder).1, 26);
    assert_eq!(v(Kind::Cone).1, 25);
    v(Kind::Capsule);
    assert_eq!(v(Kind::Torus).1, 24 * 12);
}

#[test]
fn shapes_on_every_axis() {
    for k in Kind::ALL.iter().filter(|k| k.is_prim() && **k != Kind::Arc) {
        for a in 0..3 {
            for mode in 0..3 {
                let mut p = k.defaults();
                p.set("axis", a as f32);
                p.set("mode", mode as f32);
                p.set("segs", 3.0);
                closed(&prim_mesh(*k, &p), k.label());
            }
        }
    }
    for n in 1..5 {
        closed(&prims::cube(Vec3::ONE, Vec3::new(1.0, 2.0, 3.0), [1, 2, n], 0.2, n), "round cube");
    }
    closed(&prims::cube(Vec3::ZERO, Vec3::ONE, [1; 3], 0.5, 4), "fully round cube");
    let flat = prims::cube(Vec3::ZERO, Vec3::new(1.0, 0.0, 1.0), [2, 1, 3], 0.0, 1);
    sound(&flat, "plane");
    assert_eq!(flat.polys.len(), 6);
    assert!(flat.normal(0).y > 0.9);
}

#[test]
fn polygon_bevel_and_extrude() {
    let mut m = cube();
    m.sel_p = vec![top(&m)];
    let b = run(Kind::PolyBevel, &m, Mode::Poly, &[("shift", 0.5), ("inset", 0.1)]);
    closed(&b, "bevel");
    assert_eq!((b.pos.len(), b.polys.len()), (12, 10));
    // Frustum volume on top of the cube.
    near(signed_volume(&b, None), 1.0 + 0.5 / 3.0 * (1.0 + 0.64 + 0.8));
    let t = &b.polys[b.sel_p[0] as usize];
    assert!(t.v.iter().all(|v| (b.pos[*v as usize].x.abs() - 0.4).abs() < 1e-5 && (b.pos[*v as usize].y - 1.0).abs() < 1e-5));
    let b = run(Kind::PolyBevel, &m, Mode::Poly, &[("shift", 0.6), ("inset", 0.3), ("segs", 3.0)]);
    closed(&b, "bevel 3");
    assert_eq!(b.polys.len(), 6 + 12);
    let e = run(Kind::Extrude, &m, Mode::Poly, &[("py", 1.0), ("segs", 2.0)]);
    closed(&e, "extrude");
    near(signed_volume(&e, None), 2.0);
    // All faces, grouped and one by one.
    m.sel_p.clear();
    let g = run(Kind::PolyBevel, &m, Mode::Poly, &[("shift", 0.5), ("group", 1.0)]);
    closed(&g, "grouped");
    near(signed_volume(&g, None), 8.0);
    let s = run(Kind::PolyBevel, &m, Mode::Poly, &[("shift", 0.5)]);
    closed(&s, "single");
    near(signed_volume(&s, None), 1.0 + 6.0 * 0.5);
}

#[test]
fn smooth_shift_and_thicken() {
    let mut m = cube();
    // The default limit of 89.5 degrees keeps cube faces apart, a larger one joins them.
    near(signed_volume(&run(Kind::SmoothShift, &m, Mode::Poly, &[("shift", 0.5)]), None), 4.0);
    near(signed_volume(&run(Kind::SmoothShift, &m, Mode::Poly, &[("shift", 0.5), ("angle", 120.0)]), None), 8.0);
    let mut p = prims::cube(Vec3::ZERO, Vec3::new(2.0, 0.0, 2.0), [4, 1, 4], 0.0, 1);
    for d in [0.1, -0.1] {
        let t = run(Kind::Thicken, &p, Mode::Poly, &[("shift", d)]);
        closed(&t, "thicken");
        near(signed_volume(&t, None), 0.4);
    }
    let t = run(Kind::Thicken, &p, Mode::Poly, &[("shift", 0.1), ("both", 1.0)]);
    closed(&t, "thicken both");
    near(signed_volume(&t, None), 0.4);
    p.sel_p = vec![0, 1];
    assert_eq!(run(Kind::Thicken, &p, Mode::Poly, &[("shift", 0.1)]).polys.len(), 16 + 2 + 6);
    m.sel_p = vec![top(&m)];
    closed(&run(Kind::SmoothShift, &m, Mode::Poly, &[("shift", 0.5), ("scale", 0.5)]), "scaled");
}

#[test]
fn edge_bevel() {
    let mut m = cube();
    let all: Vec<E> = m.topo().edges.clone();
    for level in 0..5 {
        for n in 1..=12 {
            m.sel_e = all[..n].to_vec();
            let b = run(Kind::EdgeBevel, &m, Mode::Edge, &[("inset", 0.1), ("level", level as f32)]);
            closed(&b, &format!("edge bevel of {n}, level {level}"));
            let v = signed_volume(&b, None);
            assert!(v < 1.0 && v > 0.8, "volume {v}");
        }
    }
    m.sel_e = vec![all[0]];
    let b = run(Kind::EdgeBevel, &m, Mode::Edge, &[("inset", 0.1)]);
    near(signed_volume(&b, None), 1.0 - 0.005);
    assert_eq!(b.polys.len(), 7);
    // Rounded: the missing part of a quarter circle.
    let b = run(Kind::EdgeBevel, &m, Mode::Edge, &[("inset", 0.2), ("level", 8.0)]);
    let cut = 0.04 * (1.0 - std::f32::consts::FRAC_PI_4);
    near(signed_volume(&b, None), 1.0 - cut);
    assert_eq!(b.polys.len(), 6 + 16);
    // All twelve edges with a round corner: a cube with ball corners.
    m.sel_e = all;
    let b = run(Kind::EdgeBevel, &m, Mode::Edge, &[("inset", 0.2), ("level", 4.0)]);
    for p in &b.pos {
        let i = p.clamp(Vec3::splat(-0.3), Vec3::splat(0.3));
        assert!((p.distance(i) - 0.2).abs() < 2e-3 || p.abs().max_element() > 0.4999, "{p}");
    }
    // A denser model with loops, ends and crossings.
    let base = prims::cube(Vec3::ZERO, Vec3::ONE, [3; 3], 0.0, 1);
    let e = base.topo().edges.clone();
    for k in 0..60 {
        let mut b = base.clone();
        b.sel_e = e.iter().enumerate().filter(|(i, _)| (i * 7 + k * 13) % 11 < 1 + k % 6).map(|(_, e)| *e).collect();
        for level in [0, 2] {
            closed(&run(Kind::EdgeBevel, &b, Mode::Edge, &[("inset", 0.03), ("level", level as f32)]), &format!("pattern {k}/{level}"));
        }
    }
    let mut p = prims::cube(Vec3::ZERO, Vec3::new(1.0, 0.0, 1.0), [3, 1, 3], 0.0, 1);
    p.sel_e = p.topo().edges.clone();
    for level in [0, 1, 2] {
        sound(&run(Kind::EdgeBevel, &p, Mode::Edge, &[("inset", 0.05), ("level", level as f32)]), "open bevel");
    }
}

#[test]
fn vertex_tools() {
    let mut m = cube();
    m.sel_v = vec![0];
    let b = run(Kind::VertBevel, &m, Mode::Vert, &[("inset", 0.3)]);
    closed(&b, "vertex bevel");
    near(signed_volume(&b, None), 1.0 - 0.027 / 6.0);
    m.sel_v = (0..8).collect();
    closed(&run(Kind::VertBevel, &m, Mode::Vert, &[("inset", 0.3)]), "all vertices");
    let x = run(Kind::VertExtrude, &m, Mode::Vert, &[("inset", 0.2), ("shift", 0.3)]);
    closed(&x, "vertex extrude");
    let mut a = cube();
    a.append(&cube());
    assert_eq!(merge_verts(&mut a, &(0..16).collect::<Vec<_>>(), 0.001, true), 8);
    let mut j = cube();
    j.sel_v = vec![0, 1];
    join_verts(&mut j, &[vec![0, 1]], true);
    closed(&j, "join");
    assert_eq!(j.pos.len(), 7);
}

#[test]
fn slicing() {
    let mut m = cube();
    m.sel_e = vec![m.topo().edges[0]];
    let s = run(Kind::LoopSlice, &m, Mode::Edge, &[]);
    closed(&s, "loop slice");
    assert_eq!((s.pos.len(), s.polys.len(), s.sel_e.len()), (12, 10, 4));
    let s = run(Kind::LoopSlice, &m, Mode::Edge, &[("count", 3.0), ("mode", 2.0)]);
    closed(&s, "three cuts");
    assert_eq!(s.polys.len(), 6 + 12);
    m.sel_e = m.topo().edges.clone();
    let s = run(Kind::LoopSlice, &m, Mode::Edge, &[]);
    closed(&s, "all directions");
    assert_eq!(s.polys.len(), 24);
    m.clear_sel();
    let c = run(Kind::Slice, &m, Mode::Poly, &[("cx", -1.0), ("cy", 0.1), ("ex", 1.0), ("ey", 0.2), ("vz", 1.0)]);
    closed(&c, "slice");
    assert_eq!(c.polys.len(), 10);
    near(signed_volume(&c, None), 1.0);
    let c = run(Kind::Julienne, &m, Mode::Poly, &[("nx", 3.0), ("ny", 2.0), ("nz", 1.0)]);
    closed(&c, "julienne");
    near(signed_volume(&c, None), 1.0);
    assert_eq!(c.polys.len(), 2 * (4 * 3 + 3 * 2 + 4 * 2));
    let t = prim_mesh(Kind::Torus, &Kind::Torus.defaults());
    closed(&run(Kind::Slice, &t, Mode::Poly, &[("cx", -2.0), ("cz", 0.013), ("ex", 2.0), ("ez", 0.2), ("vy", 1.0)]), "ring cut");
    // Cuts through a dented polygon must stay inside it.
    let mut u = Mesh::default();
    for p in [(0., 0.), (3., 0.), (3., 2.), (2., 2.), (2., 1.), (1., 1.), (1., 2.), (0., 2.)] {
        u.add_vert(Vec3::new(p.0, p.1, 0.0));
    }
    u.add_poly((0..8).collect(), &Poly::default());
    let c = run(Kind::Slice, &u, Mode::Poly, &[("cx", -1.0), ("cy", 1.5), ("ex", 4.0), ("ey", 1.5), ("vz", 1.0)]);
    sound(&c, "U shape");
    assert_eq!(c.polys.len(), 3);
    near((0..3).map(|i| c.area(i)).sum::<f32>(), 5.0);
}

#[test]
fn copies_and_sweeps() {
    let mut half = prims::cube(Vec3::new(0.5, 0.0, 0.0), Vec3::ONE, [1; 3], 0.0, 1);
    let side = (0..6).find(|i| half.poly_center(*i).x < 0.1).unwrap();
    let keep: Vec<bool> = (0..6).map(|i| i != side).collect();
    half.retain_polys(&keep);
    let m = run(Kind::Mirror, &half, Mode::Poly, &[]);
    closed(&m, "mirror");
    near(signed_volume(&m, None), 2.0);
    let a = run(Kind::Array, &cube(), Mode::Poly, &[("nx", 3.0), ("ny", 2.0), ("nz", 1.0), ("ox", 2.0), ("oy", 2.0)]);
    closed(&a, "array");
    assert_eq!(a.polys.len(), 36);
    // Left alone it makes 2 x 1 x 2 copies.
    assert_eq!(run(Kind::Array, &cube(), Mode::Poly, &[]).polys.len(), 24);
    let r = run(Kind::RadialArray, &cube(), Mode::Poly, &[("cx", 3.0), ("count", 5.0)]);
    closed(&r, "radial array");
    assert_eq!(r.polys.len(), 30);
    // A square swept around makes a ring.
    let mut q = Mesh::default();
    for p in [(1., 0.), (2., 0.), (2., 1.), (1., 1.)] {
        q.add_vert(Vec3::new(p.0, p.1, 0.0));
    }
    q.add_poly(vec![0, 1, 2, 3], &Poly::default());
    q.sel_p = vec![0];
    let s = run(Kind::RadialSweep, &q, Mode::Poly, &[("sides", 64.0)]);
    closed(&s, "ring");
    near(signed_volume(&s, None) / 9.4096, 1.0);
    sound(&run(Kind::RadialSweep, &q, Mode::Poly, &[("end", 90.0)]), "quarter");
    q.sel_p.clear();
    q.sel_e = vec![(0, 1), (1, 2)];
    sound(&run(Kind::RadialSweep, &q, Mode::Edge, &[("end", 200.0)]), "edge sweep");
}

#[test]
fn bridging() {
    let mut m = cube();
    let mut b = cube();
    b.pos.iter_mut().for_each(|p| p.y += 3.0);
    let t = top(&m);
    let low = (0..6).min_by(|x, y| b.poly_center(*x).y.total_cmp(&b.poly_center(*y).y)).unwrap() as u32;
    m.append(&b);
    m.sel_p = vec![t, low + 6];
    for s in [1.0, 4.0] {
        let r = run(Kind::Bridge, &m, Mode::Poly, &[("segs", s)]);
        closed(&r, "bridge");
        near(signed_volume(&r, None), 4.0);
    }
    // Same thing from open borders, using edges.
    let mut keep = vec![true; 12];
    m.sel_p.iter().for_each(|p| keep[*p as usize] = false);
    let mut e = m.clone();
    e.retain_polys(&keep);
    e.sel_p.clear();
    sel::boundary(&mut e);
    assert_eq!(e.sel_e.len(), 8);
    let r = run(Kind::Bridge, &e, Mode::Edge, &[("segs", 2.0)]);
    closed(&r, "edge bridge");
    // Different point counts.
    let mut a = prims::cylinder(Vec3::ZERO, Vec3::ONE, 1, 12, 1, (true, true), 0.0);
    let t = top(&a);
    let n = a.polys.len() as u32;
    a.append(&b);
    a.sel_p = vec![t, low + n];
    closed(&run(Kind::Bridge, &a, Mode::Poly, &[]), "uneven bridge");
}

#[test]
fn removing_and_repairing() {
    let mut m = prims::cube(Vec3::ZERO, Vec3::ONE, [2; 3], 0.0, 1);
    let v = m.pos.iter().position(|p| p.x.abs() < 1e-6 && p.z.abs() < 1e-6 && p.y > 0.4).unwrap() as u32;
    let mut r = m.clone();
    r.sel_v = vec![v];
    remove(&mut r, Mode::Vert);
    sound(&r, "remove vertex");
    let mut r = m.clone();
    let t = m.topo();
    r.sel_e = t.vverts[v as usize].iter().map(|w| ek(v, *w)).collect();
    remove(&mut r, Mode::Edge);
    closed(&r, "remove edges");
    assert_eq!(r.polys.len(), 24 - 3);
    let mut d = m.clone();
    d.sel_v = vec![v];
    delete(&mut d, Mode::Vert);
    sound(&d, "delete");
    assert_eq!(d.polys.len(), 20);
    assert_eq!(close_holes(&mut d, Mode::Vert), 1);
    closed(&d, "closed hole");
    let mut f = m.clone();
    flip(&mut f, &[0, 3, 7]);
    unify(&mut f, &(0..24).collect::<Vec<_>>());
    closed(&f, "unify");
    triple(&mut m, &(0..24).collect::<Vec<_>>());
    closed(&m, "triple");
    assert_eq!(m.polys.len(), 48);
    quadruple(&mut m, &(0..48).collect::<Vec<_>>());
    closed(&m, "quadruple");
    assert_eq!(m.polys.len(), 24);
    m.sel_e = vec![m.topo().edges[0]];
    spin_edges(&mut m);
    sound(&m, "spin");
    m.sel_p = vec![0, 1];
    split_off(&mut m, Mode::Poly);
    sound(&m, "split off");
}

#[test]
fn subdividing() {
    let m = cube();
    for (how, v) in [(subdiv::How::Flat, 1.0), (subdiv::How::Smooth, 1.6), (subdiv::How::Sds, 0.55)] {
        let mut s = m.clone();
        subdivide(&mut s, how);
        closed(&s, "subdivide");
        assert_eq!((s.pos.len(), s.polys.len()), (26, 24));
        assert!((signed_volume(&s, None) - v).abs() < 0.25, "{}", signed_volume(&s, None));
        let mut s = m.clone();
        s.sel_p = vec![0, 1];
        subdivide(&mut s, how);
        closed(&s, "subdivide part");
    }
    // Known values: a cube corner moves to 5/9 of its place in the first step.
    let mut s = m.clone();
    s.polys.iter_mut().for_each(|p| p.subd = true);
    let f = subdiv::subdivide(&s, 1);
    assert!((f.pos[0].abs().x - 0.5 * 5.0 / 9.0).abs() < 1e-5, "{}", f.pos[0]);
    for e in m.topo().edges {
        s.crease.insert(e, 1.0);
    }
    let f = subdiv::subdivide(&s, 3);
    assert!((f.pos[0].abs() - Vec3::splat(0.5)).length() < 1e-5, "creased corners stay");
    assert_eq!(f.quads.len(), 6 * 64);
    assert_eq!(f.lines.len(), 12);
    let d = disp::Disp::build(&s, 2, &[40.0]);
    assert_eq!(d.tris.len(), 6 * 16 * 2);
    let h = d.bvh().hit(Vec3::new(0.1, 0.13, 5.0), -Vec3::Z, 0.0, 100.0, false).unwrap();
    assert!((h.t - 4.5).abs() < 1e-4);
}

#[test]
fn moving_points() {
    let m = prims::cube(Vec3::ZERO, Vec3::splat(2.0), [4; 3], 0.0, 1);
    let r = run(Kind::Rotate, &m, Mode::Poly, &[("ry", 720.0)]);
    assert!(r.pos.iter().zip(&m.pos).all(|(a, b)| a.distance(*b) < 1e-4));
    for v in [Vec3::new(30.0, -45.0, 10.0), Vec3::new(-80.0, 170.0, -20.0), Vec3::new(5.0, 0.0, 90.0)] {
        assert!((to_euler(euler(v)) - v).length() < 1e-3, "{v} {}", to_euler(euler(v)));
    }
    // Linear falloff: nothing at the end, everything at the start, half in the middle.
    let mut p = Kind::Move.defaults();
    p.set("px", 1.0);
    let mut cx = Cx { mode: Mode::Poly, ..Default::default() };
    cx.falloff.kind = Fall::Linear;
    cx.falloff.start = Vec3::Y;
    cx.falloff.end = -Vec3::Y;
    let r = evaluate(Kind::Move, &m, &p, &cx).unwrap();
    for (a, b) in r.pos.iter().zip(&m.pos) {
        near(a.x - b.x, (b.y + 1.0) / 2.0);
    }
    for s in 0..5 {
        assert_eq!((ease(0.0, s, 0.0, 0.0), ease(1.0, s, 0.0, 0.0)), (0.0, 1.0));
    }
    near(ease(0.5, 3, 0.0, 0.0), 0.5);
    // Symmetry: moving one side out moves the other side the other way.
    let mut s = m.clone();
    s.sel_v = vec![m.pos.iter().position(|p| *p == Vec3::ONE).unwrap() as u32];
    let cx = Cx { mode: Mode::Vert, sym: Some(0), ..Default::default() };
    let r = evaluate(Kind::Move, &s, &p, &cx).unwrap();
    let o = m.pos.iter().position(|p| *p == Vec3::new(-1.0, 1.0, 1.0)).unwrap();
    assert_eq!(r.pos[o], Vec3::new(-2.0, 1.0, 1.0));
    // Local groups each scale about their own middle.
    let mut two = cube();
    let mut b = cube();
    b.pos.iter_mut().for_each(|p| p.x += 5.0);
    two.append(&b);
    let groups = clusters(&two, Mode::Poly);
    assert_eq!(groups.len(), 2);
    let cx = Cx {
        groups: groups
            .into_iter()
            .map(|v| {
                let (a, b) = two.bounds(&v).unwrap();
                Group { center: (a + b) * 0.5, frame: Mat3::IDENTITY, verts: v }
            })
            .collect(),
        ..Default::default()
    };
    let mut p = Kind::UScale.defaults();
    p.set("factor", 0.5);
    near(signed_volume(&evaluate(Kind::UScale, &two, &p, &cx).unwrap(), None), 0.25);
    // Deformers keep the surface whole.
    for (k, a) in [(Kind::Bend, "angle"), (Kind::Push, "amount"), (Kind::Jitter, "all"), (Kind::Quantize, "all")] {
        let r = run(k, &m, Mode::Poly, &[(a, if a == "angle" { 60.0 } else { 0.2 })]);
        closed(&r, k.label());
        assert!(r.pos != m.pos, "{k:?} does nothing");
    }
    let j = run(Kind::Jitter, &m, Mode::Poly, &[("all", 0.1)]);
    let rough = |m: &Mesh| (0..m.polys.len()).map(|i| m.area(i)).sum::<f32>();
    let s = run(Kind::Smooth, &j, Mode::Poly, &[("iter", 20.0)]);
    assert!(rough(&s) < rough(&j) && signed_volume(&s, None) > 3.0, "{} {}", rough(&s), signed_volume(&s, None));
    let mut e = m.clone();
    e.sel_e = vec![];
    sel::all(&mut e, Mode::Edge);
}

#[test]
fn choosing_parts() {
    let mut m = prims::cube(Vec3::ZERO, Vec3::ONE, [4; 3], 0.0, 1);
    let t = m.topo();
    let e = *t.edges.iter().find(|e| t.vverts[e.0 as usize].len() == 4 && t.vverts[e.1 as usize].len() == 4 && {
        let (a, b) = (m.pos[e.0 as usize], m.pos[e.1 as usize]);
        a.y > 0.49 && b.y > 0.49 && a.z.abs() < 1e-5 && b.z.abs() < 1e-5
    }).unwrap();
    m.sel_e = vec![e];
    sel::select_loop(&mut m, Mode::Edge).unwrap();
    assert_eq!(m.sel_e.len(), 16);
    sel::step_loop(&mut m, true);
    assert_eq!(m.sel_e.len(), 16);
    let mut b = m.clone();
    b.sel_e = vec![e];
    sel::ring(&mut b);
    assert_eq!(b.sel_e.len(), 16);
    m.sel_p = vec![0];
    sel::grow(&mut m, Mode::Poly);
    let n = m.sel_p.len();
    assert!(n > 1);
    sel::shrink(&mut m, Mode::Poly);
    assert_eq!(m.sel_p.len(), 1);
    sel::invert(&mut m, Mode::Poly);
    assert_eq!(m.sel_p.len(), 95);
    sel::connected(&mut m, Mode::Poly);
    assert_eq!(m.sel_p.len(), 96);
    let v = m.pos.iter().position(|p| p.x > 0.49 && p.y > 0.49 && p.z > 0.49).unwrap() as u32;
    m.sel_v = vec![v];
    sel::mirror_pick(&mut m, Mode::Vert, 0);
    assert_eq!(m.sel_v.len(), 2);
}

#[test]
fn files() {
    let mut s = scene::Scene::start();
    let id = s.active().unwrap();
    let mut c = cube();
    c.crease.insert(ek(0, 1), 0.5);
    c.polys[1].subd = true;
    c.polys[2].mat = 1;
    s.materials.push(scene::Material { name: "Red paint".into(), diff_col: [1.0, 0.1, 0.1], ..Default::default() });
    s.set_mesh(id, c.clone());
    s.get_mut(id).unwrap().pos.y = 2.0;
    let dir = std::env::temp_dir().join(format!("odocraft-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("a.mcraft");
    io::save_scene(&p, &s).unwrap();
    let (r, _) = io::open(&p).unwrap();
    let m = r.mesh().unwrap();
    assert_eq!((m.pos.clone(), m.polys.clone(), m.crease.len()), (c.pos.clone(), c.polys.clone(), 1));
    assert_eq!(r.materials, s.materials);
    let p = dir.join("a.obj");
    io::save_obj(&p, &s).unwrap();
    let (r, _) = io::open(&p).unwrap();
    let m = r.mesh().unwrap();
    closed(m, "obj");
    near(signed_volume(m, None), 1.0);
    near(m.poly_center(0).y + m.poly_center(1).y, 4.0 + c.poly_center(0).y + c.poly_center(1).y);
    assert!(r.materials.iter().any(|m| m.name == "Red_paint" && m.diff_col[1] < 0.1));
    let p = dir.join("a.stl");
    io::save_stl(&p, &s).unwrap();
    assert!(std::fs::metadata(&p).unwrap().len() > 84);
    std::fs::write(dir.join("bad.lxo"), b"FORM\0\0\0\x10LXOBPOLS\xff\xff\xff\xffFACE").unwrap();
    let _ = io::open(&dir.join("bad.lxo"));
    assert!(io::open(&dir.join("a.stl")).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The material library is found whatever the indentation or the Unicode spaces before its line.
#[test]
fn obj_material_library_is_found_with_any_spacing() {
    let dir = std::env::temp_dir().join(format!("odocraft-mtl-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.mtl"), "newmtl Red\nKd 1 0 0\n").unwrap();
    let tri = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
    for head in ["mtllib a.mtl", "  mtllib a.mtl", "\u{2003}\u{a0}\u{a0}mtllib a.mtl"] {
        let (s, _) = io::read_obj(&format!("{head}\n{tri}"), "x", Some(&dir)).unwrap();
        assert!(s.materials.iter().any(|m| m.name == "Red"), "{head:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
/// A vertex line without three numbers would move every later point, so the file is refused.
#[test]
fn obj_refuses_a_vertex_line_that_is_not_three_numbers() {
    assert!(io::read_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n", "x", None).is_ok());
    assert!(io::read_obj("v 1 2\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 2 3 4\n", "x", None).is_err());
    assert!(io::read_obj("v 0 0 0\nv 1 x 3\nv 0 1 0\nf 1 2 3\n", "x", None).is_err());
}

#[test]
fn hostile_picture_sizes_get_a_placeholder() {
    let dir = std::env::temp_dir().join(format!("odocraft-pic-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = scene::Scene::start();
    for size in [32768, 65535] {
        s.images = vec![scene::Picture { name: "Huge".into(), w: size, h: size, px: std::sync::Arc::new(vec![]) }];
        let p = dir.join("huge.mcraft");
        io::save_scene(&p, &s).unwrap();
        let (r, _) = io::open(&p).unwrap();
        assert_eq!((r.images[0].w, r.images[0].h, r.images[0].px.len()), (1, 1, 4));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Large textures are ordinary work, not damage.
#[test]
fn large_textures_have_room() {
    for (w, h) in [(8192, 8192), (16384, 8192), (16384, 16384)] {
        assert!(scene::dot_bytes(w, h).is_some(), "{w} x {h}");
    }
    for (w, h) in [(32768, 32768), (65535, 65535), (u32::MAX, u32::MAX)] {
        assert!(scene::dot_bytes(w, h).is_none(), "{w} x {h}");
    }
}

#[test]
fn hostile_picture_length_is_refused() {
    let dir = std::env::temp_dir().join(format!("odocraft-pic2-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = scene::Scene::start();
    s.images = vec![scene::Picture::plain("Dot", 1, [255, 0, 0])];
    let p = dir.join("long.mcraft");
    io::save_scene(&p, &s).unwrap();
    let mut t: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    t["scene"]["images"][0]["px"][0] = serde_json::json!(usize::MAX);
    std::fs::write(&p, t.to_string()).unwrap();
    assert!(io::open(&p).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// CRC-32 as PNG chunks use it.
fn png_crc(d: &[u8]) -> u32 {
    let mut c = !0u32;
    for b in d {
        c ^= *b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}
fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut o = (data.len() as u32).to_be_bytes().to_vec();
    o.extend_from_slice(kind);
    o.extend_from_slice(data);
    let crc = png_crc(&o[4..]);
    o.extend_from_slice(&crc.to_be_bytes());
    o
}

#[test]
fn huge_png_header_is_refused_before_decoding() {
    let mut head = vec![];
    head.extend_from_slice(&(1u32 << 20).to_be_bytes());
    head.extend_from_slice(&(1u32 << 20).to_be_bytes());
    head.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend(png_chunk(b"IHDR", &head));
    png.extend(png_chunk(b"IDAT", &[]));
    png.extend(png_chunk(b"IEND", &[]));
    assert_eq!(io::read_png(&png).unwrap_err(), "The picture is too large");
}

#[test]
fn replicas_are_trimmed_to_the_polygon_limit() {
    let mut s = scene::Scene::start();
    let id = s.active().unwrap();
    let c = cube();
    let polys = c.polys.len();
    s.set_mesh(id, c);
    let r = s.add("Copies", scene::What::Replica(id, std::sync::Arc::new(vec![glam::Mat4::IDENTITY; 1_000_000])));
    let s = io::sound(s);
    let kept = match &s.get(r).unwrap().what {
        scene::What::Replica(_, at) => at.len(),
        _ => panic!("not a replicator"),
    };
    assert_eq!(kept, crate::dup::LIMIT / polys);
}

#[test]
fn weight_maps_are_bounded() {
    let mut maps: Vec<VMap> = vec![];
    for i in 0..100 {
        let name = format!("W{i}");
        if scene::room_for_map(&maps, &name, 1 << 20) {
            maps.push(VMap { name, val: vec![] });
        }
    }
    // With a million points only 64 maps fit.
    assert_eq!(maps.len(), 64);
    assert!(!scene::room_for_map(&maps, "W0", 1), "names are not repeated");
}

/// Every file with one of these endings in the folder that `ODOCRAFT_SAMPLES` names and the folders in it.
/// Nothing when it is not set; the tests that need sample scenes then have nothing to check.
pub fn samples(ends: &[&str]) -> Vec<std::path::PathBuf> {
    let Some(root) = std::env::var_os("ODOCRAFT_SAMPLES") else { return vec![] };
    let root = std::path::PathBuf::from(root);
    assert!(root.is_dir(), "ODOCRAFT_SAMPLES is no folder: {}", root.display());
    let (mut todo, mut out) = (vec![root], vec![]);
    while let Some(d) = todo.pop() {
        for p in std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()) {
            if p.is_dir() {
                todo.push(p)
            } else if p.extension().is_some_and(|x| ends.contains(&x.to_string_lossy().to_lowercase().as_str())) {
                out.push(p)
            }
        }
    }
    out
}

/// Opens every sample scene.
#[test]
fn sample_scenes() {
    let l = samples(&["lxo", "lxl"]);
    let mut n = 0;
    for p in &l {
        let (s, note) = io::open(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let c: Vec<_> = s.items.iter().filter_map(|i| i.mesh()).map(|m| (m.pos.len(), m.polys.len(), m.polys.iter().filter(|p| p.subd).count(), m.crease.len())).collect();
        let lines = s.items.iter().filter_map(|i| i.mesh()).any(|m| !m.curves.is_empty());
        assert!(lines || c.iter().any(|c| c.1 > 0) || !note.is_empty(), "{}: nothing read", p.display());
        n += c.iter().map(|c| c.1).sum::<usize>();
        println!("{} {c:?} mats {} {note}", p.file_name().unwrap().to_string_lossy(), s.materials.len());
        for i in s.items.iter().filter_map(|i| i.mesh()) {
            disp::Disp::build(i, 1, &vec![40.0; s.materials.len()]);
        }
    }
    println!("{} files, {n} polygons", l.len());
}

/// Everything written in the mechanics sheet about a tool is what the tool starts with.
#[test]
fn mechanics_sheet() {
    // The notes are not part of every copy of the code.
    let Ok(t) = std::fs::read_to_string("mechanics.json") else { return };
    let j: serde_json::Value = serde_json::from_str(&t).unwrap();
    let mut n = 0;
    for v in j["values"].as_array().unwrap() {
        let (g, name) = (v["group"].as_str().unwrap(), v["name"].as_str().unwrap());
        assert!(v["source"].is_string() || v["estimated"] == true, "{g} {name}");
        let Some(k) = Kind::ALL.iter().find(|k| k.label() == g) else { continue };
        let p = k.defaults();
        let Some(a) = p.0.iter().find(|a| a.label == name) else { continue };
        let want = &v["value"];
        let k = if v["unit"] == "%" { 0.01 } else { 1.0 };
        let same = match a.val {
            Val::F(x) => (want.as_f64().unwrap() * k - x as f64).abs() < 1e-5,
            Val::I(x) => want.as_i64() == Some(x as i64),
            Val::B(x) => want.as_bool() == Some(x),
            Val::C(x) => want.as_str() == Some(a.choices[x]),
        };
        assert!(same, "{g} {name}: the sheet says {want}, the program {:?}", a.val);
        n += 1;
    }
    assert!(n > 90, "only {n} compared");
}

/// Prints the starting values that are not zero and not yet in the mechanics sheet.
#[test]
#[ignore]
fn list_defaults() {
    // The notes are not part of every copy of the code.
    let Ok(t) = std::fs::read_to_string("mechanics.json") else { return };
    let j: serde_json::Value = serde_json::from_str(&t).unwrap();
    let all = j["values"].as_array().unwrap();
    for k in Kind::ALL {
        let mut line = String::new();
        for a in &k.defaults().0 {
            let v = match a.val {
                Val::F(x) if x != 0.0 => format!("{x}"),
                Val::I(x) if x != 0 => format!("{x}"),
                Val::B(true) => "true".into(),
                Val::C(x) => a.choices[x].to_string(),
                _ => continue,
            };
            if !all.iter().any(|e| e["group"] == k.label() && e["name"] == a.label) {
                line += &format!(" {}={v};", a.label);
            }
        }
        if !line.is_empty() {
            println!("{}:{line}", k.label());
        }
    }
}

/// A flat sheet with its middle pulled up: corners stay and the middle sinks.
#[test]
fn smoothing_rules() {
    let mut m = prims::cube(Vec3::ZERO, Vec3::new(2.0, 0.0, 2.0), [2, 1, 2], 0.0, 1);
    let mid = m.pos.iter().position(|p| p.length() < 1e-5).unwrap();
    m.pos[mid].y = 1.0;
    let side = m.pos.iter().position(|p| p.x == 1.0 && p.z == 0.0).unwrap();
    m.pos[side].x = 1.5;
    let s = run(Kind::Smooth, &m, Mode::Poly, &[("iter", 5.0)]);
    for (a, b) in m.pos.iter().zip(&s.pos) {
        if a.x.abs() == 1.0 && a.z.abs() == 1.0 {
            assert_eq!(a, b, "corners are locked");
        }
    }
    assert!(s.pos[mid].y < 1.0, "the peak sinks");
    assert!(s.pos[side] != m.pos[side], "the border may move");
    let held = run(Kind::Smooth, &m, Mode::Poly, &[("iter", 5.0), ("lock", 1.0)]);
    for (i, (a, b)) in m.pos.iter().zip(&held.pos).enumerate() {
        assert!(i == mid || a == b, "a locked border does not move");
    }
}
