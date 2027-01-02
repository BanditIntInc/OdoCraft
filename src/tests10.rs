//! Saving and opening LXO scenes, and what came with the newly arranged panels.
use crate::anim::{Key, Track};
use crate::app::*;
use crate::mesh::*;
use crate::scene::*;
use crate::shade::{self, By, ENV, Kind, Pat, Pattern, RENDER};
use crate::{io, lxo, prims};
use glam::{Vec2, Vec3};
use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("odocraft-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
/// A scene with something of everything.
fn full() -> Scene {
    let mut s = Scene::start();
    s.materials.push(Material { name: "Red Paint".into(), diff_col: [0.8, 0.1, 0.05], rough: 0.25, spec_fres: 0.5, smooth: 30.0, ior: 1.4, lum: 0.5, ..Default::default() });
    // Two materials with one name must not become one.
    s.materials.push(Material { name: "Red Paint".into(), diff_col: [0.1, 0.1, 0.9], ..Default::default() });
    let mut m = prims::cube(Vec3::ZERO, Vec3::ONE, [2, 1, 1], 0.0, 1);
    for (k, p) in m.polys.iter_mut().enumerate() {
        p.mat = (k % 3) as u16;
        p.subd = k % 4 == 1;
        let l: Vec<Vec2> = p.v.iter().enumerate().map(|(i, v)| Vec2::new(*v as f32 * 0.03, (k * 7 + i) as f32 * 0.01)).collect();
        if k != 2 {
            p.set_uvs(&l);
        }
    }
    let part = m.part_id("Door");
    m.polys[0].part = part;
    m.polys[3].tag = 1;
    m.polys[4].tag = 3;
    m.sets = vec![
        SelSet { name: "Front".into(), mode: 2, v: vec![], bit: 0 },
        SelSet { name: "Both".into(), mode: 2, v: vec![], bit: 1 },
        SelSet { name: "Corners".into(), mode: 0, v: vec![0, 3, 5], bit: 0 },
        SelSet { name: "Rim".into(), mode: 1, v: vec![0, 1, 1, 3], bit: 0 },
    ];
    let e = ek(m.polys[1].v[0], m.polys[1].v[1]);
    m.crease.insert(e, 0.75);
    m.maps.push(VMap { name: "Soft".into(), val: (0..m.pos.len()).map(|i| i as f32 * 0.1).collect() });
    for (kind, closed) in [(Line::Curve, false), (Line::Bezier, true), (Line::BSpline, true)] {
        crate::curve::add(&mut m, &[Vec3::X, Vec3::Y, Vec3::Z, Vec3::ONE], kind, closed);
    }
    let id = s.items[0].id;
    let n = m.pos.len();
    m.maps[0].val.resize(n, 0.0);
    s.set_mesh(id, m);
    let i = s.get_mut(id).unwrap();
    (i.name, i.pos, i.rot, i.scl, i.level) = ("Böx".into(), Vec3::new(1.0, 2.0, -3.0), Vec3::new(10.0, 200.0, -45.0), Vec3::new(1.0, 2.0, 0.5), 3);
    i.keys = vec![
        Track { chan: 0, keys: vec![Key { t: 0.0, v: 1.0, ease: 0 }, Key { t: 24.0, v: 3.0, ease: 1 }, Key { t: 48.0, v: -1.0, ease: 2 }, Key { t: 60.0, v: 0.0, ease: 0 }] },
        Track { chan: 4, keys: vec![Key { t: 10.0, v: 200.0, ease: 0 }, Key { t: 30.0, v: -90.0, ease: 0 }] },
        Track { chan: 8, keys: vec![Key { t: 0.0, v: 0.5, ease: 1 }, Key { t: 12.0, v: 2.0, ease: 1 }] },
    ];
    let g = s.add("Holder", What::Group);
    s.get_mut(g).unwrap().pos = Vec3::Y;
    s.get_mut(id).unwrap().parent = Some(g);
    let k = s.add("Copy", What::Instance(id));
    s.get_mut(k).unwrap().pos = Vec3::new(4.0, 0.0, 0.0);
    s.get_mut(k).unwrap().visible = false;
    let p = s.add("Lamp", What::Light(Light { point: true, color: [1.0, 0.5, 0.25], power: 7.0, soft: 0.0 }));
    s.get_mut(p).unwrap().keys = vec![Track { chan: 10, keys: vec![Key { t: 0.0, v: 7.0, ease: 0 }, Key { t: 20.0, v: 1.0, ease: 0 }] }];
    let c = s.add("Second Camera", What::Camera(Camera { focal: 0.085, film: [0.03, 0.02], focus: 2.5, fstop: 1.8, dof: true }));
    s.cam = Some(c);
    s.env = Env { gradient: true, zenith: [0.1, 0.2, 0.9], power: 1.5, visible: false, sky_exp: 2.0, ..Env::default() };
    s.render = RenderSet { w: 640, h: 360, samples: 64, bounces: 2, indirect: false };
    s.time = Time { start: 0.0, end: 90.0, fps: 30.0, now: 0.0, span: Some((10.0, 50.0)) };
    let mut px = Picture::plain("Tiles / 1", 8, [200, 100, 50]);
    std::sync::Arc::make_mut(&mut px.px)[0] = 9;
    s.images.push(px);
    s.settle();
    let g = s.group_of(1).unwrap();
    for (kind, fx) in [
        (Kind::Image { pic: Some(0), low: 0.1, high: 0.9, alpha: 1 }, "specAmount"),
        (Kind::Constant { value: 0.25, color: [0.1, 0.2, 0.3] }, "diffColor"),
        (Kind::Gradient { input: 1, keys: vec![shade::Key { at: 0.0, color: [0.0, 0.5, 1.0], value: 0.25 }, shade::Key { at: 0.5, color: [1.0, 0.5, 0.0], value: 1.0 }, shade::Key { at: 1.0, color: [0.0; 3], value: 0.0 }] }, "diffAmount"),
    ] {
        let l = s.add_layer(kind, g, None);
        let l = s.layer_mut(l).unwrap();
        (l.effect, l.opacity, l.blend, l.invert, l.on) = (fx.into(), 0.5, 6, true, fx != "diffAmount");
    }
    for (n, pat) in Pat::ALL.into_iter().enumerate() {
        let mut p = Pattern::new(pat);
        (p.form, p.val, p.col[1], p.bias) = (pat.words().forms.len().saturating_sub(1) as u8, [0.9, 0.2], [0.3, 0.6, 0.9], 0.4);
        let l = s.add_layer(Kind::Pattern(p), g, None);
        let l = s.layer_mut(l).unwrap();
        l.name = format!("Pattern {n}");
        l.place = shade::Place { proj: (n % 6) as u8, axis: (n % 3) as u8, pos: Vec3::new(0.5, 0.0, 1.0), rot: Vec3::new(0.0, 30.0, 0.0), size: Vec3::new(2.0, 1.0, 0.5), world: n % 2 > 0, wrap: [2.0, 3.0], tile: [1, 2], turn: 15.0 };
    }
    for by in [By::Part(part), By::Set("Front".into()), By::All] {
        let b = s.add_layer(Kind::Group { by, item: Some(id) }, RENDER, None);
        s.add_layer(Kind::Constant { value: 1.0, color: [0.5; 3] }, b, None);
    }
    s
}
fn near(a: f32, b: f32, what: &str) {
    assert!((a - b).abs() <= 1e-4 * (1.0 + a.abs()), "{what}: {a} and {b}");
}
fn close(a: Vec3, b: Vec3, what: &str) {
    (0..3).for_each(|i| near(a[i], b[i], what));
}
/// Compares what a standard LXO file can hold.
fn same(a: &Scene, b: &Scene) {
    let find = |n: &str| b.items.iter().find(|i| i.name == n).unwrap_or_else(|| panic!("{n} is missing"));
    assert_eq!(a.items.len(), b.items.len());
    for i in &a.items {
        let k = find(&i.name);
        assert_eq!(std::mem::discriminant(&i.what), std::mem::discriminant(&k.what), "{}", i.name);
        close(i.pos, k.pos, "place");
        close(i.rot, k.rot, "turn");
        close(i.scl, k.scl, "size");
        assert_eq!(i.visible, k.visible);
        let up = |s: &Scene, i: &Item| i.parent.and_then(|p| s.get(p)).map(|p| p.name.clone());
        assert_eq!(up(a, i), up(b, k));
        assert_eq!(i.keys.len(), k.keys.len(), "{}", i.name);
        for (x, y) in i.keys.iter().zip(&k.keys) {
            assert_eq!((x.chan, x.keys.len()), (y.chan, y.keys.len()));
            for (p, q) in x.keys.iter().zip(&y.keys) {
                near(p.t, q.t, "frame");
                near(p.v, q.v, "key");
                // The last key has no way to go, so its kind says nothing.
                assert!(p.ease == q.ease || p.t == x.keys.last().unwrap().t, "{} {}", p.ease, q.ease);
            }
        }
        match (&i.what, &k.what) {
            (What::Mesh(m), What::Mesh(n)) => mesh_same(a, m, b, n),
            (What::Camera(x), What::Camera(y)) => assert_eq!(x, y),
            (What::Light(x), What::Light(y)) => {
                assert_eq!((x.point, x.color, x.power), (y.point, y.color, y.power));
                if !x.point {
                    near(x.soft, y.soft, "spread");
                }
            }
            (What::Instance(x), What::Instance(y)) => assert_eq!(a.get(*x).unwrap().name, b.get(*y).unwrap().name),
            _ => {}
        }
    }
    assert_eq!(a.main_cam().map(|c| &a.get(c).unwrap().name), b.main_cam().map(|c| &b.get(c).unwrap().name));
    assert_eq!(a.env, b.env);
    assert_eq!((a.render.w, a.render.h, a.render.bounces, a.render.indirect), (b.render.w, b.render.h, b.render.bounces, b.render.indirect));
    assert_eq!(a.time, b.time);
    branch(a, RENDER, b, RENDER);
    assert_eq!(a.kids(ENV).count(), b.kids(ENV).count());
}
fn mesh_same(s: &Scene, a: &Mesh, t: &Scene, b: &Mesh) {
    assert_eq!(a.pos, b.pos);
    // Smoothed polygons are stored before the others.
    let mut l: Vec<&Poly> = a.polys.iter().collect();
    l.sort_by_key(|p| !p.subd);
    assert_eq!(l.len(), b.polys.len());
    let sets = |m: &Mesh, p: &Poly| {
        let mut l: Vec<String> = m.sets.iter().filter(|s| s.mode == 2 && p.tag >> s.bit & 1 > 0).map(|s| s.name.clone()).collect();
        l.sort();
        l
    };
    for (p, q) in l.into_iter().zip(&b.polys) {
        assert_eq!((&p.v, p.subd, p.uvs()), (&q.v, q.subd, q.uvs()));
        assert_eq!(a.part_name(p.part), b.part_name(q.part));
        assert_eq!(sets(a, p), sets(b, q));
        let (m, n) = (&s.materials[p.mat as usize], &t.materials[q.mat as usize]);
        assert_eq!((m.diff_col, p.mat == 0), (n.diff_col, q.mat == 0));
    }
    assert_eq!(a.crease, b.crease);
    assert_eq!(a.curves, b.curves);
    assert_eq!(a.maps.len(), b.maps.len());
    a.maps.iter().zip(&b.maps).for_each(|(x, y)| assert_eq!((&x.name, &x.val), (&y.name, &y.val)));
    for k in a.sets.iter().filter(|k| k.mode < 2) {
        assert!(b.sets.iter().any(|q| q.name == k.name && q.mode == k.mode && q.v == k.v), "{k:?}");
    }
}
fn branch(a: &Scene, x: u32, b: &Scene, y: u32) {
    let (l, k): (Vec<_>, Vec<_>) = (a.kids(x).collect(), b.kids(y).collect());
    // Materials are told apart by name in the file, so a doubled name comes back with a number.
    let plain = |n: String| (2..9).fold(n, |n, k| n.replace(&format!(" ({k})"), ""));
    assert_eq!(l.iter().map(|l| plain(a.layer_name(l))).collect::<Vec<_>>(), k.iter().map(|l| plain(b.layer_name(l))).collect::<Vec<_>>());
    for (l, k) in l.into_iter().zip(k) {
        assert_eq!((l.on, l.opacity, l.blend, l.invert, &l.effect), (k.on, k.opacity, k.blend, k.invert, &k.effect), "{}", l.name);
        match (&l.kind, &k.kind) {
            (Kind::Group { by: x, item: i }, Kind::Group { by: y, item: j }) => {
                assert_eq!(std::mem::discriminant(x), std::mem::discriminant(y), "{x:?} {y:?}");
                assert_eq!(i.map(|i| &a.get(i).unwrap().name), j.map(|i| &b.get(i).unwrap().name));
            }
            (Kind::Material { of: x, own: o }, Kind::Material { of: y, own: p }) => {
                let (m, n) = (x.map(|k| &a.materials[k as usize]).unwrap_or(o), y.map(|k| &b.materials[k as usize]).unwrap_or(p));
                near(m.smooth, n.smooth, "angle");
                assert_eq!(Material { name: "".into(), smooth: 0.0, ..m.clone() }, Material { name: "".into(), smooth: 0.0, ..n.clone() });
            }
            (Kind::Image { pic: x, low: a0, high: a1, alpha: a2 }, Kind::Image { pic: y, low: b0, high: b1, alpha: b2 }) => {
                assert_eq!((a0, a1, a2), (b0, b1, b2));
                assert_eq!(x.map(|x| &a.images[x]), y.map(|y| &b.images[y]));
            }
            (Kind::Gradient { input: i, keys: p }, Kind::Gradient { input: j, keys: q }) => {
                assert_eq!((i, p.len()), (j, q.len()));
                for (p, q) in p.iter().zip(q) {
                    near(p.at, q.at, "key");
                    near(p.value, q.value, "value");
                    close(p.color.into(), q.color.into(), "colour");
                }
            }
            (Kind::Pattern(p), Kind::Pattern(q)) => {
                assert_eq!((p.pat, p.form, p.val, p.col, p.alpha, p.bias, p.gain), (q.pat, q.form, q.val, q.col, q.alpha, q.bias, q.gain));
                assert_eq!(p.more, q.more, "{:?}", p.pat);
            }
            (x, y) => assert_eq!(x, y),
        }
        let (p, q) = (&l.place, &k.place);
        if !matches!(l.kind, Kind::Group { .. } | Kind::Material { .. } | Kind::Shader(_) | Kind::Output(_)) {
            assert_eq!((p.proj, p.axis, p.world, p.wrap, p.tile), (q.proj, q.axis, q.world, q.wrap, q.tile));
            close(p.pos, q.pos, "texture place");
            close(p.rot, q.rot, "texture turn");
            close(p.size, q.size, "texture size");
            near(p.turn, q.turn, "texture angle");
        }
        branch(a, l.id, b, k.id);
    }
}

#[test]
fn lxo_keeps_the_whole_scene() {
    let d = folder("lxo");
    let p = d.join("Full.lxo");
    let mut s = full();
    // What the format has no place for comes back as well.
    let id = s.items[0].id;
    s.get_mut(id).unwrap().notes = "Remember the door".into();
    let j = s.add("Bone", What::Joint);
    s.poses.push(Pose { name: "Rest".into(), items: vec![(j, [0.0; 9])] });
    io::save(&p, &s).unwrap();
    let (t, note) = io::open(&p).unwrap();
    assert_eq!(note, "");
    assert_eq!(serde_json::to_string(&s).unwrap(), serde_json::to_string(&t).unwrap());
    assert!(!io::foreign(&p));
    // Somebody else changed the file: then what stands in the usual chunks counts.
    let mut b = std::fs::read(&p).unwrap();
    let at = b.windows(4).position(|w| w == b"PNTS").unwrap() + 8;
    b[at..at + 4].copy_from_slice(&9.5f32.to_be_bytes());
    std::fs::write(&p, &b).unwrap();
    assert!(io::foreign(&p));
    let (t, _) = io::open(&p).unwrap();
    assert_eq!(t.items[0].mesh().unwrap().pos[0].x, 9.5);
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn lxo_is_complete_without_our_own_part() {
    let d = folder("lxoplain");
    let p = d.join("Plain.lxo");
    let s = full();
    io::save(&p, &s).unwrap();
    let b = std::fs::read(&p).unwrap();
    let (t, note) = io::read_lxo(&b, Some(&d)).unwrap();
    assert_eq!(note, "");
    same(&s, &t);
    // The folder goes somewhere else together with its pictures.
    let e = folder("lxomoved");
    std::fs::rename(d.join("Plain Images"), e.join("Plain Images")).unwrap();
    let (t, note) = io::read_lxo(&b, Some(&e)).unwrap();
    assert_eq!((note.as_str(), t.images.len()), ("", 1));
    // And once more round.
    let c = lxo::bytes(&t, Some(&e.join("Plain Images"))).unwrap();
    let c = io::read_lxo(&c, Some(&e)).unwrap().0;
    same(&t, &c);
    std::fs::remove_dir_all(d).unwrap();
    std::fs::remove_dir_all(e).unwrap();
}
/// Every chunk fits into the one around it, and the numbers in the file stay in range.
#[test]
fn lxo_is_well_formed() {
    let b = lxo::bytes(&full(), None).unwrap();
    let u32_at = |b: &[u8], i: usize| u32::from_be_bytes(b[i..i + 4].try_into().unwrap()) as usize;
    assert_eq!((&b[..4], u32_at(&b, 4), &b[8..12]), (&b"FORM"[..], b.len() - 8, &b"LXOB"[..]));
    let (mut i, mut order) = (12, vec![]);
    while i < b.len() {
        let (id, n) = (String::from_utf8(b[i..i + 4].to_vec()).unwrap(), u32_at(&b, i + 4));
        assert!(i + 8 + n <= b.len(), "{id} is too long");
        if matches!(id.as_str(), "ITEM" | "ACTN" | "ENVL") {
            let c = &b[i + 8..i + 8 + n];
            let text = |mut k: usize| {
                while c[k] != 0 {
                    k += 1;
                }
                (k + 2) & !1
            };
            let mut k = if id == "ENVL" { 6 } else { text(text(0)) + 4 };
            while k < n {
                assert!(c[k..k + 4].iter().all(|c| c.is_ascii_uppercase() || *c == b' '), "{id} {:?}", &c[k..k + 4]);
                let m = u16::from_be_bytes([c[k + 4], c[k + 5]]) as usize;
                k += 6 + m + (m & 1);
            }
            assert_eq!(k, n, "{id}");
        }
        if order.last() != Some(&id) {
            order.push(id);
        }
        i += 8 + n + (n & 1);
    }
    assert_eq!(i, b.len());
    assert_eq!(order[..6], ["VRSN", "ENCO", "TAGS", "CHNM", "LAYR", "PNTS"]);
    assert_eq!(order[order.len() - 5..], ["ITEM", "ENVL", "ACTN", "AANI", "ODOC"]);
    // Names of companies or people have no place in there.
    let t = String::from_utf8_lossy(&b).to_lowercase();
    assert!(t.contains("odocraft") && !t.contains(concat!("foun", "dry")) && !t.contains(concat!("luxo", "logy")));
}
/// A file that stops inside its last chunk says so, instead of loading as complete.
#[test]
fn a_cut_short_lxo_says_so() {
    let d = folder("lxocut");
    let p = d.join("Cut.lxo");
    io::save(&p, &full()).unwrap();
    let b = std::fs::read(&p).unwrap();
    assert_eq!(io::read_lxo(&b, Some(&d)).unwrap().1, "");
    let (_, note) = io::read_lxo(&b[..b.len() - 10], Some(&d)).unwrap();
    assert!(note.contains("cut short"), "{note}");
    std::fs::remove_dir_all(d).unwrap();
}
/// One IFF chunk: its name, its length, its data, and a pad byte when the data is odd in length.
fn iff_chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = id.to_vec();
    v.extend((body.len() as u32).to_be_bytes());
    v.extend(body);
    if body.len() % 2 == 1 {
        v.push(0);
    }
    v
}
/// A UV entry that names a point the polygon does not have is left out.
#[test]
fn lxo_uv_entry_outside_the_polygon_is_dropped() {
    let mut layer = vec![0u8; 20];
    layer.extend(2.0f32.to_be_bytes());
    layer.extend([0u8; 44]);
    let mut pts: Vec<u8> = vec![];
    for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        pts.extend(p.iter().flat_map(|x| x.to_be_bytes()));
    }
    let mut face = b"FACE".to_vec();
    face.extend([0u8, 3, 0, 0, 0, 1, 0, 2]);
    // Point 7 is not in the triangle, which is polygon 0.
    let mut uv = b"TXUV".to_vec();
    uv.extend([0u8, 2, b'm', 0]);
    uv.extend([0u8, 7, 0, 0]);
    uv.extend(1.0f32.to_be_bytes());
    uv.extend(0.5f32.to_be_bytes());
    let mut b = b"FORM".to_vec();
    b.extend([0u8; 4]);
    b.extend(b"LXOB");
    for c in [iff_chunk(b"LAYR", &layer), iff_chunk(b"PNTS", &pts), iff_chunk(b"POLS", &face), iff_chunk(b"VMAD", &uv)] {
        b.extend(c);
    }
    let n = (b.len() - 8) as u32;
    b[4..8].copy_from_slice(&n.to_be_bytes());
    let (s, _) = io::read_lxo(&b, None).unwrap();
    let m = s.items.iter().find_map(|i| i.mesh()).unwrap();
    assert_eq!(m.polys.len(), 1);
    assert!(m.polys[0].uv.is_empty());
}
/// The flat view skips a corner whose point is not there, instead of reading past the list.
#[test]
fn flat_view_skips_a_corner_that_is_not_there() {
    let mut m = Mesh { pos: vec![Vec3::ZERO; 3], ..Default::default() };
    m.polys.push(Poly { v: vec![0, 1, 2], uv: vec![(0, Vec2::ZERO), (7, Vec2::ZERO)], ..Default::default() });
    m.sel_v = vec![0];
    assert_eq!(crate::flat::corners(&m, Mode::Vert), vec![(0, 0)]);
}
/// A time range that ends before it starts is repaired on opening, so frame steps do not panic.
#[test]
fn a_backward_time_range_is_repaired_on_open() {
    let d = folder("timerange");
    let p = d.join("Early.ocraft");
    let mut s = Scene::start();
    s.time = Time { start: 10.0, end: 0.0, ..Time::default() };
    io::save_scene(&p, &s).unwrap();
    let mut a = App::new(Default::default(), None);
    a.open_path(p.clone(), false);
    assert!(a.scene.time.start < a.scene.time.end);
    a.menu_do("frame 1");
    a.menu_do("frame -5");
    std::fs::remove_dir_all(d).unwrap();
}
/// A range or a shown part shorter than a frame leaves no room to drag, which must not panic.
#[test]
fn the_time_bar_survives_short_ranges() {
    use crate::deck::{Grab, pulled};
    let time = |end, span| Time { end, span, ..Time::default() };
    for t in [time(0.5, None), time(150.0, Some((0.0, 0.2))), time(150.0, Some((149.9, 150.0)))] {
        let (a, b) = t.view();
        for g in [Grab::Left, Grab::Right, Grab::Both(0.0, a, b)] {
            for f in [-10.0, 0.0, 75.0, 500.0] {
                let (x, y) = pulled(g, f, &t);
                assert!(x >= t.start && y <= t.end, "{f} gives {x} to {y}");
            }
        }
    }
    let t = time(150.0, Some((10.0, 50.0)));
    assert_eq!(pulled(Grab::Left, 60.0, &t), (49.0, 50.0));
    assert_eq!(pulled(Grab::Right, 5.0, &t), (10.0, 11.0));
    assert_eq!(pulled(Grab::Both(20.0, 10.0, 50.0), 500.0, &t), (110.0, 150.0));
}
/// Item numbers at the very end of what fits leave room for new items.
#[test]
fn huge_item_numbers_leave_room_for_more() {
    for (id, next) in [(2, u32::MAX), (u32::MAX, 3), (u32::MAX, u32::MAX)] {
        let mut s = Scene::empty();
        s.add("A", What::Group);
        s.add("B", What::Group);
        (s.items[1].id, s.next) = (id, next);
        let mut s = io::sound(s);
        s.add("C", What::Group);
        s.add("D", What::Group);
        let ids: std::collections::HashSet<u32> = s.items.iter().map(|i| i.id).collect();
        assert_eq!(ids.len(), 4, "{id} {next}");
    }
}
/// Whole files of other programs are not called cut short.
#[test]
fn whole_samples_are_not_called_cut_short() {
    for f in crate::tests::samples(&["lxo", "lxl", "lxp"]) {
        let Ok((_, note)) = io::read_lxo(&std::fs::read(&f).unwrap(), None) else { continue };
        assert!(!note.contains("cut short"), "{}", f.display());
    }
}
/// Item numbers are not handed out twice, whether the file's next number is stale or repeated.
#[test]
fn a_stale_item_number_is_not_handed_out_twice() {
    let d = folder("nextid");
    let p = d.join("Ids.ocraft");
    let mut s = Scene::empty();
    s.add("A", What::Group);
    s.add("B", What::Group);
    s.next = 1;
    io::save_scene(&p, &s).unwrap();
    let (mut t, _) = io::open(&p).unwrap();
    assert_eq!(t.add("C", What::Group), 3);
    // A number used twice: the later item gets a new one.
    s.items[1].id = 1;
    s.next = 2;
    io::save_scene(&p, &s).unwrap();
    let (t, _) = io::open(&p).unwrap();
    let mut ids: Vec<u32> = t.items.iter().map(|i| i.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!((ids.len(), t.items.len()), (2, 2));
    std::fs::remove_dir_all(d).unwrap();
}
/// Sample scenes of other programs go out and come back with the same content.
#[test]
fn lxo_samples_survive_saving() {
    // Only those in folders called "samples"; the others may hold things that are not written yet.
    for f in crate::tests::samples(&["lxo"]).into_iter().filter(|f| f.parent().is_some_and(|d| d.ends_with("samples"))) {
        let b = std::fs::read(&f).unwrap();
        assert!(io::own_scene(&b).is_none());
        let (s, _) = io::read_lxo(&b, None).unwrap();
        let (t, _) = io::read_lxo(&lxo::bytes(&s, None).unwrap(), None).unwrap();
        assert_eq!(s.items.len(), t.items.len());
        for (a, b) in s.items.iter().zip(&t.items) {
            let n = |i: &Item| i.mesh().map(|m| (m.pos.len(), m.polys.len(), m.curves.len(), m.parts.len()));
            assert_eq!(n(a), n(b), "{f:?} {}", a.name);
        }
        same_places(&s, &t);
    }
}
fn same_places(a: &Scene, b: &Scene) {
    for (x, y) in a.items.iter().zip(&b.items) {
        close(x.pos, y.pos, "place");
        close(x.rot, y.rot, "turn");
        close(x.scl, y.scl, "size");
    }
}
/// A number that is not finite is refused when saving, and never comes in from a text file.
#[test]
fn non_finite_numbers_stay_out_of_files() {
    let d = folder("nonfinite");
    let p = d.join("Kept.ocraft");
    let mut s = full();
    io::save_scene(&p, &s).unwrap();
    let id = s.items[0].id;
    let mut m = (**s.get(id).unwrap().mesh().unwrap()).clone();
    m.pos[0].x = f32::INFINITY;
    s.set_mesh(id, m);
    assert!(io::save_scene(&p, &s).is_err());
    assert!(lxo::bytes(&s, None).is_err());
    // The file from before is still there and opens.
    assert!(io::open(&p).is_ok());
    // An OBJ file with a number too large for the format, and a material with a colour that is not a number.
    let (t, note) = io::read_obj("v 1e39 0 0\nv 0 1 0\nv 0 0 1\nf 1 2 3\n", "Tri", None).unwrap();
    assert!(!note.is_empty());
    assert!(t.items.iter().filter_map(|i| i.mesh()).all(|m| m.pos.iter().all(|v| v.is_finite())));
    assert!(io::save_scene(&d.join("Tri.ocraft"), &t).is_ok());
    std::fs::write(d.join("Paint.mtl"), "newmtl Red\nKd nan 0.5 0.5\n").unwrap();
    let (t, note) = io::read_obj("mtllib Paint.mtl\nusemtl Red\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n", "Tri", Some(&d)).unwrap();
    assert!(!note.is_empty());
    assert!(t.materials.iter().all(|m| m.diff_col.iter().all(|c| c.is_finite())));
    // The same in an LXO file: the first number of the points is changed into not-a-number.
    let l = d.join("Plain.lxo");
    io::save(&l, &full()).unwrap();
    let mut b = std::fs::read(&l).unwrap();
    let at = b.windows(4).position(|w| w == b"PNTS").unwrap() + 8;
    b[at..at + 4].copy_from_slice(&f32::NAN.to_be_bytes());
    std::fs::write(&l, &b).unwrap();
    let (t, note) = io::open(&l).unwrap();
    assert!(note.contains("not finite"), "{note}");
    assert!(t.items.iter().filter_map(|i| i.mesh()).all(|m| m.pos.iter().all(|v| v.is_finite())));
    std::fs::remove_dir_all(d).unwrap();
}
/// Saving over a file of another program leaves that file beside the new one.
#[test]
fn saving_over_a_foreign_file_keeps_it() {
    let d = folder("lxokeep");
    let p = d.join("Theirs.lxo");
    let s = full();
    let b = lxo::bytes(&s, None).unwrap();
    // Without our own chunk it is as good as a file of another program.
    let at = b.windows(4).rposition(|w| w == b"ODOC").unwrap();
    std::fs::write(&p, &b[..at]).unwrap();
    let mut a = App::new(Default::default(), None);
    a.open_path(p.clone(), false);
    assert_eq!(a.path.as_ref(), Some(&p));
    assert!(a.save(false), "{}", a.note.0);
    let kept = d.join("Theirs (original).lxo");
    assert_eq!(std::fs::read(&kept).unwrap(), &b[..at]);
    assert!(a.note.0.contains("Theirs (original).lxo"), "{}", a.note.0);
    // The second time it is ours.
    a.scene.items[0].pos.x = 5.0;
    assert!(a.save(false));
    assert_eq!(std::fs::read_dir(&d).unwrap().flatten().filter(|f| f.path().is_file()).count(), 2);
    a.open_path(p, false);
    assert_eq!(a.scene.items[0].pos.x, 5.0);
    std::fs::remove_dir_all(d).unwrap();
}
