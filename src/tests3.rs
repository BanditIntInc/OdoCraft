//! Presses every button of every tab, and uses each shelf the way a person would.
use crate::app::*;
use crate::cmds::Ext;
use crate::mesh::Mode;
use crate::paint::Brush;
use crate::play::*;
use crate::scene::*;
use crate::shelf::{LeftTab, Shelf, buttons};
use crate::tools::{Kind, Val};
use eframe::egui::{Key, Modifiers};
use glam::Vec3;
use std::collections::BTreeMap;

fn fresh(demo: &str) -> App {
    let mut a = App::new(eframe::egui::Context::default(), None);
    a.demo(demo);
    a
}
/// Situations in which a button may be pressed.
const SCENES: &[&str] = &[
    "",
    "unit=cube,drop",
    "unit=cube,drop,mode=p,poly=0",
    "unit=cube,drop,mode=p,poly=0,poly=1",
    "unit=cube,drop,mode=e,edge=0",
    "unit=cube,drop,mode=e,edge=0,edge=3,edge=5",
    "unit=cube,drop,mode=v,vert=0",
    "unit=cube,drop,mode=v,vert=0,vert=2",
    "unit=cube,drop,mode=v,vert=0,vert=6",
    "unit=cube,drop,mode=v,vert=0,vert=1,vert=2",
    "unit=sphere,drop,mode=p,poly=60",
    "unit=sphere,drop,mode=p,poly=60,poly=64",
    "unit=sphere,drop,mode=v,vert=40,vert=44",
    "unit=sphere,drop,mode=e,edge=100",
    "unit=sphere,drop,tool=GuideMake,way=2,mix=0.8,drop",
    "unit=cube,drop,run=Subdivide Faceted,mode=p,poly=0,poly=1",
    "unit=cube,drop,run=Subdivide Faceted,mode=e,run=Sharp",
    "unit=cube,drop,mode=p,poly=0,run=Delete,mode=e,edge=0",
    "unit=cube,drop,mode=p,poly=0,run=Delete,mode=e,run=Boundary",
    "unit=cube,drop,subd",
    "unit=cube,drop,run=Subdivide SDS",
    "unit=cube,drop,run=Subdivide Faceted,mode=e,edge=3",
    "unit=cube,drop,run=Atlas Map",
    "unit=cube,drop,run=Atlas Map,run=New Texture",
    "unit=cube,drop,run=Atlas Map,mode=e,edge=0",
    "unit=cube,drop,mode=i,one=0",
    "unit=cube,drop,mode=i,one=0,run=Key All,time=20,run=Key All,time=10",
    "unit=cube,drop,mode=i,one=0,run=Key All,time=20",
    "unit=cube,drop,mode=i,one=0,run=Key All",
    "unit=cube,drop,mode=i,one=0,tool=move,px=1,drop",
    // Faulty meshes: doubled parts, a face turned round, a border that only looks closed.
    "unit=cube,drop,run=Copy,run=Paste,mode=p,run=None",
    "unit=cube,drop,poly=0,run=Flip,run=None",
    "unit=cube,drop,poly=0,run=Split Off,run=None",
    "unit=sphere,drop,run=Unwrap",
    "unit=sphere,drop,run=Cubic Projection",
    // Two bodies in two meshes.
    "unit=sphere,drop,run=New Mesh,unit=cube,sx=0.4,drop",
    "unit=sphere,drop,run=New Mesh,unit=cube,sx=0.4,drop,mode=i,item=1,item=0",
    "unit=sphere,drop,run=New Mesh,unit=cube,sx=0.4,drop,mode=i,item=0,item=3,run=Parent",
    "unit=cube,drop,tool=cube,cx=3,sx=1,drop",
    "unit=cube,drop,tool=cube,cx=3,sx=1,drop,mode=p,poly=0",
    // A curve alone, a closed one, and one beside a surface.
    "tool=curve,pt=0:0:0,pt=1:0:0,pt=1:1:0,pt=0:1:1,drop",
    "tool=curve,pt=0:0:0,pt=1:0:0,pt=1:1:0,pt=0:1:0,closed=1,drop",
    "tool=curve,pt=0:0:0,pt=1:0:0,pt=1:1:0,drop,tool=curve,pt=0:0:1,pt=1:0:1,pt=1:1:1,drop",
    "unit=cube,drop,run=New Mesh,tool=curve,pt=-1:0.1:-2,pt=0:0.2:0,pt=1:0.1:2,drop,one=0",
    "unit=cube,drop,run=New Mesh,tool=curve,pt=-1:0.1:-2,pt=0:0.2:0,pt=1:0.1:2,drop,mode=i,one=0,item=3",
    "unit=cube,drop,poly=0,run=New Mesh,tool=curve,pt=0:0:0,pt=0:1:0,pt=1:2:0,drop,one=0",
    "tool=bspline,pt=0:0:0,pt=1:0:0,pt=1:1:0,pt=0:1:1,drop",
    "tool=curve,pt=0:0:0,pt=1:0:0,pt=1:1:0,closed=1,drop,tool=curve,pt=0:0:1,pt=1:1:1,pt=1:0:1,closed=1,drop",
    "tool=bezier,pt=0:0:0,pt=1:0:0,pt=1:1:0,pt=0:1:1,drop",
    "unit=cube,drop,run=New Mesh,unit=sphere,drop,mode=i,item=0,item=3,run=Position Constraint,one=0,item=3",
    // A skeleton.
    "unit=cube,drop,tool=skeleton,pt=0:-0.5:0,pt=0:0:0,pt=0:0.5:0,drop",
    "unit=cube,drop,tool=skeleton,pt=0:-0.5:0,pt=0:0:0,pt=0:0.5:0,drop,run=Bind Mesh",
    "tool=skeleton,pt=0.2:-0.5:0,pt=0.3:0:0,pt=0.4:0.5:0,drop,mode=i,one=3",
];

fn sound(a: &App, what: &str) {
    for i in &a.scene.items {
        let ok = i.pos.is_finite() && i.rot.is_finite() && i.scl.is_finite();
        assert!(ok, "{what}: {} has no place", i.name);
        if let Some(m) = i.mesh() {
            crate::play::sound(m, what);
            for c in &m.curves {
                assert!(c.v.iter().all(|v| (*v as usize) < m.pos.len()), "{what}: a curve points at a missing vertex");
            }
        }
        if let Some(p) = i.parent {
            assert!(a.scene.get(p).is_some(), "{what}: {} hangs on a missing item", i.name);
        }
    }
    assert!(a.scene.sel.iter().all(|i| a.scene.get(*i).is_some()), "{what}: a missing item is selected");
}
/// Everything a command can change, short enough to compare.
fn print_of(a: &App) -> String {
    let s = serde_json::to_string(&a.scene).unwrap();
    let mut h = std::hash::DefaultHasher::new();
    use std::hash::{Hash, Hasher};
    s.hash(&mut h);
    let sel: Vec<_> = a.scene.items.iter().filter_map(|i| i.mesh()).map(|m| (m.sel_v.clone(), m.sel_e.clone(), m.sel_p.clone())).collect();
    format!("{} {sel:?} {} {:?} {:?} {} {} {} {} {}", h.finish(), a.constrain, a.mode, a.scene.sel, a.checker, a.dims, a.playing, a.job.is_some(), a.clip.is_some())
}

/// What one button does in every situation: how often it changed something, and its last complaint.
fn press(c: Cmd, scenes: impl Iterator<Item = &'static str>) -> (usize, String) {
    let mut did = 0;
    let mut said = String::new();
    for s in scenes {
        let mut a = fresh(s);
        let what = format!("{} after \"{s}\"", c.label());
        let before = print_of(&a);
        a.note = Default::default();
        // Shown when a test fails or ends early: what it was busy with.
        eprintln!("{what}");
        a.press(c);
        if let Some(k) = a.sess.as_ref().map(|s| s.kind) {
            // Give the tool something to work with, then change its settings.
            a.begin();
            if k.is_pen() {
                let l = [Vec3::new(-0.8, 0.1, -0.9), Vec3::new(-0.2, 0.3, -0.1), Vec3::new(0.3, 0.2, 0.2), Vec3::new(0.9, 0.1, 0.8)];
                for p in l {
                    a.sess.as_mut().unwrap().pts.push(p);
                    a.refresh();
                }
            }
            a.refresh();
            sound(&a, &what);
            let one = print_of(&a) != before;
            let list = a.sess.as_ref().unwrap().params.0.clone();
            for p in &list {
                let v = match p.val {
                    Val::F(x) => (x + 0.3).clamp(p.min, p.max),
                    Val::I(x) => (x as f32 + 1.0).clamp(p.min, p.max),
                    Val::B(x) => !x as u8 as f32,
                    Val::C(x) => ((x + 1) % p.choices.len()) as f32,
                };
                let Some(s) = a.sess.as_mut() else { break };
                let keep = s.params.clone();
                s.params.set(p.key, v);
                a.refresh();
                sound(&a, &format!("{what}, {} set to {v}", p.label));
                did += usize::from(!one && print_of(&a) != before);
                if let Some(s) = a.sess.as_mut() {
                    s.params = keep;
                }
            }
            a.refresh();
            did += usize::from(one || k.is_measure());
        } else {
            did += usize::from(print_of(&a) != before || c == Cmd::X(Ext::RenderAnim));
        }
        if a.note.1 {
            said = a.note.0.clone();
        }
        sound(&a, &what);
        a.job = None;
        a.drop_tool();
        // One undo per step leads back, and nothing breaks on the way.
        for _ in 0..3 {
            a.run(Cmd::Undo);
        }
        sound(&a, &format!("{what}, undone"));
    }
    (did, said)
}
fn every(part: usize, of: usize) {
    let mut all: BTreeMap<String, Cmd> = BTreeMap::new();
    for t in LeftTab::ALL {
        for (_, l) in buttons(t) {
            for c in l {
                all.insert(c.label(), c);
            }
        }
    }
    // These are in the menus only.
    let menu = [Ext::ByFalloff, Ext::Level, Ext::Sharp, Ext::Store].map(Cmd::X);
    let more = [Cmd::SelNone, Cmd::Hide, Cmd::HideRest, Cmd::HideSwap, Cmd::Unhide, Cmd::Convert(Mode::Vert), Cmd::Convert(Mode::Edge), Cmd::Convert(Mode::Poly), Cmd::X(Ext::NextMode), Cmd::X(Ext::ItemMode),
        Cmd::Tool(Kind::UScale), Cmd::Tool(Kind::Relax), Cmd::Tool(Kind::Flatten), Cmd::preset("Align X"), Cmd::preset("Align Y"), Cmd::preset("Align Z")];
    for c in menu.into_iter().chain(more) {
        all.insert(c.label(), c);
    }
    assert!(all.len() > 190, "only {} buttons", all.len());
    // These open a window to choose a file.
    let files = ["Export OBJ...", "Export STL (3D print)...", "Load Texture...", "Save Texture...", "Set Material...", "Render Animation...",
        // These ask first, open a list or change what a click does; tests6 presses them.
        "Coplanar Edges...", "Colinear Vertices...", "Diagonal...", "Sharp...", "Assign Selection Set...", "Create Selection Set Group...", "Use Selection Set...", "Delete Selection Set...", "Selection Sets", "Convert",
        "Lazy Selection", "Conditional Loop Tool", "Coplanar Polygons Tool", "Sculpt", "Relax Mesh...", "Show Vertices"];
    let mut idle = vec![];
    let list: Vec<Cmd> = all.values().copied().filter(|c| !files.contains(&c.label().as_str()) && !matches!(c, Cmd::X(Ext::Ask(_)))).skip(part).step_by(of).collect();
    for c in list {
        let (did, said) = press(c, SCENES.iter().copied());
        // Paste needs something copied, Slice a line drawn by mouse; both have their own test.
        if did == 0 && !matches!(c, Cmd::Paste | Cmd::Tool(Kind::Slice)) {
            idle.push(format!("{} ({said})", c.label()));
        }
    }
    assert!(idle.is_empty(), "buttons that never did anything: {idle:#?}");
}
#[test]
fn every_button_1() {
    every(0, 4);
}
#[test]
fn every_button_2() {
    every(1, 4);
}
#[test]
fn every_button_3() {
    every(2, 4);
}
#[test]
fn every_button_4() {
    every(3, 4);
}

#[test]
fn cut_and_paste() {
    let mut a = fresh("unit=cube,drop,poly=0,run=Cut");
    assert_eq!(a.scene.mesh().unwrap().polys.len(), 5);
    a.run(Cmd::Paste);
    assert_eq!(a.scene.mesh().unwrap().polys.len(), 6);
}

#[test]
fn every_button_has_a_picture() {
    let mut none = vec![];
    for t in LeftTab::ALL {
        for (_, l) in buttons(t) {
            none.extend(l.iter().map(|c| c.label()).filter(|n| !crate::icons::has(crate::icons::stand_in(n)) && !crate::icons::WORDS.contains(&n.as_str())));
        }
    }
    none.extend(Brush::ALL.iter().map(|b| format!("~{}", b.label())).filter(|n| !crate::icons::has(n)));
    assert!(none.is_empty(), "no picture: {none:?}");
    for n in 1..30 {
        let r = crate::ui::rows(n);
        assert!(r.iter().sum::<usize>() == n && r.iter().all(|k| (1..=5).contains(k)), "{n} buttons in rows {r:?}");
    }
}

#[test]
fn shelves_and_tabs_by_mouse() {
    let mut p = Play::cube();
    for s in Shelf::ALL {
        p.press_shelf(s.label());
        assert_eq!(p.app.shelf, s);
        for t in s.tabs() {
            // A single toolbox has no tabs beside it, and some windows have none at all.
            if s.boxless() || s.tabs().len() < 2 {
                p.app.left = *t;
            } else {
                p.press_side(&t.label());
            }
            assert_eq!(p.app.left, *t, "{s:?}");
            for names in [true, false] {
                p.app.names = names;
                p.step(vec![], Modifiers::NONE);
            }
        }
        // The view still works on every shelf.
        assert!(p.app.view_at.width() > 200.0, "{s:?}: no view");
        p.key(Key::W, Modifiers::NONE);
        p.key(Key::Q, Modifiers::NONE);
    }
    assert_eq!(p.mesh().polys.len(), 6, "looking at shelves changes nothing");
}

#[test]
fn sculpting() {
    for b in Brush::ALL.into_iter().filter(|b| !b.on_picture() && !b.on_hair() && !b.on_grains()) {
        let mut p = Play::new();
        p.app.demo("unit=sphere,drop,run=Subdivide SDS,shelf=Paint");
        p.app.fit(None);
        p.step(vec![], Modifiers::NONE);
        p.app.left = if b.on_weights() { LeftTab::Weights } else { LeftTab::Sculpt };
        p.app.paint.brush = Some(b);
        let bumpy = |p: &mut Play| {
            // Smoothing needs something to smooth.
            p.app.paint.brush = Some(Brush::Push);
            p.stroke(Vec3::new(0.2, 0.1, 0.45), Vec3::new(0.2, 0.1, 0.45));
            p.app.paint.brush = Some(b);
        };
        if matches!(b, Brush::Smooth | Brush::Flatten | Brush::Attenuate) {
            bumpy(&mut p);
        }
        // Evening out and scaling need something painted first.
        let base = match b {
            Brush::SmoothMask | Brush::ScaleMask => Some(Brush::Mask),
            Brush::SmoothWeight | Brush::ScaleWeight => Some(Brush::Weight),
            _ => None,
        };
        if let Some(k) = base {
            p.app.paint.brush = Some(k);
            p.stroke(Vec3::new(0.0, 0.1, 0.49), Vec3::new(0.3, 0.1, 0.4));
            p.app.paint.brush = Some(b);
        }
        let sum = |m: &crate::mesh::Mesh| m.maps.iter().flat_map(|k| &k.val).sum::<f32>();
        let was = sum(p.mesh());
        let old = p.mesh().clone();
        let steps = p.app.hist.undo.len();
        p.stroke(Vec3::new(0.0, 0.1, 0.49), Vec3::new(0.3, 0.1, 0.4));
        let now = p.mesh().clone();
        if b.on_weights() {
            let name = if b.on_mask() { crate::paint::MASK } else { "Weight" };
            let k = now.map(name).unwrap_or_else(|| panic!("{b:?}: no map"));
            assert!(k.val.iter().any(|v| *v > 0.1) && k.val.iter().any(|v| *v == 0.0), "{b:?}");
            match b {
                Brush::ScaleMask | Brush::ScaleWeight => assert!(sum(&now) < was * 0.95, "{b:?}"),
                _ => assert!(sum(&now) != was, "{b:?}"),
            }
        } else {
            let far = old.pos.iter().zip(&now.pos).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
            assert!(far > 1e-4 && far < 0.5, "{b:?} moved points by {far}");
            let still = old.pos.iter().zip(&now.pos).filter(|(a, b)| a == b).count();
            assert!(still * 2 > old.pos.len(), "{b:?} moved nearly everything");
        }
        assert_eq!(p.app.hist.undo.len(), steps + 1, "{b:?}: one stroke, one step back");
        p.key(Key::Z, ctrl());
        assert_eq!(p.mesh().pos, old.pos, "{b:?}");
    }
}

#[test]
fn painting() {
    for b in Brush::ALL.into_iter().filter(|b| b.on_picture()) {
        let mut p = Play::new();
        p.app.demo("unit=cube,drop,shelf=Paint");
        p.app.fit(None);
        p.step(vec![], Modifiers::NONE);
        p.app.left = LeftTab::Paint;
        p.app.paint.tex_size = 512;
        p.app.paint.brush = Some(Brush::Paint);
        p.app.paint.hard = 0.9;
        p.app.paint.strength = 1.0;
        let (a, c) = (Vec3::new(-0.2, 0.0, 0.5), Vec3::new(0.2, 0.0, 0.5));
        if b != Brush::Paint {
            p.stroke(a, Vec3::new(0.0, 0.0, 0.5));
            p.app.paint.color = [0.1, 0.2, 0.9];
        }
        p.app.paint.brush = Some(b);
        let old = p.app.scene.images.first().cloned();
        if b == Brush::Clone {
            // Without a place to copy from it only says what is missing.
            let steps = p.app.hist.undo.len();
            p.stroke(a, c);
            assert!(p.app.note.1 && p.app.hist.undo.len() == steps && p.app.scene.images[0].px == old.as_ref().unwrap().px);
            let at = p.at(Vec3::new(-0.1, 0.25, 0.5));
            p.click(at, ctrl());
        }
        if b == Brush::Lasso {
            let l = [a, Vec3::new(0.0, 0.3, 0.5), c, Vec3::new(0.0, -0.2, 0.5)].map(|q| p.at(q));
            p.path(&l, eframe::egui::PointerButton::Primary, Modifiers::NONE);
        } else {
            p.stroke(a, c);
        }
        let i = &p.app.scene.images[0];
        let n = match &old {
            Some(o) => o.px.chunks(4).zip(i.px.chunks(4)).filter(|(a, b)| a != b).count(),
            None => i.px.chunks(4).filter(|c| *c != &i.px[..4]).count(),
        };
        assert!(n > 50, "{b:?} changed {n} dots");
        if b == Brush::Paint {
            let seen: std::collections::HashSet<[u32; 3]> =
                (0..i.w * i.h).map(|k| crate::paint::texel(i, k % i.w, k / i.w).to_array().map(|v| (v * 20.0) as u32)).collect();
            assert!(seen.len() > 1, "the colour is in the picture");
        }
        assert!(p.app.scene.tex_of(p.mesh().polys[0].mat as usize).is_some());
        assert!(p.mesh().has_uv());
    }
}

#[test]
fn bones_bend_the_mesh() {
    let mut a = fresh("unit=cube,sy=2,nx=1,ny=6,nz=1,drop,run=Subdivide Faceted,tool=skeleton,pt=0:-1:0,pt=0:0:0,pt=0:1:0,drop,run=Bind Mesh");
    assert!(!a.note.1, "{}", a.note.0);
    let mesh = a.scene.items.iter().find(|i| i.mesh().is_some()).unwrap().id;
    let joints: Vec<u32> = a.scene.items.iter().filter(|i| matches!(i.what, What::Joint)).map(|i| i.id).collect();
    assert_eq!(joints.len(), 3);
    let rest = a.scene.get(mesh).unwrap().mesh().unwrap().clone();
    assert_eq!(a.scene.get(mesh).unwrap().skin.len(), 3);
    assert!(a.scene.bent(mesh).is_none(), "nothing moves in the pose it was bound in");
    a.scene.get_mut(joints[1]).unwrap().rot.z = 90.0;
    let deg = a.scene.bent(mesh).unwrap();
    let (mut low, mut high) = (0f32, 0f32);
    for (p, q) in rest.pos.iter().zip(&deg.pos) {
        if p.y < -0.7 {
            low = low.max(p.distance(*q));
        }
        if p.y > 0.9 {
            high = high.max(p.distance(*q));
        }
    }
    assert!(low < 0.25 && high > 1.0, "the upper half follows its bone: {low} {high}");
}

#[test]
fn keys_and_playing() {
    let mut a = fresh("unit=cube,drop,mode=i,one=0,run=Key All,time=24");
    let id = a.scene.sel[0];
    a.scene.get_mut(id).unwrap().pos.x = 2.0;
    a.run(Cmd::X(Ext::Key(1)));
    let x = |a: &mut App, t: f32| {
        a.scene.go_to(t);
        a.scene.get(id).unwrap().pos.x
    };
    assert_eq!((x(&mut a, 0.0), x(&mut a, 24.0), x(&mut a, 60.0)), (0.0, 2.0, 2.0));
    assert!((x(&mut a, 12.0) - 1.0).abs() < 0.05);
    a.run(Cmd::X(Ext::KeyPrev));
    assert_eq!(a.scene.time.now, 0.0);
    a.run(Cmd::X(Ext::Play));
    (0..30).for_each(|_| a.tick(1.0 / 60.0));
    let t = a.scene.time.now;
    assert!((t - 12.0).abs() < 1.6, "half a second at 24 pictures: {t}");
    a.run(Cmd::X(Ext::Play));
    // The timeline by mouse.
    let mut p = Play::new();
    p.app.demo("unit=cube,drop,shelf=Animate,one=0");
    p.step(vec![], Modifiers::NONE);
    p.press("Key Position");
    assert!(!p.app.scene.get(p.app.scene.sel[0]).unwrap().keys.is_empty());
}

#[test]
fn links_between_items() {
    for (k, cmd) in crate::anim::LinkKind::ALL.iter().enumerate() {
        let mut a = fresh("unit=cube,drop,run=New Mesh,tool=curve,pt=-1:0:0,pt=0:0:0,pt=1:0:0,drop,mode=i,one=0,item=3");
        let [one, lead] = a.scene.sel[..] else { panic!("two items") };
        a.run(Cmd::X(Ext::Link(cmd.0)));
        assert!(!a.note.1, "{}: {}", cmd.1, a.note.0);
        let old = a.scene.world(one);
        let l = a.scene.get_mut(lead).unwrap();
        l.pos = Vec3::new(1.0, 2.0, 0.5);
        l.rot = Vec3::new(0.0, 40.0, 12.0);
        l.scl = Vec3::splat(1.5);
        a.scene.follow();
        let new = a.scene.world(one);
        assert_ne!(old, new, "{} follows", cmd.1);
        assert!(new.is_finite());
        if k == 0 {
            assert!(new.w_axis.distance(old.w_axis + Vec3::new(1.0, 2.0, 0.5).extend(0.0)) < 1e-4, "position is carried along");
        }
    }
}

/// A parent scaled to zero has no inverse, so a item linked to it must not get broken numbers.
#[test]
fn a_flat_parent_does_not_break_links() {
    let mut s = Scene::start();
    let g = s.add("Squashed", What::Group);
    let c = s.add("Follower", What::Group);
    let t = s.add("Leader", What::Group);
    s.get_mut(c).unwrap().parent = Some(g);
    s.get_mut(g).unwrap().scl = Vec3::new(0.0, 1.0, 1.0);
    s.get_mut(t).unwrap().pos = Vec3::new(3.0, 0.0, 0.0);
    s.link(c, t, crate::anim::LinkKind::Position);
    s.go_to(0.0);
    assert!(s.items.iter().all(|i| i.pos.is_finite() && i.rot.is_finite() && i.scl.is_finite()));
    let f = std::env::temp_dir().join(format!("odocraft_flat_{}.{}", std::process::id(), crate::io::EXT));
    crate::io::save_scene(&f, &s).unwrap();
    let (b, _) = crate::io::open(&f).unwrap();
    std::fs::remove_file(&f).unwrap();
    assert_eq!(b.items.len(), s.items.len());
}

#[test]
fn instances_follow() {
    let mut a = fresh("unit=cube,drop,mode=i,one=0,run=Instance");
    let k = a.scene.sel[0];
    assert!(matches!(a.scene.get(k).unwrap().what, What::Instance(_)));
    a.demo("mode=p,one=0,run=Triple");
    assert_eq!(a.scene.shape(k).unwrap().0.polys.len(), 12, "a change of the original shows in the instance");
    // Without the original the instance keeps the shape.
    let first = a.scene.items[0].id;
    a.scene.delete_items(&[first]);
    assert_eq!(a.scene.shape(k).unwrap().0.polys.len(), 12);
}

#[test]
fn scripts() {
    for k in 0..crate::script::SAMPLES.len() {
        let mut a = fresh("shelf=Scripting");
        a.script.text = crate::script::SAMPLES[k].1.into();
        a.run_script();
        let bad: Vec<_> = a.script.out.iter().filter(|o| o.1).collect();
        assert!(bad.is_empty(), "{}: {bad:?}", crate::script::SAMPLES[k].0);
        assert!(a.scene.mesh().unwrap().polys.len() > 30, "{}", crate::script::SAMPLES[k].0);
        sound(&a, "script");
        a.run(Cmd::Undo);
        assert!(a.scene.mesh().unwrap().polys.is_empty(), "one step undoes a script");
    }
    for bad in ["cube(", "tool(\"Nothing\");", "tool(\"Cube\", #{ \"Colour\": 1 });", "loop { }", "run(\"xyz\");"] {
        let mut a = fresh("unit=cube,drop");
        a.script.text = bad.into();
        a.run_script();
        assert!(a.script.out.iter().any(|o| o.1), "{bad} should be refused");
        assert_eq!(a.scene.mesh().unwrap().polys.len(), 6, "{bad} leaves the scene alone");
    }
}

/// A colour that a script computes as not-a-number is not put into the material.
#[test]
fn a_script_cannot_put_a_broken_colour_in_the_scene() {
    let mut a = fresh("unit=cube,drop");
    a.script.text = "material(\"Base Material\", 0.0/0.0, 0, 0);".into();
    a.run_script();
    assert!(a.script.out.iter().all(|o| !o.1), "{:?}", a.script.out);
    assert!(a.scene.materials.iter().all(|m| m.diff_col.iter().all(|c| c.is_finite())));
    let f = std::env::temp_dir().join(format!("odocraft_colour_{}.{}", std::process::id(), crate::io::EXT));
    crate::io::save_scene(&f, &a.scene).unwrap();
    let back = crate::io::open(&f);
    std::fs::remove_file(&f).unwrap();
    assert!(back.is_ok());
}

#[test]
fn scenes_survive_a_file() {
    let mut a = fresh("unit=cube,drop,run=Atlas Map,run=New Texture,tool=skeleton,pt=0:-0.5:0,pt=0:0.5:0,drop,run=Bind Mesh,mode=i,one=0,run=Key All,time=20,run=Key All,run=Instance,run=Store Pose");
    a.scene.go_to(0.0);
    let f = std::env::temp_dir().join(format!("odocraft_{}.{}", std::process::id(), crate::io::EXT));
    crate::io::save_scene(&f, &a.scene).unwrap();
    let (b, _) = crate::io::open(&f).unwrap();
    let o = f.with_extension("obj");
    crate::io::save_obj(&o, &a.scene).unwrap();
    let (c, _) = crate::io::open(&o).unwrap();
    let left: Vec<_> = std::fs::read_dir(f.parent().unwrap()).unwrap().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().contains(&format!("odocraft_{}", std::process::id()))).collect();
    left.iter().for_each(|p| std::fs::remove_file(p).unwrap());
    let s = |s: &Scene| serde_json::to_value(s).unwrap();
    assert!(s(&a.scene) == s(&b), "the same scene comes back");
    assert_eq!((b.images.len(), b.poses.len()), (1, 1));
    assert!(c.items.iter().filter_map(|i| i.mesh()).any(|m| m.has_uv()), "OBJ keeps the texture map");
}

#[test]
fn texture_map_by_mouse() {
    let mut p = Play::new();
    p.app.demo("unit=cube,drop,shelf=Uv");
    p.step(vec![], Modifiers::NONE);
    p.app.press(crate::menu::by_name("Atlas Map").unwrap());
    p.step(vec![], Modifiers::NONE);
    assert!(p.mesh().has_uv(), "{:?}", p.app.note);
    let old: Vec<_> = p.mesh().polys.iter().map(|q| q.uvs().unwrap()).collect();
    // Pick one field on the flat side and move it.
    let v = p.app.view_at;
    let at = |x: f32, y: f32| (v.left() - v.width() * (1.0 - x), v.top() + v.height() * y);
    p.click(at(0.25, 0.5), Modifiers::NONE);
    assert_eq!(p.mesh().sel_p.len(), 1, "one polygon picked in the flat view");
    p.press("Move");
    p.drag(at(0.25, 0.5), at(0.35, 0.55), Modifiers::NONE);
    let new: Vec<_> = p.mesh().polys.iter().map(|q| q.uvs().unwrap()).collect();
    assert_eq!(old.iter().zip(&new).filter(|(a, b)| a != b).count(), 1, "only the picked one moves");
    assert!(p.mesh().pos.iter().all(|v| v.abs().max_element() < 0.51), "the shape stays");
}

/// Pens by mouse: clicking puts points, dragging a point moves it, the shape follows.
#[test]
fn pens_by_mouse() {
    let mut p = Play::new();
    p.app.start_tool(Kind::Pen);
    let v = p.app.view_at;
    let at = |x: f32, y: f32| (v.left() + v.width() * x, v.top() + v.height() * y);
    for (x, y) in [(0.35, 0.55), (0.6, 0.5), (0.65, 0.7), (0.4, 0.75)] {
        p.click(at(x, y), Modifiers::NONE);
    }
    assert_eq!(p.mesh().polys.len(), 1);
    assert_eq!(p.mesh().polys[0].v.len(), 4);
    let old = p.mesh().pos.clone();
    p.drag(at(0.65, 0.7), at(0.7, 0.8), Modifiers::NONE);
    assert_eq!(p.mesh().pos.len(), 4, "a point is moved, not added");
    assert_eq!(old.iter().zip(&p.mesh().pos).filter(|(a, b)| a != b).count(), 1);
    p.key(Key::Q, Modifiers::NONE);
    crate::play::sound(p.mesh(), "pen");
}

#[test]
fn quantity_of_eyes() {
    // The three headset pictures come out in the right shape.
    for (wide, k) in [(1u8, 2.0f32), (2, 1.0)] {
        let mut a = fresh("unit=cube,drop");
        a.scene.render.samples = 1;
        a.scene.render.w = 64;
        a.render_as(wide);
        let j = a.job.take().unwrap();
        assert!((j.shared.w as f32 / j.shared.h as f32 - k).abs() < 0.05, "{} x {}", j.shared.w, j.shared.h);
    }
}
