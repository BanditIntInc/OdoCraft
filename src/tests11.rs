//! Hair and particles.
use crate::anim::{Key, Track};
use crate::app::*;
use crate::disp::Disp;
use crate::grains::*;
use crate::hair::{self, Fur, Grow};
use crate::mesh::*;
use crate::paint::Brush;
use crate::play::Play;
use crate::scene::*;
use crate::shade::{self, Book};
use crate::{io, lxo};
use eframe::egui::Modifiers;
use glam::{Mat4, Vec3};
use std::sync::atomic::Ordering::Relaxed;

fn app(demo: &str) -> App {
    let mut a = App::new(Default::default(), None);
    a.demo(demo);
    a
}
fn fur(a: &mut App) -> &mut Fur {
    let l = *a.picked.last().unwrap();
    match &mut a.scene.layer_mut(l).unwrap().kind {
        shade::Kind::Fur(f) => f,
        k => panic!("no fur but {k:?}"),
    }
}
/// The hairs of the active mesh.
fn hairs(a: &App) -> Vec<hair::Hair> {
    let id = a.active().unwrap();
    let (m, level) = a.scene.shape(id).unwrap();
    let d = Disp::build(&m, level, &[40.0; 8]);
    let mut book = Book::new(&a.scene);
    let l = hair::coats(&a.scene, &mut book, id, &m);
    assert!(l.len() <= 1);
    let Some((layer, on)) = l.first() else { return vec![] };
    let Some(shade::Kind::Fur(f)) = a.scene.layer(*layer).map(|l| &l.kind) else { panic!() };
    Grow { m: &m, d: &d, fur: f, on, recipes: &book.recipes, pics: &a.scene.images, world: a.scene.world(id), share: 1.0, most: 400_000 }.hairs()
}
fn long(h: &hair::Hair) -> f32 {
    h.pts.windows(2).map(|w| w[0].distance(w[1])).sum()
}

#[test]
fn fur_grows_as_dense_and_as_long_as_it_says() {
    let mut a = app("unit=cube,drop,kit=hair_fur_1");
    *fur(&mut a) = Fur::default();
    fur(&mut a).p.set("dist", 0.02);
    let l = hairs(&a);
    // Six sides of 1 m, one hair for every 2 x 2 cm.
    assert!((l.len() as f32 - 15000.0).abs() < 600.0, "{}", l.len());
    for h in &l {
        assert!((h.pts[0].abs().max_element() - 0.5).abs() < 1e-4, "every root is on the surface");
        let n = long(h);
        assert!(n <= 0.0501 && n >= 0.05 * 0.74, "{n}");
        assert_eq!(h.pts.len(), 9);
    }
    // The same again gives the same hairs, another seed gives others.
    let again = hairs(&a);
    assert!(l.iter().zip(&again).all(|(a, b)| a.pts == b.pts));
    fur(&mut a).p.set("seed", 5.0);
    assert!(hairs(&a)[7].pts != l[7].pts);
    fur(&mut a).p.set("density", 0.5);
    let half = hairs(&a).len() as f32;
    assert!((half - 7500.0).abs() < 500.0, "{half}");
    // A weight map makes it shorter, and zero takes it away.
    let id = a.active().unwrap();
    let mut m = (**a.scene.mesh().unwrap()).clone();
    let up: Vec<f32> = m.pos.iter().map(|p| if p.y > 0.0 { 1.0 } else { 0.0 }).collect();
    m.map_mut("Long").val = up;
    a.scene.set_mesh(id, m);
    fur(&mut a).length_map = "Long".into();
    let l = hairs(&a);
    assert!(l.iter().all(|h| h.pts[0].y > -0.4999), "nothing grows below");
    let mean = |f: &dyn Fn(&hair::Hair) -> bool| {
        let v: Vec<f32> = l.iter().filter(|h| f(h)).map(long).collect();
        v.iter().sum::<f32>() / v.len() as f32
    };
    assert!(mean(&|h| h.pts[0].y > 0.3) > 2.0 * mean(&|h| h.pts[0].y < -0.2));
}

#[test]
fn guides_lead_the_hair() {
    let mut a = app("unit=cube,drop");
    let id = a.active().unwrap();
    let mut m = (**a.scene.mesh().unwrap()).clone();
    // One guide on the top that runs along X.
    crate::curve::add(&mut m, &[Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.02, 0.52, 0.0), Vec3::new(0.3, 0.53, 0.0)], Line::Curve, false);
    a.scene.set_mesh(id, m);
    a.demo("kit=hair_fur_2,set=clumps:0,set=frizAmpTip:0,set=strays:0,set=dist:0.02,set=nrmJitter:0,set=guideRange:0.2,set=guides:3");
    let l = hairs(&a);
    let near: Vec<_> = l.iter().filter(|h| h.pts[0].y > 0.499 && h.pts[0].length() < 0.53).collect();
    assert!(near.len() > 20, "{}", near.len());
    for h in &near {
        let d = (*h.pts.last().unwrap() - h.pts[0]).normalize();
        assert!(d.x > 0.9, "{d}");
    }
    let far: Vec<_> = l.iter().filter(|h| h.pts[0].y > 0.499 && h.pts[0].x < -0.3).collect();
    assert!(far.iter().filter(|h| (*h.pts.last().unwrap() - h.pts[0]).normalize().x > 0.9).count() * 10 < far.len(), "only hair within the range follows");
    // Clumps pull the tips together.
    let wide = |a: &App| hairs(a).iter().filter(|h| h.pts[0].y > 0.499 && h.pts[0].length() < 0.52).map(|h| h.pts.last().unwrap().z.abs()).fold(0.0, f32::max);
    fur(&mut a).p.set("guides", 1.0);
    let loose = wide(&a);
    fur(&mut a).p.set("clumps", 1.0);
    assert!(wide(&a) < loose * 0.5, "{} {loose}", wide(&a));
}

#[test]
fn guide_tools_and_words() {
    let mut a = app("unit=sphere,drop,tool=GuideMake,count=40,drop");
    let n = a.scene.mesh().unwrap().curves.len();
    assert_eq!(n, 40);
    let tips = |a: &App| -> Vec<Vec3> { let m = a.scene.mesh().unwrap(); m.curves.iter().flat_map(|c| c.v.iter().map(|v| m.pos[*v as usize])).collect() };
    for c in &a.scene.mesh().unwrap().curves {
        let m = a.scene.mesh().unwrap();
        assert!((m.pos[c.v[0] as usize].length() - 0.5).abs() < 0.02, "the root is on the ball");
        assert!(m.pos[*c.v.last().unwrap() as usize].length() > 0.55);
    }
    for (t, set) in [("GuideEdit", "way=1"), ("GuideEdit", "way=2"), ("GuideEdit", "way=3"), ("GuideEdit", "way=4"), ("GuideTack", "size=2")] {
        let old = tips(&a);
        a.demo(&format!("tool={t},{set},drop"));
        assert!(!a.note.1, "{t} {set}: {}", a.note.0);
        assert!(tips(&a) != old, "{t} {set} does something");
        assert_eq!(a.scene.mesh().unwrap().curves.len(), n);
    }
    // Colour, hiding and showing.
    assert!(a.kit_do("hair color"));
    let look = |a: &App, k: usize| { let m = a.scene.mesh().unwrap(); hair::look(m, &m.curves[k]) };
    let want = a.comb.color;
    assert!(look(&a, 3).0.unwrap().iter().zip(want).all(|(a, b)| (a - b).abs() < 0.01));
    a.mode = Mode::Vert;
    let v = a.scene.mesh().unwrap().curves[3].v[2];
    a.pick(&[crate::view::Pick::Vert(v)], true);
    a.kit_do("hair hide");
    assert!(look(&a, 3).1 && !look(&a, 4).1, "{}", a.note.0);
    a.kit_do("hair unhide");
    assert!(!look(&a, 3).1 && look(&a, 3).0.is_some(), "the colour survives");
    a.kit_do("hair set");
    assert!(a.scene.mesh().unwrap().sets.iter().any(|s| s.name == "Guides"));
    // A picture that leads the fur: everything lies along the texture.
    a.demo("kit=hair_fur_1,set=nrmJitter:0,set=rootBend:0,set=flex:0,set=clumps:0");
    let layer = *a.picked.last().unwrap();
    let up = hairs(&a).iter().map(|h| (*h.pts.last().unwrap() - h.pts[0]).normalize().dot(h.n)).fold(1.0, f32::min);
    assert!(up > 0.99, "{up}");
    a.demo("kit=hair_tex_furDirection");
    let pic = a.scene.images.len() - 1;
    std::sync::Arc::make_mut(&mut a.scene.images[pic].px).chunks_mut(4).for_each(|c| c.copy_from_slice(&[255, 128, 128, 255]));
    a.picked = vec![layer];
    let l = hairs(&a);
    let down = l.iter().map(|h| (h.pts[1] - h.pts[0]).normalize().dot(h.n)).sum::<f32>() / l.len() as f32;
    assert!(down < 0.3, "{down}");
}

#[test]
fn hair_brushes_by_mouse() {
    for b in Brush::ALL.into_iter().filter(|b| b.on_hair()) {
        let mut p = Play::new();
        p.app.demo("unit=sphere,drop,tool=GuideMake,count=300,len=0.15,mix=0.2,drop,mode=v,tab=Hair Tools");
        p.app.fit(None);
        p.step(vec![], Modifiers::NONE);
        p.app.comb.collide = true;
        p.app.paint.brush = Some(b);
        p.app.paint.size = 70.0;
        p.app.paint.strength = 1.0;
        p.step(vec![], Modifiers::NONE);
        let old = p.mesh().clone();
        let steps = p.app.hist.undo.len();
        p.stroke(Vec3::new(-0.1, 0.05, 0.49), Vec3::new(0.25, 0.1, 0.42));
        let now = p.mesh().clone();
        assert_eq!(p.app.hist.undo.len(), steps + 1, "{b:?}: one stroke, one step back");
        if b == Brush::SketchGuides {
            assert_eq!(now.curves.len(), old.curves.len() + 1);
            continue;
        }
        let (mut moved, mut roots) = (0, 0);
        for c in &old.curves {
            let way = |m: &Mesh| -> f32 { c.v.windows(2).map(|w| m.pos[w[0] as usize].distance(m.pos[w[1] as usize])).sum() };
            roots += (old.pos[c.v[0] as usize] != now.pos[c.v[0] as usize]) as usize;
            let tip = *c.v.last().unwrap() as usize;
            moved += (old.pos[tip].distance(now.pos[tip]) > 1e-4) as usize;
            if b != Brush::Stretch {
                assert!((way(&old) - way(&now)).abs() < 0.02, "{b:?} keeps hairs as long as they are: {} {}", way(&old), way(&now));
            }
        }
        assert_eq!(roots, 0, "{b:?}: roots stay");
        assert!(moved > 5 && moved < 250, "{b:?} moved {moved} of {}", old.curves.len());
        p.key(eframe::egui::Key::Z, crate::play::ctrl());
        assert_eq!(p.mesh().pos, old.pos, "{b:?}");
    }
}

#[test]
fn particle_brushes_by_mouse() {
    for b in Brush::ALL.into_iter().filter(|b| b.on_grains()) {
        let mut p = Play::new();
        // 7 x 7 x 7 loose points.
        p.app.demo("kit=grain_new_pMod.generator,set=count.X:7,set=count.Y:7,set=count.Z:7,set=len.X:0.15,set=len.Y:0.15,set=len.Z:0.15,kit=grain_tomesh,tab=Particle Tools");
        assert_eq!(p.mesh().pos.len(), 343);
        p.app.fit(None);
        p.step(vec![], Modifiers::NONE);
        p.app.kit_do(&format!("b {}", b.label()));
        p.app.paint.strength = 1.0;
        p.step(vec![], Modifiers::NONE);
        let old = p.mesh().clone();
        p.stroke(Vec3::new(-0.2, 0.0, 0.0), Vec3::new(0.2, 0.05, 0.0));
        let now = p.mesh().clone();
        let size = |m: &Mesh, n: &str| m.map(n).map_or(0, |k| k.val.iter().filter(|v| **v > 0.0).count());
        match b {
            Brush::GrainPaint => assert!(now.pos.len() > old.pos.len() + 10),
            Brush::Size => assert!(size(&now, crate::comb::SIZE) > 5),
            Brush::Dissolve => assert!(size(&now, crate::comb::FADE) > 5),
            _ => {
                let n = old.pos.iter().zip(&now.pos).filter(|(a, b)| a.distance(**b) > 1e-5).count();
                assert!(n > 5 && n < 330, "{b:?} moved {n}");
            }
        }
        p.key(eframe::egui::Key::Z, crate::play::ctrl());
        assert_eq!(p.mesh().pos, old.pos, "{b:?}");
    }
}

// ---------------------------------------------------------------- particles

fn set(a: &mut App, id: u32, l: &[(&str, f32)]) {
    let Some(What::Grains(g)) = a.scene.get_mut(id).map(|i| &mut i.what) else { panic!() };
    l.iter().for_each(|(k, v)| {
        assert!(g.p.has(k), "{k}");
        g.p.set(k, *v);
    });
}
fn new(a: &mut App, s: Sort) -> u32 {
    a.new_grain(s);
    assert!(a.scene.sel.len() == 1 && a.scene.grain(a.scene.sel[0]).is_some_and(|g| g.sort == s), "{}", a.note.0);
    a.scene.sel[0]
}
fn dots(a: &App, id: u32) -> Vec<Dot> {
    a.scene.dust.of(id).map(|d| (**d).clone()).unwrap_or_default()
}

#[test]
fn random_numbers_are_those_of_the_original() {
    let l = lot(2257, 3);
    let mut x = 2258u64 * 16807 % 2147483647;
    for v in l {
        x = x * 16807 % 2147483647;
        assert!((v as f64 - x as f64 / 2147483647.0).abs() < 1e-6);
    }
}

#[test]
fn emitters_and_gravity() {
    let mut a = app("");
    let e = new(&mut a, Sort::Radial);
    let sim = a.scene.first_sim().unwrap();
    set(&mut a, e, &[("type", 1.0), ("rate", 48.0), ("velocity", 2.0), ("velocitySpread", 0.0), ("angle", 0.0)]);
    a.scene.go_to(24.0);
    let l = dots(&a, sim);
    // Evenly 48 a second; all of them fly straight up, each as far as it is old.
    assert_eq!(l.len(), 48);
    for d in &l {
        assert!((d.at.y - 2.0 * d.age).abs() < 2e-3 && d.at.x.abs() < 2e-3 && d.at.z.abs() < 2e-3, "{d:?}");
    }
    // Random emission gives about as many, and the same ones every time.
    set(&mut a, e, &[("type", 0.0), ("rate", 500.0), ("angle", 180.0)]);
    a.scene.go_to(48.0);
    let l = dots(&a, sim);
    assert!((l.len() as f32 - 1000.0).abs() < 130.0, "{}", l.len());
    let mid: Vec3 = l.iter().map(|d| d.at).sum::<Vec3>() / l.len() as f32;
    assert!(mid.length() < 0.16, "every direction counts alike: {mid}");
    a.scene.go_to(10.0);
    let early = dots(&a, sim);
    a.scene.go_to(48.0);
    assert_eq!(dots(&a, sim), l, "going back and forth changes nothing");
    forget();
    a.scene.dust = Dust::default();
    a.scene.go_to(10.0);
    assert_eq!(dots(&a, sim), early, "and neither does starting anew");
    // Falling: half g t squared.
    set(&mut a, e, &[("rate", 48.0), ("type", 1.0), ("velocity", 0.0)]);
    set(&mut a, sim, &[("gravEnable", 1.0), ("samples", 8.0)]);
    a.scene.go_to(24.0);
    for d in dots(&a, sim) {
        assert!((d.at.y + 4.9 * d.age * d.age).abs() < 0.08, "{d:?}");
    }
    // They vanish when they are old.
    set(&mut a, sim, &[("ageKill", 1.0), ("ageMax", 0.25)]);
    a.scene.go_to(48.0);
    let l = dots(&a, sim);
    assert!(l.iter().all(|d| d.age <= 0.26) && (11..=14).contains(&l.len()), "{}", l.len());
    // A rate with keys: nothing until frame 24.
    set(&mut a, sim, &[("ageKill", 0.0), ("gravEnable", 0.0)]);
    a.scene.get_mut(e).unwrap().keys = vec![Track { chan: 10, keys: vec![Key { t: 23.0, v: 0.0, ease: 2 }, Key { t: 24.0, v: 48.0, ease: 2 }] }];
    a.scene.go_to(20.0);
    assert_eq!(dots(&a, sim).len(), 0);
    a.scene.go_to(48.0);
    let n = dots(&a, sim).len();
    assert!((46..=54).contains(&n), "{n}");
}

#[test]
fn emitters_on_meshes_and_particles() {
    let mut a = app("unit=cube,drop");
    let e = new(&mut a, Sort::Surface);
    let sim = a.scene.first_sim().unwrap();
    set(&mut a, e, &[("velocity", 0.0), ("velocitySpread", 0.0), ("offset0", 0.1), ("offset1", 0.1)]);
    a.scene.go_to(24.0);
    let l = dots(&a, sim);
    assert!(l.len() > 200);
    assert!(l.iter().all(|d| (d.at.abs().max_element() - 0.6).abs() < 1e-3), "10 cm above the sides");
    let side = |f: &dyn Fn(&Dot) -> bool| l.iter().filter(|d| f(d)).count() as f32 / l.len() as f32;
    assert!((side(&|d| d.at.y > 0.55) - 1.0 / 6.0).abs() < 0.07, "every side alike");
    // A second emitter that lives off the particles of the first.
    let k = new(&mut a, Sort::Source);
    set(&mut a, k, &[("velocity", 0.0), ("velocitySpread", 0.0)]);
    a.scene.go_to(24.0);
    let more = dots(&a, sim);
    assert!(more.len() > l.len() + 200);
    // On a curve.
    let mut a = app("");
    let id = a.active().unwrap();
    let mut m = Mesh::default();
    crate::curve::add(&mut m, &[Vec3::ZERO, Vec3::X, Vec3::X * 2.0], Line::Curve, false);
    a.scene.set_mesh(id, m);
    let e = new(&mut a, Sort::Line);
    set(&mut a, e, &[("velocity", 0.0), ("velocitySpread", 0.0), ("radius0", 0.2), ("radius1", 0.2)]);
    a.scene.go_to(12.0);
    let l = dots(&a, a.scene.first_sim().unwrap());
    assert!(l.len() > 100);
    assert!(l.iter().all(|d| d.at.x > -0.01 && d.at.x < 2.01 && (d.at.truncate().y.hypot(d.at.z) - 0.2).abs() < 0.01));
    assert!(l.iter().any(|d| d.at.x < 0.3) && l.iter().any(|d| d.at.x > 1.7));
}

#[test]
fn forces_flocks_and_walls() {
    // Every force alone, on the same spray.
    let way = |s: Sort, set_: &[(&str, f32)], at: Vec3| -> Vec<Dot> {
        let mut a = app("");
        if s == Sort::Path {
            let id = a.active().unwrap();
            let mut m = Mesh::default();
            crate::curve::add(&mut m, &[Vec3::Z * -9.0, Vec3::ZERO, Vec3::Z * 9.0], Line::Curve, false);
            a.scene.set_mesh(id, m);
        }
        let e = new(&mut a, Sort::Radial);
        set(&mut a, e, &[("rate", 200.0), ("velocity", 0.2), ("velocitySpread", 0.0)]);
        a.scene.get_mut(e).unwrap().pos = at;
        let f = new(&mut a, s);
        set(&mut a, f, set_);
        a.scene.go_to(48.0);
        dots(&a, a.scene.first_sim().unwrap())
    };
    let mid = |l: &[Dot], f: &dyn Fn(&Dot) -> Vec3| l.iter().map(f).sum::<Vec3>() / l.len() as f32;
    let old = |l: Vec<Dot>| -> Vec<Dot> { l.into_iter().filter(|d| d.age > 1.5).collect() };
    let l = old(way(Sort::Wind, &[("velocity", 3.0), ("speed", 4.0)], Vec3::ZERO));
    assert!((mid(&l, &|d| d.vel).x - 3.0).abs() < 0.2, "as fast as the wind: {}", mid(&l, &|d| d.vel));
    let l = old(way(Sort::Linear, &[], Vec3::ZERO));
    assert!(mid(&l, &|d| d.vel).y > 1.4);
    let l = old(way(Sort::Linear, &[("invert", 1.0)], Vec3::ZERO));
    assert!(mid(&l, &|d| d.vel).y < -1.4);
    let l = old(way(Sort::Drag, &[("strength", 5.0)], Vec3::ZERO));
    assert!(l.iter().all(|d| d.vel.length() < 0.01));
    let l = way(Sort::Pull, &[], Vec3::X * 3.0);
    assert!(mid(&old(l), &|d| d.vel).x < -1.3);
    let l = way(Sort::Newton, &[], Vec3::X * 3.0);
    assert!(mid(&l, &|d| d.vel).x < -0.3);
    let l = way(Sort::Vortex, &[], Vec3::X * 2.0);
    assert!(mid(&old(l), &|d| d.vel).z.abs() > 0.8, "it turns around the axis");
    let l = way(Sort::Turbulence, &[("strength", 5.0)], Vec3::ZERO);
    assert!(l.iter().map(|d| d.vel.length()).fold(0.0, f32::max) > 0.4);
    let l = old(way(Sort::Path, &[("strength", 3.0)], Vec3::X * 0.2));
    assert!(mid(&l, &|d| d.vel).z > 0.8, "along the curve: {}", mid(&l, &|d| d.vel));
    let l = way(Sort::Linear, &[("fall", 1.0), ("range", 0.05)], Vec3::X * 3.0);
    assert!(mid(&l, &|d| d.vel).y.abs() < 0.05, "out of range of the falloff");

    // Rain on a box: nothing gets through, and a terminator clears the rest away.
    let mut a = app("unit=cube,sx=4,sz=4,drop");
    let wall = new(&mut a, Sort::Collider);
    let e = new(&mut a, Sort::Radial);
    a.scene.get_mut(e).unwrap().pos = Vec3::Y * 2.0;
    let sim = a.scene.first_sim().unwrap();
    set(&mut a, e, &[("rate", 200.0)]);
    set(&mut a, sim, &[("gravEnable", 1.0)]);
    a.scene.go_to(60.0);
    let l = dots(&a, sim);
    assert!(l.len() > 400 && l.iter().all(|d| d.at.y > 0.4999 || d.at.x.abs() > 1.99 || d.at.z.abs() > 1.99), "{:?}", l.iter().map(|d| d.at.y).fold(9.0, f32::min));
    assert!(l.iter().filter(|d| d.at.y < 0.6).count() > 100, "most of it lies on the box");
    set(&mut a, wall, &[("stick", 1.0)]);
    a.scene.go_to(60.0);
    assert!(dots(&a, sim).iter().all(|d| d.at.y > 0.4999));
    let k = new(&mut a, Sort::Killer);
    set(&mut a, k, &[("shape", 1.0), ("radius", 1.0)]);
    a.scene.go_to(60.0);
    assert!(dots(&a, sim).iter().all(|d| d.at.abs().max_element() >= 1.0 || d.age < 0.05));

    // A flock flies the same way in the end.
    let mut a = app("");
    let e = new(&mut a, Sort::Radial);
    let sim = a.scene.first_sim().unwrap();
    set(&mut a, e, &[("rate", 60.0), ("angle", 90.0), ("velocitySpread", 0.0)]);
    let calm = |a: &App| { let l = dots(a, sim); let m = mid(&l, &|d| d.vel); l.iter().map(|d| (d.vel - m).length()).sum::<f32>() / l.len() as f32 };
    a.scene.go_to(48.0);
    let was = calm(&a);
    let f = new(&mut a, Sort::Flock);
    set(&mut a, f, &[("strength", 3.0), ("maxRadius", 2.0)]);
    a.scene.go_to(48.0);
    assert!(calm(&a) < was * 0.75, "{} {was}", calm(&a));
}

#[test]
fn modifiers_change_particles() {
    let mut a = app("unit=cube,drop");
    let g = new(&mut a, Sort::Generator);
    assert_eq!(dots(&a, g).len(), 64);
    let c: Vec3 = dots(&a, g).iter().map(|d| d.at).sum();
    assert!(c.length() < 1e-4, "the block stands around its item");
    set(&mut a, g, &[("type", 1.0), ("count", 8.0), ("radius", 2.0)]);
    a.scene.settle_dust();
    assert!(dots(&a, g).len() == 8 && dots(&a, g).iter().all(|d| (d.at.length() - 2.0).abs() < 1e-4));
    set(&mut a, g, &[("type", 2.0), ("centerOnOrigin", 0.0), ("len.Y", 0.0), ("len.Z", 0.0)]);
    a.scene.settle_dust();
    assert!((dots(&a, g)[7].at - Vec3::X * 7.0).length() < 1e-4);
    // Each modifier takes the particles of the one before.
    let m = new(&mut a, Sort::Basic);
    assert_eq!(a.scene.grain(m).unwrap().of, Some(g));
    set(&mut a, m, &[("pPos.Y", 1.0), ("pScl.X", 2.0), ("apply", 0.5)]);
    a.scene.settle_dust();
    assert!((dots(&a, m)[2].at - Vec3::new(2.0, 0.5, 0.0)).length() < 1e-4 && dots(&a, m)[2].size.x == 1.5);
    a.scene.sel = vec![g];
    let s = new(&mut a, Sort::Step);
    set(&mut a, s, &[("pPos.Z", 0.1), ("pScl.X", 0.5), ("pScl.Y", 0.5), ("pScl.Z", 0.5)]);
    a.scene.settle_dust();
    assert!((dots(&a, s)[3].at.z - 0.3).abs() < 1e-5 && (dots(&a, s)[3].size.y - 0.125).abs() < 1e-5);
    a.scene.sel = vec![g];
    let v = new(&mut a, Sort::Sieve);
    set(&mut a, v, &[("val", 3.0)]);
    a.scene.settle_dust();
    assert_eq!(dots(&a, v).len(), 3);
    set(&mut a, v, &[("condition", 5.0), ("val", 2.0)]);
    a.scene.settle_dust();
    assert_eq!(dots(&a, v).len(), 4, "every second one");
    a.scene.sel = vec![g];
    let x = new(&mut a, Sort::Expression);
    if let Some(What::Grains(g)) = a.scene.get_mut(x).map(|i| &mut i.what) {
        g.text = "i * 0.1 + A".into();
    }
    set(&mut a, x, &[("pPos.Y", 2.0), ("inA", 0.25), ("rangeMax", 0.8)]);
    a.scene.settle_dust();
    let y: Vec<f32> = dots(&a, x).iter().map(|d| d.at.y).collect();
    assert!((y[1] - 0.7).abs() < 1e-5 && (y[7] - 1.6).abs() < 1e-5, "{y:?}");
    assert!(!sound_formula("1 +") && sound_formula("sin(i) * B"));
    a.scene.sel = vec![g];
    let r = new(&mut a, Sort::Random);
    let d: Vec<Vec3> = dots(&a, r).iter().zip(dots(&a, g)).map(|(a, b)| a.at - b.at).collect();
    assert!(d.iter().all(|d| d.abs().max_element() <= 0.5) && d.iter().any(|d| d.length() > 0.1));
    a.scene.sel = vec![g];
    let l = new(&mut a, Sort::LookAt);
    a.scene.get_mut(l).unwrap().pos = Vec3::Y * 5.0;
    a.scene.settle_dust();
    for d in dots(&a, l) {
        assert!((d.turn * Vec3::Z).dot((Vec3::Y * 5.0 - d.at).normalize()) > 0.999);
    }
    // Onto the cube from above.
    a.scene.get_mut(g).unwrap().pos = Vec3::new(-0.45, 1.0, 0.0);
    a.scene.sel = vec![g];
    let n = new(&mut a, Sort::Snap);
    let l = dots(&a, n);
    assert!((l[0].at.y - 0.5).abs() < 1e-4 && (l[7].at.y - 1.0).abs() < 1e-4, "{l:?}");
}

#[test]
fn replicators_follow_particles() {
    let mut a = app("unit=cube,drop,kit=grain_new_radialEmitter,set=rate:48,set=type:1,kit=grain_replicate");
    let r = a.scene.sel[0];
    let many = |a: &App| if let Some(What::Replica(_, at)) = a.scene.get(r).map(|i| &i.what) { at.len() } else { usize::MAX };
    assert_eq!(many(&a), 0);
    a.scene.go_to(24.0);
    assert_eq!(many(&a), 48);
    assert_eq!(a.scene.shape(r).unwrap().0.polys.len(), 48 * 6, "every one shows the cube");
    a.scene.go_to(0.0);
    assert_eq!(many(&a), 0);
    a.scene.go_to(12.0);
    a.scene.get_mut(r).unwrap().feed.as_mut().unwrap().density = 0.5;
    a.scene.settle_dust();
    assert!((5..20).contains(&many(&a)), "{}", many(&a));
    // A modifier added later goes in between.
    a.scene.get_mut(r).unwrap().feed.as_mut().unwrap().density = 1.0;
    a.demo("kit=grain_new_pMod.basic");
    let m = a.scene.sel[0];
    assert_eq!(a.scene.get(r).unwrap().feed.as_ref().unwrap().from, m);
    // Deleting what it stands on leaves the copies where they are.
    a.scene.sel = vec![r];
    a.kit_do("grain freeze");
    assert_eq!(a.scene.get(r).unwrap().mesh().unwrap().polys.len(), 24 * 6, "{}", a.note.0);
    // Meshes, curves and clouds.
    let sim = a.scene.first_sim().unwrap();
    a.scene.sel = vec![sim];
    a.kit_do("grain tomesh");
    assert_eq!(a.scene.mesh().unwrap().pos.len(), 24);
    a.scene.sel = vec![sim];
    a.kit_do("grain tocurves");
    let m = a.scene.mesh().unwrap();
    assert!(m.curves.len() > 15 && m.polys.is_empty(), "{} {}", m.curves.len(), a.note.0);
    a.scene.sel = vec![sim];
    a.kit_do("grain auto");
    a.kit_do("grain tomesh");
    let k = a.scene.sel[0];
    a.scene.go_to(24.0);
    assert_eq!(a.scene.get(k).unwrap().mesh().unwrap().pos.len(), 48, "it follows");
    a.kit_do("grain auto");
    a.scene.go_to(12.0);
    assert_eq!(a.scene.get(k).unwrap().mesh().unwrap().pos.len(), 48, "and stops to follow");
    a.scene.delete_items(&[sim]);
    a.scene.go_to(30.0);
    let _ = a.scene.items.iter().filter(|i| i.feed.is_some()).count();
}

#[test]
fn hair_and_particles_are_saved() {
    let mut a = app("unit=sphere,drop,kit=hair_fur_2,set=curls:3,set=glColor.G:0.25,set=angle:30,set=guides:2");
    a.demo("kit=grain_new_radialEmitter,set=angle:20,set=type:1,kit=grain_new_force.wind,set=velocity:4,kit=grain_new_dynamicCollider,kit=grain_replicate,kit=grain_new_pMod.expression");
    a.scene.go_to(20.0);
    let same = |t: &Scene, own: bool| {
        assert_eq!(t.items.len(), a.scene.items.len() );
        for i in a.scene.items.iter() {
            let j = t.items.iter().find(|j| j.name == i.name).unwrap_or_else(|| panic!("{} is missing", i.name));
            match (&i.what, &j.what) {
                (What::Grains(a), What::Grains(b)) => {
                    assert_eq!((a.sort, &a.text), (b.sort, &b.text));
                    for (x, y) in a.p.0.iter().zip(&b.p.0) {
                        let v = |x: &crate::tools::Attr| (a.p.f(x.key), b.p.f(x.key), a.p.u(x.key), b.p.u(x.key), a.p.b(x.key), b.p.b(x.key));
                        let (f, g, u, w, c, d) = v(x);
                        assert!((f - g).abs() < 1e-4 && u == w && c == d, "{}: {x:?} {y:?}", i.name);
                    }
                    assert_eq!(a.of.is_some(), b.of.is_some(), "{}", i.name);
                }
                (What::Replica(..), What::Replica(..)) => assert_eq!(i.feed, j.feed),
                _ => assert!(!own || std::mem::discriminant(&i.what) == std::mem::discriminant(&j.what)),
            }
        }
        let fur = |s: &Scene| s.layers.iter().find_map(|l| if let shade::Kind::Fur(f) = &l.kind { Some((**f).clone()) } else { None }).unwrap();
        let (f, g) = (fur(&a.scene), fur(t));
        for x in &f.p.0 {
            assert!((f.p.f(x.key) - g.p.f(x.key)).abs() < 1e-4 && f.p.u(x.key) == g.p.u(x.key) && f.p.b(x.key) == g.p.b(x.key), "{}", x.key);
        }
    };
    let t: Scene = serde_json::from_str(&serde_json::to_string(&a.scene).unwrap()).unwrap();
    same(&t, true);
    let b = lxo::bytes(&a.scene, None).unwrap();
    same(&io::own_scene(&b).unwrap(), true);
    // What others can read of the file: the settings of everything.
    let (t, note) = io::read_lxo(&b, None).unwrap();
    same(&t, false);
    assert!(!note.contains("left out"), "{note}");
    // An old scene without any of this still opens.
    let old = serde_json::to_string(&Scene::start()).unwrap();
    assert!(!old.contains("feed") && !old.contains("dust"));
    assert!(serde_json::from_str::<Scene>(&old).is_ok());
}

#[test]
fn every_particle_button_by_mouse() {
    let mut p = Play::new();
    p.high = 1500.0;
    p.app.demo("unit=sphere,drop");
    let id = p.app.active().unwrap();
    let mut m = (**p.app.scene.mesh().unwrap()).clone();
    crate::curve::add(&mut m, &[Vec3::ZERO, Vec3::X, Vec3::X * 2.0], Line::Curve, false);
    p.app.scene.set_mesh(id, m);
    p.app.demo("tab=Particles");
    (0..3).for_each(|_| p.step(vec![], Modifiers::NONE));
    for n in ["Radial Emitter", "Surface Emitter", "Curve Emitter", "Source Emitter", "Flocking", "Dynamic Collider", "Terminator", "Generator", "Basic", "Random", "Step", "Sieve", "Expression", "Look At", "Snap", "Wind", "Radial"] {
        let k = p.app.scene.items.len();
        p.press(n);
        assert!(p.app.scene.items.len() > k, "{n}: {}", p.app.note.0);
        p.step(vec![], Modifiers::NONE);
        assert!(!p.app.note.1, "{n}: {}", p.app.note.0);
    }
    // Every other kind has a form as well.
    for s in Sort::ALL {
        p.app.new_grain(*s);
        p.step(vec![], Modifiers::NONE);
        p.step(vec![], Modifiers::NONE);
    }
    p.app.playing = true;
    (0..15).for_each(|_| p.step(vec![], Modifiers::NONE));
    p.app.playing = false;
    assert!(p.app.scene.dust.of(p.app.scene.first_sim().unwrap()).is_some_and(|l| !l.is_empty()));
    let n = p.app.scene.items.len();
    p.key(eframe::egui::Key::Z, crate::play::ctrl());
    assert_eq!(p.app.scene.items.len(), n - 1, "one step back");
}

#[test]
fn hair_shows_in_finished_pictures() {
    let mut a = app("unit=sphere,drop,kit=hair_fur_1,set=length:0.2,set=dist:0.01,set=flex:0,set=rootBend:0");
    (a.scene.render.w, a.scene.render.h, a.scene.render.samples, a.scene.render.bounces) = (96, 64, 8, 1);
    let shot = |s: &Scene| {
        let eye = crate::render::Eye { at: Mat4::from_translation(Vec3::new(0.0, 0.0, 4.0)), cam: Camera::default(), wide: 0, apart: 0.0 };
        let j = crate::render::Job::start(s, eye, || {}).unwrap();
        let t = std::time::Instant::now();
        while !j.shared.finished.load(Relaxed) {
            assert!(t.elapsed().as_secs() < 60, "takes too long");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        j.picture(0)
    };
    let hairy = shot(&a.scene);
    a.scene.layers.iter_mut().filter(|l| matches!(l.kind, shade::Kind::Fur(_))).for_each(|l| l.on = false);
    let bald = shot(&a.scene);
    let n = hairy.chunks(4).zip(bald.chunks(4)).filter(|(a, b)| a[..3].iter().zip(&b[..3]).any(|(a, b)| a.abs_diff(*b) > 12)).count();
    assert!(n > 300, "{n} dots look different");
}

/// Larger pictures to look at: `cargo test hair_to_look_at -- --ignored`
#[test]
#[ignore]
fn hair_to_look_at() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../checks/look/out");
    let l = [
        ("grass", "unit=cube,sy=0.05,drop,mat=Grass,kit=hair_fur_0", [0.12, 0.42, 0.05]),
        ("short", "unit=torus,drop,mat=Fox,kit=hair_fur_1", [0.7, 0.3, 0.1]),
        ("long", "unit=sphere,drop,tool=GuideMake,len=0.4,mix=0.8,drop,mat=Blond,kit=hair_fur_2,set=guides:3,set=guideRange:0.4", [0.75, 0.55, 0.28]),
        ("drops", "unit=sphere,drop,mat=Blue,kit=grain_new_radialEmitter,set=rate:120,set=angle:35,set=velocity:3,kit=grain_replicate", [0.1, 0.35, 0.8]),
    ];
    for (n, demo, c) in l {
        let t = std::time::Instant::now();
        let mut a = app(demo);
        let k = a.scene.materials.len() - 1;
        a.scene.materials[k].diff_col = c;
        let mut at = Mat4::from_euler(glam::EulerRot::YXZ, 0.5, -0.45, 0.0) * Mat4::from_translation(Vec3::Z * 3.2);
        if n == "drops" {
            let id = a.scene.items[0].id;
            a.scene.items.iter_mut().filter(|i| i.id == id).for_each(|i| i.visible = false);
            a.scene.items.iter_mut().filter_map(|i| i.feed.as_mut()).for_each(|f| (f.base, f.scale) = (0.12, Vec3::splat(0.5)));
            let sim = a.scene.first_sim().unwrap();
            set(&mut a, sim, &[("gravEnable", 1.0)]);
            a.scene.go_to(40.0);
            at = Mat4::from_translation(Vec3::new(0.0, 0.0, 6.0));
        }
        (a.scene.render.w, a.scene.render.h, a.scene.render.samples, a.scene.render.bounces) = (640, 480, 48, 2);
        a.scene.env.zenith = [0.5; 3];
        let b = std::time::Instant::now();
        crate::render::ahead(&a.scene, Vec3::Y * 5.0, Vec3::NEG_Y);
        println!("{n}: {:?} to prepare", b.elapsed());
        let j = crate::render::Job::start(&a.scene, crate::render::Eye { at, cam: Camera::default(), wide: 0, apart: 0.0 }, || {}).unwrap();
        while !j.shared.finished.load(Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        crate::render::save_png(&dir.join(format!("r_{n}.png")), 640, 480, &j.picture(0)).unwrap();
        println!("{n}: {:?}", t.elapsed());
    }
}
