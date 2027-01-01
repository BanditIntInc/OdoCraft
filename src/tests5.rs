//! The shader tree: what the layers say, how they are kept, and how the Shading tab is used.
use crate::app::*;
use crate::mesh::Mode;
use crate::play::{Play, ctrl};
use crate::scene::*;
use crate::shade::*;
use crate::tools::Kind as Tool;
use crate::view::Pick;
use eframe::egui::{Key as K, Modifiers};
use glam::{Mat4, Vec2, Vec3};
use std::sync::atomic::Ordering::Relaxed;

const NONE: Modifiers = Modifiers::NONE;
fn near(a: Vec3, b: [f32; 3]) -> bool {
    a.distance(Vec3::from(b)) < 2e-3
}
fn spot(p: Vec3) -> Spot {
    Spot { world: p, local: p, n: Vec3::Y, up: 1.0, uv: Vec2::new(p.x, p.y), cos: 1.0, dist: 1.0 }
}
fn cube() -> App {
    let mut a = App::new(Default::default(), None);
    a.run(Cmd::Unit(Tool::Cube));
    a.run(Cmd::Drop);
    a
}
/// What one polygon of the active mesh looks like at a place.
fn seen(s: &Scene, poly: usize, p: Vec3) -> Surf {
    let id = s.active().unwrap();
    let mut b = Book::new(s);
    let r = b.find(id, s.mesh().unwrap(), poly) as usize;
    b.recipes[r].at(&spot(p), &s.images)
}
fn flat(value: f32, color: [f32; 3]) -> Kind {
    Kind::Constant { value, color }
}
fn put(s: &mut Scene, kind: Kind, up: u32, above: Option<u32>, effect: &str) -> u32 {
    let id = s.add_layer(kind, up, above);
    s.layer_mut(id).unwrap().effect = effect.into();
    id
}

#[test]
fn new_scene_has_the_usual_layers() {
    let s = Scene::start();
    let l: Vec<String> = s.kids(RENDER).rev().map(|l| s.layer_name(l)).collect();
    assert_eq!(l, ["Alpha Output", "Final Color Output", "Base Shader", "Base Material"], "the four of a new scene, from top to bottom");
    let e: Vec<&str> = s.kids(RENDER).rev().map(|l| effect_name(&l.effect)).collect();
    assert_eq!(e, ["Alpha", "Final Color", "Full Shading", "(all)"]);
    assert_eq!(s.kids(ENV).count(), 1);
    // Settling again changes nothing.
    let mut t = s.clone();
    t.settle();
    assert_eq!(t.layers, s.layers);
}

#[test]
fn upper_layers_win() {
    let mut s = cube().scene;
    let base = s.kids(RENDER).next().unwrap().id;
    let p = Vec3::ZERO;
    assert!(near(seen(&s, 0, p).v3(DC), [1.0; 3]));
    let a = put(&mut s, flat(0.2, [1.0, 0.0, 0.0]), RENDER, Some(base), "diffColor");
    let b = put(&mut s, flat(0.2, [0.0, 0.0, 1.0]), RENDER, Some(a), "diffColor");
    assert!(near(seen(&s, 0, p).v3(DC), [0.0, 0.0, 1.0]));
    s.layer_mut(b).unwrap().opacity = 0.25;
    assert!(near(seen(&s, 0, p).v3(DC), [0.75, 0.0, 0.25]), "a quarter of the upper one");
    s.layer_mut(b).unwrap().on = false;
    assert!(near(seen(&s, 0, p).v3(DC), [1.0, 0.0, 0.0]), "switched off");
    // Order counts: the other way round red hides blue.
    s.layer_mut(b).unwrap().on = true;
    s.layer_mut(b).unwrap().opacity = 1.0;
    assert!(s.move_layers(&[b], RENDER, Some((a, false))));
    assert!(near(seen(&s, 0, p).v3(DC), [1.0, 0.0, 0.0]));
    // A value goes to its own channel and leaves the rest alone.
    put(&mut s, flat(0.6, [0.5; 3]), RENDER, Some(a), "rough");
    let v = seen(&s, 0, p);
    assert!((v.0[RO] - 0.6).abs() < 1e-6 && near(v.v3(DC), [1.0, 0.0, 0.0]));
}

#[test]
fn blending() {
    let l = [
        (0, 0.4, 0.5, 0.5), (1, 0.4, 0.5, 0.9), (2, 0.5, 0.2, 0.3), (3, 0.2, 0.5, 0.3), (5, 0.4, 0.5, 0.8), (6, 0.4, 0.5, 0.2), (7, 0.4, 0.5, 0.7), (8, 0.25, 0.5, 0.25), (8, 0.75, 0.5, 0.75), (9, 0.3, 0.5, 0.3),
        (10, 0.5, 0.25, 0.25), (11, 0.4, 0.5, 0.4), (12, 0.4, 0.5, 0.5), (13, 0.25, 0.5, 0.5), (14, 0.75, 0.5, 0.5),
    ];
    for (m, b, t, want) in l {
        assert!((blend(m, b, t) - want).abs() < 1e-5, "{}: {b} below {t} gives {}", BLENDS[m as usize], blend(m, b, t));
    }
    for m in 0..15 {
        for b in [0.0, 0.3, 1.0, 7.0] {
            for t in [0.0, 0.5, 1.0] {
                assert!(blend(m, b, t).is_finite(), "{} {b} {t}", BLENDS[m as usize]);
            }
        }
    }
    let mut s = cube().scene;
    s.materials[0].diff_col = [0.5, 0.5, 0.5];
    let base = s.kids(RENDER).next().unwrap().id;
    let a = put(&mut s, flat(1.0, [0.5, 1.0, 0.0]), RENDER, Some(base), "diffColor");
    s.layer_mut(a).unwrap().blend = 6;
    assert!(near(seen(&s, 0, Vec3::ZERO).v3(DC), [0.25, 0.5, 0.0]));
    s.layer_mut(a).unwrap().invert = true;
    assert!(near(seen(&s, 0, Vec3::ZERO).v3(DC), [0.25, 0.0, 0.5]), "inverted before it is blended");
}

#[test]
fn groups_and_masks() {
    let mut a = cube();
    a.mode = Mode::Poly;
    a.pick(&[Pick::Poly(2)], true);
    a.set_material("Paint");
    let s = &mut a.scene;
    s.materials[1].diff_col = [0.0, 1.0, 0.0];
    let o = Vec3::ZERO;
    assert!(near(seen(s, 2, o).v3(DC), [0.0, 1.0, 0.0]));
    assert!(near(seen(s, 0, o).v3(DC), [1.0; 3]), "only its own polygons");
    let g = s.group_of(1).unwrap();
    // Half a group lets half of what is below through.
    s.layer_mut(g).unwrap().opacity = 0.5;
    assert!(near(seen(s, 2, o).v3(DC), [0.5, 1.0, 0.5]));
    s.layer_mut(g).unwrap().opacity = 1.0;
    // A layer mask belongs to the layer right below it.
    let red = put(s, flat(1.0, [1.0, 0.0, 0.0]), g, None, "diffColor");
    let m = put(s, flat(0.25, [1.0; 3]), g, Some(red), "layerMask");
    assert!(near(seen(s, 2, o).v3(DC), [0.25, 0.75, 0.0]));
    s.layer_mut(red).unwrap().on = false;
    assert!(near(seen(s, 2, o).v3(DC), [0.0, 1.0, 0.0]), "with its layer gone the mask hides nothing else");
    s.layer_mut(red).unwrap().on = true;
    // As a group mask it dims the whole group.
    s.layer_mut(m).unwrap().effect = "groupMask".into();
    let v = seen(s, 2, o).v3(DC);
    assert!(near(v, [1.0, 0.75, 0.75]), "{v}");
    s.layer_mut(m).unwrap().on = false;
    // An inverted group is for all other polygons.
    s.layer_mut(g).unwrap().invert = true;
    assert!(near(seen(s, 2, o).v3(DC), [1.0; 3]) && near(seen(s, 0, o).v3(DC), [1.0, 0.0, 0.0]));
    s.layer_mut(g).unwrap().invert = false;
    // Only on another item: nothing here.
    let other = s.add("Other", What::Group);
    if let Kind::Group { item, .. } = &mut s.layer_mut(g).unwrap().kind {
        *item = Some(other);
    }
    assert!(near(seen(s, 2, o).v3(DC), [1.0; 3]));
    // In the library nothing counts.
    if let Kind::Group { item, .. } = &mut s.layer_mut(g).unwrap().kind {
        *item = None;
    }
    assert!(near(seen(s, 2, o).v3(DC), [1.0, 0.0, 0.0]));
    assert!(s.move_layers(&[g], LIBRARY, None));
    assert!(near(seen(s, 2, o).v3(DC), [1.0; 3]));
    assert!(!s.move_layers(&[g], red, None), "a group cannot go into itself");
}

#[test]
fn parts_and_sets() {
    let mut a = cube();
    let id = a.scene.active().unwrap();
    let mut m = (**a.scene.mesh().unwrap()).clone();
    m.polys[1].part = 7;
    m.sets.push(crate::mesh::SelSet { name: "Lid".into(), mode: 2, v: vec![], bit: 3 });
    m.polys[4].tag = 1 << 3;
    a.scene.set_mesh(id, m);
    let s = &mut a.scene;
    let base = s.kids(RENDER).next().unwrap().id;
    for (by, c) in [(By::Part(7), [1.0, 0.0, 0.0]), (By::Set("Lid".into()), [0.0, 0.0, 1.0])] {
        let g = s.add_layer(Kind::Group { by, item: None }, RENDER, Some(base));
        put(s, flat(1.0, c), g, None, "diffColor");
    }
    let o = Vec3::ZERO;
    assert!(near(seen(s, 1, o).v3(DC), [1.0, 0.0, 0.0]));
    assert!(near(seen(s, 4, o).v3(DC), [0.0, 0.0, 1.0]));
    assert!(near(seen(s, 0, o).v3(DC), [1.0; 3]));
}

#[test]
fn patterns_stay_between_their_sides() {
    for pat in Pat::ALL {
        let w = pat.words();
        for form in 0..w.forms.len().max(1) as u8 {
            let mut p = Pattern::new(pat);
            p.form = form;
            let (mut low, mut high) = (1.0f32, 0.0f32);
            for i in 0..6000 {
                let k = i as f32;
                let q = Vec3::new((k * 0.754_877).fract(), (k * 0.569_84).fract(), (k * 0.362).fract()) * 4.0 - 2.0;
                for q in [q, q.with_z(0.0)] {
                    let t = shape(&p, q);
                    assert!((0.0..=1.0).contains(&t), "{} {form} gives {t} at {q}", w.name);
                    (low, high) = (low.min(t), high.max(t));
                }
            }
            assert!(high - low > 0.3, "{} type {form} is nearly plain: {low} to {high}", w.name);
        }
    }
    // Bias and gain leave the ends alone.
    for (b, g) in [(0.5, 0.5), (0.2, 0.8), (0.9, 0.3)] {
        assert!(curve(0.0, b, g).abs() < 1e-4 && (curve(1.0, b, g) - 1.0).abs() < 1e-4);
        let l: Vec<f32> = (0..=50).map(|i| curve(i as f32 / 50.0, b, g)).collect();
        assert!(l.windows(2).all(|w| w[1] >= w[0] - 1e-5), "it never turns back");
    }
    assert!((curve(0.5, 0.3, 0.5) - 0.3).abs() < 1e-4, "bias says where the middle goes");
}

/// The sides of a block lie right between two squares; rounding must not mix the two colours.
#[test]
fn no_specks_between_squares() {
    let mut s = cube().scene;
    let base = s.kids(RENDER).next().unwrap().id;
    put(&mut s, Kind::Pattern(Pattern::new(Pat::Checker)), RENDER, Some(base), "diffColor");
    for n in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Y, Vec3::NEG_Z] {
        let (a, b) = n.any_orthonormal_pair();
        for (i, j) in [(0.25, 0.25), (-0.25, 0.25)] {
            let seen: Vec<Vec3> = [-2e-6f32, -6e-8, 0.0, 6e-8, 2e-6]
                .into_iter()
                .map(|e| {
                    let p = n * (0.5 + e) + a * i + b * j;
                    let id = s.active().unwrap();
                    let mut k = Book::new(&s);
                    let r = k.find(id, s.mesh().unwrap(), 0) as usize;
                    k.recipes[r].at(&Spot { n, ..spot(p) }, &s.images).v3(DC)
                })
                .collect();
            assert!(seen.iter().all(|c| *c == seen[0]), "{n}: {seen:?}");
        }
    }
}

#[test]
fn gradients_and_drivers() {
    let k = |at: f32, v: f32| Key { at, color: [v; 3], value: v };
    let l = [k(0.0, 0.0), k(1.0, 1.0), k(3.0, 0.0)];
    for (x, v) in [(-1.0, 0.0), (0.5, 0.5), (1.0, 1.0), (2.0, 0.5), (9.0, 0.0)] {
        assert!((ramp(&l, x).0 - v).abs() < 1e-6, "{x}");
    }
    let mut s = cube().scene;
    let base = s.kids(RENDER).next().unwrap().id;
    let d = put(&mut s, flat(0.25, [0.0; 3]), RENDER, Some(base), "driverA");
    put(&mut s, Kind::Gradient { input: 6, keys: vec![k(0.0, 0.0), k(1.0, 1.0)] }, RENDER, Some(d), "diffColor");
    assert!(near(seen(&s, 0, Vec3::ZERO).v3(DC), [0.25; 3]), "the gradient follows the driver below it");
}

#[test]
fn copies_stand_on_their_own() {
    let mut a = cube();
    a.set_material("One");
    let s = &mut a.scene;
    let g = s.group_of(1).unwrap();
    let n = s.layers.len();
    let c = s.copy_layer(g).unwrap();
    assert_eq!(s.layers.len(), n + 2);
    assert_eq!(s.kids(c).count(), 1);
    // The copy lies above; changing its material leaves the first one alone.
    let Kind::Material { of: None, own } = &mut s.layers.iter_mut().find(|l| l.up == c).unwrap().kind else { panic!("its own values") };
    own.diff_col = [0.0, 0.0, 1.0];
    assert!(near(seen(s, 0, Vec3::ZERO).v3(DC), [0.0, 0.0, 1.0]));
    s.remove_layers(&[c]);
    assert_eq!(s.layers.len(), n, "with everything inside");
    let want = s.materials[1].diff_col;
    assert!(near(seen(s, 0, Vec3::ZERO).v3(DC), want));
}

#[test]
fn old_files_get_their_layers() {
    let dir = std::env::temp_dir().join("odocraft-tree-test");
    let _ = std::fs::create_dir_all(&dir);
    let mut s = cube().scene;
    s.images.push(Picture::plain("Dots", 4, [255, 0, 0]));
    s.materials.push(Material { name: "Wall".into(), tex: Some(0), ..Default::default() });
    // The way scenes were saved before there was a tree.
    (s.layers, s.layered) = (vec![], 0);
    let p = dir.join("old.mcraft");
    crate::io::save_scene(&p, &s).unwrap();
    let mut t: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    let o = t["scene"].as_object_mut().unwrap();
    assert!(o.remove("layers").is_some() && o.remove("layered").is_some());
    std::fs::write(&p, t.to_string()).unwrap();
    let (r, _) = crate::io::open(&p).unwrap();
    assert_eq!(r.layers.len(), 8, "four usual ones, the surroundings, a group with a material and a picture: {:?}", r.layers.iter().map(|l| r.layer_name(l)).collect::<Vec<_>>());
    assert_eq!(r.tex_of(1), Some(0));
    assert!(r.materials.iter().all(|m| m.tex.is_none()));
    // Saving and opening keeps every layer.
    crate::io::save_scene(&p, &r).unwrap();
    let (mut q, _) = crate::io::open(&p).unwrap();
    assert_eq!(q.layers, r.layers);
    // A group that was thrown away stays away.
    let g = q.group_of(1).unwrap();
    q.remove_layers(&[g]);
    crate::io::save_scene(&p, &q).unwrap();
    assert_eq!(crate::io::open(&p).unwrap().0.group_of(1), None);
    // Damaged trees are repaired, not trusted.
    let mut d = r.clone();
    let l = d.layers.len();
    d.layers[l - 1].up = d.layers[l - 1].id;
    d.layers[l - 2].kind = Kind::Image { pic: Some(99), low: 0.0, high: 1.0, alpha: 0 };
    d.layers[0].opacity = f32::NAN;
    d.check_layers();
    assert_eq!(d.layers[l - 1].up, LIBRARY);
    assert!(matches!(d.layers[l - 2].kind, Kind::Image { pic: None, .. }));
    assert_eq!(d.layers[0].opacity, 1.0);
}

#[test]
fn render_budget_refuses_huge_outputs() {
    // The default two outputs at the largest size fit; fifty outputs at that size do not.
    assert!(crate::render::within_budget(8192, 8192, 2));
    assert!(!crate::render::within_budget(8192, 8192, 50));
}
/// Follows light for a few rounds and gives back the job when it is done.
fn job(s: &Scene) -> crate::render::Job {
    let eye = crate::render::Eye { at: Mat4::from_translation(Vec3::new(0.0, 0.0, 4.0)), cam: Camera::default(), wide: 0, apart: 0.0 };
    let j = crate::render::Job::start(s, eye, || {}).unwrap();
    let t = std::time::Instant::now();
    while !j.shared.finished.load(Relaxed) {
        assert!(t.elapsed().as_secs() < 60, "takes too long");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    j
}
/// A frame that is refused ends the series; the picture from before is not saved in its place.
#[test]
fn a_refused_frame_ends_the_series() {
    let mut a = cube();
    a.scene = small();
    a.job = Some(job(&a.scene));
    (a.scene.render.w, a.scene.render.h) = (8192, 8192);
    for _ in 0..50 {
        put(&mut a.scene, Kind::Output(Output::default()), RENDER, None, "shade.color");
    }
    let dir = std::env::temp_dir().join(format!("odocraft-series-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    a.start_seq(dir.clone());
    (0..3).for_each(|_| a.tick(0.1));
    let made = std::fs::read_dir(&dir).unwrap().count();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(made, 0, "no old picture is saved as a frame");
    assert!(a.seq.is_none());
    assert!(a.note.0.contains("too large"), "{}", a.note.0);
}
fn mid(j: &crate::render::Job, which: usize) -> [u8; 3] {
    let (p, w, h) = (j.picture(which), j.shared.w, j.shared.h);
    let i = (h / 2 * w + w / 2) * 4;
    [p[i], p[i + 1], p[i + 2]]
}
fn small() -> Scene {
    let mut s = cube().scene;
    (s.render.w, s.render.h, s.render.samples, s.render.bounces) = (48, 32, 24, 1);
    s
}

#[test]
fn finished_pictures_follow_the_tree() {
    let mut s = small();
    let base = s.kids(RENDER).next().unwrap().id;
    for (w, _, _) in OUTPUTS.iter().skip(2) {
        put(&mut s, Kind::Output(Output { gamma: 1.0, ..Default::default() }), RENDER, None, w);
    }
    put(&mut s, flat(0.5, [0.0, 0.25, 1.0]), RENDER, Some(base), "diffColor");
    let j = job(&s);
    let at = |j: &crate::render::Job, w: &str| mid(j, j.shared.outs.iter().position(|o| o.1 == w).unwrap());
    let c = at(&j, "shade.color");
    assert!(c[2] > 60 && c[0] < c[1] && c[1] < c[2], "blue: {c:?}");
    assert_eq!(at(&j, "shade.alpha"), [255; 3]);
    assert_eq!(at(&j, "mat.diffCol"), [0, 64, 255]);
    assert_eq!(at(&j, "geo.normal"), [128, 128, 255], "it faces the camera");
    let d = at(&j, "depth")[0] as f32 / 255.0 * 10.0;
    assert!((d - 3.5).abs() < 0.05, "the front is 3.5 m away: {d}");
    // The parts of the light add up to the whole.
    let part = |w: &str| at(&j, w)[2] as i32;
    let sum = part("shade.diffuse") + part("shade.specular");
    let lin = (crate::render::decode(c[2] as f32 / 255.0) * 255.0) as i32;
    assert!((sum - lin).abs() <= 4, "{sum} and {lin}");
    assert!((part("shade.diffDir") + part("shade.diffInd") - part("shade.diffuse")).abs() <= 2);
    // Corners of the picture show nothing.
    let i = j.shared.outs.iter().position(|o| o.1 == "shade.alpha").unwrap();
    assert_eq!(j.picture(i)[0], 0);

    // Stencil: cut out where the value is high.
    let mut t = s.clone();
    let cut = put(&mut t, flat(1.0, [1.0; 3]), RENDER, Some(base), "stencil");
    assert_eq!(at(&job(&t), "shade.alpha"), [0; 3]);
    t.layer_mut(cut).unwrap().invert = true;
    assert_eq!(at(&job(&t), "shade.alpha"), [255; 3]);
    // Half dissolved.
    t.layer_mut(cut).unwrap().on = false;
    put(&mut t, flat(0.5, [1.0; 3]), RENDER, Some(base), "dissolve");
    t.render.samples = 200;
    let a = at(&job(&t), "shade.alpha")[0];
    assert!((165..215).contains(&a), "two half walls behind each other hide three quarters: {a}");
}

#[test]
fn shader_layer() {
    let mut s = small();
    let id = s.kids(RENDER).find(|l| matches!(l.kind, Kind::Shader(_))).unwrap().id;
    let run = |s: &Scene, f: &dyn Fn(&mut Shader)| {
        let mut t = s.clone();
        if let Kind::Shader(x) = &mut t.layer_mut(id).unwrap().kind {
            f(x);
        }
        let j = job(&t);
        (mid(&j, 0), mid(&j, 1)[0])
    };
    let (usual, a) = run(&s, &|_| {});
    assert_eq!(a, 255);
    assert_eq!(run(&s, &|x| x.flags[2] = false).1, 0, "not seen by the camera");
    let dark = run(&s, &|x| (x.direct, x.indirect) = (0.0, 0.0)).0;
    assert!(dark[0] < 6 && usual[0] > 60, "no light at all: {dark:?}, usually {usual:?}");
    let fog = run(&s, &|x| (x.fog, x.fog_start, x.fog_end, x.fog_col) = (1, 0.0, 1.0, [1.0, 0.0, 0.0])).0;
    assert_eq!(fog, [255, 0, 0], "everything lies behind the fog");
    let c = run(&s, &|x| (x.alpha, x.alpha_val) = (1, 0.5)).1;
    assert!((c as i32 - 128).abs() <= 1, "{c}");
    // A shader inside a group counts only there, over the usual one.
    let g = s.add_layer(Kind::Group { by: By::All, item: None }, RENDER, Some(id));
    put(&mut s, Kind::Shader(Shader { flags: [true, true, false, true, true, true], ..Default::default() }), g, None, "fullShade");
    assert_eq!(mid(&job(&s), 1)[0], 0);
}

#[test]
fn bumps_turn_the_light() {
    let mut s = small();
    let base = s.kids(RENDER).next().unwrap().id;
    put(&mut s, Kind::Output(Output { gamma: 1.0, ..Default::default() }), RENDER, None, "shade.normal");
    let mut p = Pattern::new(Pat::Noise);
    p.form = 1;
    s.materials[0].bump = 0.05;
    let b = put(&mut s, Kind::Pattern(p), RENDER, Some(base), "bump");
    let spread = |s: &Scene| {
        let j = job(s);
        let n = j.shared.outs.iter().position(|o| o.1 == "shade.normal").unwrap();
        let (p, w, h) = (j.picture(n), j.shared.w, j.shared.h);
        let l: Vec<u8> = (h / 2 - 5..h / 2 + 5).flat_map(|y| (w / 2 - 5..w / 2 + 5).map(move |x| (y * w + x) * 4)).map(|i| p[i]).collect();
        *l.iter().max().unwrap() as i32 - *l.iter().min().unwrap() as i32
    };
    let d = spread(&s);
    assert!(d > 20, "bumps lean the surface to all sides: {d}");
    s.layer_mut(b).unwrap().on = false;
    assert!(spread(&s) <= 1);
}

#[test]
fn surroundings_take_textures() {
    let mut s = small();
    s.env.visible = true;
    let id = s.add_layer(flat(1.0, [0.0, 1.0, 0.0]), ENV, None);
    assert_eq!(s.layer(id).unwrap().effect, "envColor");
    let c = job(&s).pixels()[0..3].to_vec();
    assert!(c[1] > 200 && c[0] == 0 && c[2] == 0, "{c:?}");
}

#[test]
fn window_shows_the_tree() {
    let mut p = Play::cube();
    p.press("Shading");
    for n in ["Render", "Alpha Output", "Final Color Output", "Base Shader", "Base Material", "Library", "Nodes", "Lights", "Environments", "Bake Items", "FX"] {
        p.press(&format!("Layer {n}"));
    }
    p.press("Layer Base Material");
    assert!(p.app.focus == Focus::Layer && p.app.mat_now() == Some(0));
    // The eye switches a layer off and undo brings it back.
    let on = |p: &Play, n: &str| p.app.scene.layers.iter().find(|l| p.app.scene.layer_name(l) == n).unwrap().on;
    p.press("Show Base Shader");
    assert!(!on(&p, "Base Shader"));
    p.key(K::Z, ctrl());
    assert!(on(&p, "Base Shader"));
    // Adding from the menu: a texture above the chosen layer.
    p.press("Layer Base Material");
    p.press("Add Layer");
    p.press("Textures");
    p.press("Checker");
    let id = *p.app.picked.last().unwrap();
    let l: Vec<u32> = p.app.scene.kids(RENDER).map(|l| l.id).collect();
    assert_eq!(l.iter().position(|i| *i == id), Some(1), "right above the base material");
    assert!(matches!(&p.app.scene.layer(id).unwrap().kind, Kind::Pattern(q) if q.pat == Pat::Checker));
    // What it changes, from the last column.
    p.press("Effect Checker (Diffuse Color)");
    p.press("Basic Channels");
    p.press("Roughness");
    assert_eq!(p.app.scene.layer(id).unwrap().effect, "rough");
    p.press("Blend Checker (Roughness)");
    p.press("Multiply");
    assert_eq!(p.app.scene.layer(id).unwrap().blend, 6);
    p.press("Opacity Checker (Roughness)");
    p.key(K::Escape, NONE);
    // The view and the lists.
    for n in ["Textures", "Materials", "Render Outputs", "Shader Tree"] {
        p.press("View of the Tree");
        p.press(n);
    }
    p.press("Layer Checker (Roughness)");
    p.press("Delete Checker (Roughness)");
    assert!(p.app.scene.layer(id).is_none());
}

#[test]
fn tree_is_worked_on_by_mouse_and_keys() {
    let mut p = Play::cube();
    p.app.run(Cmd::Mode(Mode::Poly));
    p.app.pick(&[Pick::Poly(0)], true);
    p.app.set_material("Red");
    p.app.pick(&[Pick::Poly(0)], false);
    p.app.pick(&[Pick::Poly(1)], true);
    p.app.set_material("Blue");
    p.step(vec![], NONE);
    p.step(vec![], NONE);
    let (red, blue) = (p.app.scene.group_of(1).unwrap(), p.app.scene.group_of(2).unwrap());
    let place = |p: &Play, id: u32| p.app.scene.kids(RENDER).position(|l| l.id == id);
    assert!(place(&p, blue) > place(&p, red), "newer groups lie above");
    let row = |p: &Play, n: &str| p.spot(&format!("Layer {n}"));
    // Dragging one above the other: the upper edge of the row means above it.
    let (a, b) = (row(&p, "Red (Material)"), row(&p, "Blue (Material)"));
    p.drag(a, (b.0, b.1 - 7.0), NONE);
    assert!(place(&p, red) > place(&p, blue), "{:?}", p.app.note);
    // Onto the middle of a group: into it.
    let (a, b) = (row(&p, "Red (Material)"), row(&p, "Blue (Material)"));
    p.drag(a, b, NONE);
    assert_eq!(p.app.scene.layer(red).unwrap().up, blue);
    p.key(K::Z, ctrl());
    assert_eq!(p.app.scene.layer(red).unwrap().up, RENDER);
    // Several at once, grouped by key while the pointer is over the tree.
    p.press("Layer Red (Material)");
    let b = row(&p, "Blue (Material)");
    p.click(b, ctrl());
    assert_eq!(p.app.picked, vec![red, blue]);
    p.key(K::G, ctrl());
    let g = p.app.picked[0];
    assert_eq!(p.app.scene.kids(g).count(), 2);
    let n = p.app.scene.layers.len();
    p.key(K::D, ctrl());
    assert_eq!(p.app.scene.layers.len(), n + 5, "a group with two groups with a material each");
    p.key(K::Delete, NONE);
    assert_eq!(p.app.scene.layers.len(), n);
    assert_eq!(p.mesh().polys.len(), 6, "the mesh is left alone");
    // Somewhere else the same key deletes polygons again.
    let v = (p.app.view_at.left() + 60.0, p.app.view_at.bottom() - 40.0);
    p.click(v, NONE);
    p.app.pick(&[Pick::Poly(3)], true);
    p.key(K::Delete, NONE);
    assert_eq!(p.mesh().polys.len(), 5);
}

#[test]
fn everything_shows_its_form() {
    let mut p = Play::cube();
    p.press("Shading");
    let mut l: Vec<Kind> = Pat::ALL.iter().map(|q| Kind::Pattern(Pattern::new(*q))).collect();
    l.extend([
        Kind::Group { by: By::All, item: None },
        Kind::Material { of: None, own: Default::default() },
        Kind::Shader(Default::default()),
        Kind::Output(Default::default()),
        Kind::Image { pic: None, low: 0.0, high: 1.0, alpha: 0 },
        flat(1.0, [1.0; 3]),
        Kind::Gradient { input: 0, keys: vec![Key { at: 0.0, color: [0.0; 3], value: 0.0 }] },
    ]);
    for k in l {
        for env in [false, true] {
            p.app.focus = if env { Focus::Env } else { Focus::Items };
            p.app.new_layer(k.clone(), None);
            for (n, _) in PROJECTIONS.iter().enumerate() {
                let id = *p.app.picked.last().unwrap();
                p.app.scene.layer_mut(id).unwrap().place.proj = n as u8;
                p.step(vec![], NONE);
            }
        }
    }
    assert!(p.app.scene.layers.len() > 30);
}

#[test]
fn sample_scenes_keep_their_trees() {
    let all = crate::tests::samples(&["lxo", "lxl", "lxp"]);
    if all.is_empty() {
        return;
    }
    let (mut groups, mut files, mut nested, mut images) = (0, 0, 0, 0);
    for f in all {
        let Ok((s, _)) = crate::io::open(&f) else { continue };
        files += 1;
        let mut t = s.clone();
        t.check_layers();
        t.settle();
        assert_eq!(t.layers, s.layers, "{f:?} comes in sound");
        let group = |l: &&Layer| matches!(l.kind, Kind::Group { .. });
        groups += s.layers.iter().filter(group).count();
        nested += s.layers.iter().filter(group).filter(|l| s.layer(l.up).is_some()).count();
        images += s.layers.iter().filter(|l| matches!(l.kind, Kind::Image { .. })).count();
        assert!(!s.outputs().is_empty(), "{f:?} can be rendered");
        if f.to_string_lossy().ends_with("bisectSimple.lxo") {
            let l: Vec<String> = s.kids(RENDER).rev().map(|l| s.layer_name(l)).collect();
            assert_eq!(l.len(), 9, "{l:?}");
            assert_eq!((l[2].as_str(), l[8].as_str()), ("Base Shader", "Base Material"));
        }
    }
    println!("{files} files, {groups} groups, {nested} nested, {images} image maps");
    assert!(files > 100 && groups > 100 && nested > 5 && images > 20);
}
