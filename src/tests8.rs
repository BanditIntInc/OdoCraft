//! The Duplicate tab: its rows and corners, and everything its tools can make: geometry, instances, replicators, moved parts.
use crate::app::*;
use crate::cmds::Ext;
use crate::dup;
use crate::mesh::*;
use crate::play::{Play, sound};
use crate::scene::{Scene, What};
use crate::shelf::LeftTab;
use crate::tools::*;
use eframe::egui::{Key as K, Modifiers};
use glam::{Mat4, Vec3};

const NONE: Modifiers = Modifiers::NONE;

fn app(demo: &str) -> App {
    let mut a = App::new(Default::default(), None);
    a.demo(demo);
    a
}
fn cube() -> App {
    app("unit=cube,drop")
}
/// A cube of 1 m and, 5 m to the right, a second one in the same mesh.
fn pair() -> App {
    let mut a = cube();
    with(&mut a, Cmd::Tool(Kind::Array), &[("nx", 2.0), ("nz", 1.0), ("ox", 5.0)]);
    a.run(Cmd::Drop);
    a
}
/// Starts a tool, gives it settings and applies it.
fn with(a: &mut App, c: Cmd, set: &[(&str, f32)]) {
    a.press(c);
    assert!(a.sess.is_some(), "{} did not start: {}", c.label(), a.note.0);
    a.begin();
    set.iter().for_each(|(k, v)| a.sess.as_mut().unwrap().params.set(k, *v));
    a.refresh();
}
fn faces(a: &App) -> usize {
    a.scene.mesh().unwrap().polys.len()
}
fn count(a: &App, f: impl Fn(&What) -> bool) -> usize {
    a.scene.items.iter().filter(|i| f(&i.what)).count()
}
fn middle(m: &Mesh, v: impl Iterator<Item = usize>) -> Vec3 {
    let l: Vec<u32> = v.map(|v| v as u32).collect();
    m.bounds(&l).map(|(a, b)| (a + b) * 0.5).unwrap()
}
fn near(a: Vec3, b: [f32; 3]) -> bool {
    a.distance(Vec3::from(b)) < 2e-3
}
/// The middle of a whole item in the scene.
fn place(s: &Scene, id: u32) -> Vec3 {
    let (a, b) = s.shape(id).unwrap().0.bounds_all().unwrap();
    s.world(id).transform_point3((a + b) * 0.5)
}
fn last(a: &App) -> u32 {
    a.scene.items.last().unwrap().id
}

#[test]
fn rows_like_the_picture() {
    let mut p = Play::cube();
    p.high = 1100.0;
    p.step(vec![], NONE);
    p.press_side("Duplicate");
    let want = [
        "Radial Sweep", "Bridge", "Curve Extrude", "Clone", "Curve Clone", "Scatter Clone", "Array", "Radial Array", "Mirror", "Symmetrize", "Mesh Paint", "Tack Tool", "Paste", "Duplicate Hierarchy",
    ];
    let y: Vec<f32> = want.iter().map(|n| p.spot(n).1).collect();
    assert!(y.windows(2).all(|w| w[0] < w[1]), "not in the order of the picture: {y:?}");
    // Nothing selected: these are grey and say what is missing.
    p.app.run(Cmd::SelNone);
    for n in ["Radial Sweep", "Bridge", "Curve Extrude", "Tack Tool"] {
        p.press(n);
        assert!(p.app.sess.is_none() && p.app.note.1, "{n}: {}", p.app.note.0);
    }
    p.app.run(Cmd::SelAll);
    assert!(p.app.usable(Cmd::Tool(Kind::CurveExtrude)) && p.app.usable(Cmd::Tool(Kind::RadialSweep)));
    // Without anything copied the paste tool says so.
    p.press("Paste");
    assert!(p.app.sess.is_none() && p.app.note.1);
}

#[test]
fn corners_hold_more() {
    let mut p = Play::cube();
    p.high = 1100.0;
    p.step(vec![], NONE);
    p.press_side("Duplicate");
    let l: usize = dup::shared().iter().map(Vec::len).sum();
    assert_eq!(l, 4 + 3 + 16 + 4 + 4 + 4 + 3 + 3);
    for l in dup::shared() {
        let mut shown = l[0].label();
        for c in l[1..].iter().chain([&l[0]]) {
            p.app.run(Cmd::SelAll);
            p.press(&format!("More like {shown}"));
            p.press(&c.label());
            assert!(p.app.on(*c), "{} from the corner of {shown}: {}", c.label(), p.app.note.0);
            shown = c.label();
            p.spot(&format!("More like {shown}"));
            p.key(K::Q, NONE);
        }
    }
}

#[test]
fn arrays() {
    let mut a = cube();
    // The start of the original: two by one by two, a metre apart.
    with(&mut a, Cmd::Tool(Kind::Array), &[]);
    assert_eq!(faces(&a), 24);
    let (lo, hi) = a.scene.mesh().unwrap().bounds_all().unwrap();
    assert!(near(hi - lo, [2.0, 1.0, 2.0]));
    let mut a = cube();
    // With Between the offset is the whole way.
    with(&mut a, Cmd::Tool(Kind::Array), &[("nx", 5.0), ("nz", 1.0), ("ox", 8.0), ("between", 1.0)]);
    let (lo, hi) = a.scene.mesh().unwrap().bounds_all().unwrap();
    assert!((hi.x - lo.x - 9.0).abs() < 1e-3 && faces(&a) == 30);
    // Turned and sized copies stay round their own middle.
    let mut a = cube();
    with(&mut a, Cmd::Tool(Kind::Array), &[("nz", 1.0), ("ox", 4.0), ("ry", 45.0), ("sx", 0.5), ("sy", 0.5), ("sz", 0.5)]);
    let m = a.scene.mesh().unwrap();
    let c = middle(m, 8..16);
    assert!((c.x - 4.0).abs() < 1e-3, "{c}");
    let (lo, hi) = m.bounds(&(8..16).collect::<Vec<u32>>()).unwrap();
    assert!(((hi.x - lo.x) - 0.5f32.sqrt()).abs() < 1e-3);
    sound(m, "array");
    // Jitter never moves a copy further than it says.
    let mut a = cube();
    with(&mut a, Cmd::Tool(Kind::Array), &[("nx", 4.0), ("nz", 1.0), ("ox", 3.0), ("jx", 0.5)]);
    let m = a.scene.mesh().unwrap();
    let off: Vec<f32> = (1..4).map(|i| middle(m, i * 8..i * 8 + 8).x - i as f32 * 3.0).collect();
    assert!(off.iter().all(|x| x.abs() <= 0.5) && off.iter().any(|x| x.abs() > 0.01), "{off:?}");
}

#[test]
fn instances_and_replicators() {
    for (name, n) in [("Instance Array", 3), ("Instance Clone", 1), ("Instance Radial Array", 7), ("Instance Mirror", 1), ("Instance Scatter", 8)] {
        let mut a = cube();
        let of = a.active().unwrap();
        with(&mut a, Cmd::preset(name), &[]);
        assert_eq!(count(&a, |w| matches!(w, What::Instance(o) if *o == of)), n, "{name}");
        assert_eq!(faces(&a), 6, "{name} leaves the mesh alone");
        a.run(Cmd::Undo);
        assert_eq!(count(&a, |w| matches!(w, What::Instance(_))), 0, "{name} is undone");
    }
    for (name, n) in [("Replica Array", 3), ("Replica Clone", 1), ("Replica Radial Array", 7), ("Replica Mirror", 1), ("Replica Scatter", 8)] {
        let mut a = cube();
        with(&mut a, Cmd::preset(name), &[]);
        let id = last(&a);
        assert!(matches!(&a.scene.get(id).unwrap().what, What::Replica(_, at) if at.len() == n), "{name}");
        let (m, _) = a.scene.shape(id).unwrap();
        assert_eq!(m.polys.len(), n * 6, "{name}");
        sound(&m, name);
    }
    // The same places, whatever is made there.
    let (mut a, mut b, mut c) = (cube(), cube(), cube());
    let set = [("count", 3.0), ("cx", 4.0), ("end", 90.0)];
    with(&mut a, Cmd::Tool(Kind::RadialArray), &set);
    with(&mut b, Cmd::preset("Instance Radial Array"), &set);
    with(&mut c, Cmd::preset("Replica Radial Array"), &set);
    let real = a.scene.mesh().unwrap();
    let shown = c.scene.shape(last(&c)).unwrap().0;
    let inst: Vec<u32> = b.scene.items.iter().filter(|i| matches!(i.what, What::Instance(_))).map(|i| i.id).collect();
    for i in 0..2 {
        let want = middle(real, (i + 1) * 8..(i + 2) * 8);
        assert!(place(&b.scene, inst[i]).distance(want) < 2e-3);
        assert!(middle(&shown, i * 8..(i + 1) * 8).distance(want) < 2e-3);
    }
    // A mirrored picture faces outward.
    let mut a = cube();
    with(&mut a, Cmd::preset("Replica Mirror"), &[("cx", 2.0)]);
    let m = a.scene.shape(last(&a)).unwrap().0;
    let c = middle(&m, 0..8);
    assert!(near(c, [4.0, 0.0, 0.0]) || (c.x - 4.0).abs() < 1e-3);
    for p in &m.polys {
        let q = p.v.iter().map(|v| m.pos[*v as usize]).sum::<Vec3>() / p.v.len() as f32;
        assert!(newell(p.v.iter().map(|v| m.pos[*v as usize])).dot(q - c) > 0.0);
    }
}

#[test]
fn replicators_follow_and_survive() {
    let mut a = cube();
    let of = a.active().unwrap();
    with(&mut a, Cmd::preset("Replica Array"), &[]);
    a.run(Cmd::Drop);
    let id = last(&a);
    // It shows every change of the original.
    a.demo("run=Subdivide Faceted");
    assert_eq!(a.scene.shape(id).unwrap().0.polys.len(), 3 * faces(&a));
    // Saved and read back.
    let p = std::env::temp_dir().join("odocraft-test8.mcraft");
    crate::io::save_scene(&p, &a.scene).unwrap();
    let back = crate::io::open(&p).unwrap().0;
    std::fs::remove_file(&p).unwrap();
    assert_eq!(back.shape(id).unwrap().0.pos, a.scene.shape(id).unwrap().0.pos);
    // An instance of a replicator shows the same, and both outlive the original.
    let twin = a.scene.add("Twin", What::Instance(id));
    let n = a.scene.shape(id).unwrap().0.polys.len();
    assert_eq!(a.scene.shape(twin).unwrap().0.polys.len(), n);
    let mut b = a.scene.clone();
    b.delete_items(&[id]);
    assert!(matches!(b.get(twin).unwrap().what, What::Replica(..)));
    assert_eq!(b.shape(twin).unwrap().0.polys.len(), n);
    a.scene.delete_items(&[of]);
    assert!(matches!(a.scene.get(id).unwrap().what, What::Mesh(_)));
    assert_eq!(a.scene.shape(twin).unwrap().0.polys.len(), n);
}

#[test]
fn parts_move_to_their_places() {
    // Two cubes 5 m apart move to 2 m apart; nothing new is made.
    let mut a = pair();
    with(&mut a, Cmd::preset("Transform Array"), &[("nx", 2.0), ("nz", 1.0), ("ox", 2.0)]);
    let m = a.scene.mesh().unwrap();
    assert_eq!(m.polys.len(), 12);
    let d = middle(m, 8..16) - middle(m, 0..8);
    assert!(near(d, [2.0, 0.0, 0.0]), "{d}");
    // Onto a ring.
    let mut a = pair();
    with(&mut a, Cmd::preset("Transform Radial Array"), &[("cx", 2.0)]);
    let m = a.scene.mesh().unwrap();
    let (p, q) = (middle(m, 0..8), middle(m, 8..16));
    assert!((p.x - 0.0).abs() < 1e-3 && (q.x - 4.0).abs() < 2e-3, "{p} {q}");
    // One part alone cannot be spread.
    let mut a = cube();
    with(&mut a, Cmd::preset("Transform Scatter"), &[]);
    assert!(a.note.1 && faces(&a) == 6);
}

#[test]
fn copies_over_the_limit_say_so() {
    let mut a = cube();
    with(&mut a, Cmd::preset("Instance Scatter"), &[("count", 6000.0)]);
    assert!(a.note.1, "{}", a.note.0);
    assert_eq!(count(&a, |w| matches!(w, What::Instance(_))), 0);
}

#[test]
fn transform_array_moves_every_part_or_says_why() {
    // Six cubes in a row, a metre apart.
    let row = || {
        let mut a = cube();
        with(&mut a, Cmd::Tool(Kind::Array), &[("nx", 6.0), ("nz", 1.0), ("ox", 5.0)]);
        a.run(Cmd::Drop);
        a
    };
    // Two by one by two makes four places, which cannot take six parts: the tool says so and leaves them be.
    let mut a = row();
    with(&mut a, Cmd::preset("Transform Array"), &[("nx", 2.0), ("ny", 1.0), ("nz", 2.0), ("ox", 1.0), ("oy", 1.0), ("oz", 1.0)]);
    assert!(a.note.1, "{}", a.note.0);
    let (lo, hi) = a.scene.mesh().unwrap().bounds_all().unwrap();
    assert!(near(hi - lo, [26.0, 1.0, 1.0]), "{}", hi - lo);
    // Three by two by one makes six places: every part moves and the row closes up into a grid.
    let mut a = row();
    with(&mut a, Cmd::preset("Transform Array"), &[("nx", 3.0), ("ny", 2.0), ("nz", 1.0), ("ox", 1.0), ("oy", 1.0), ("oz", 1.0)]);
    assert!(!a.note.1, "{}", a.note.0);
    let (lo, hi) = a.scene.mesh().unwrap().bounds_all().unwrap();
    assert!(near(hi - lo, [3.0, 2.0, 1.0]), "{}", hi - lo);
}

#[test]
fn along_a_clicked_path() {
    let click = |a: &mut App, l: &[[f32; 3]]| {
        a.begin();
        a.sess.as_mut().unwrap().pts = l.iter().map(|p| Vec3::from(*p)).collect();
        a.refresh();
    };
    let l = [[3.0, 0.0, 0.0], [6.0, 0.0, 0.0], [6.0, 0.0, 4.0]];
    // Pen: one copy at every click.
    let mut a = cube();
    a.press(Cmd::preset("Pen Clone"));
    click(&mut a, &l);
    let m = a.scene.mesh().unwrap();
    assert_eq!(m.polys.len(), 24);
    (0..3).for_each(|i| assert!(middle(m, (i + 1) * 8..(i + 2) * 8).distance(Vec3::from(l[i])) < 2e-3));
    // Curves: as many as the steps say, from the first click to the last.
    for name in ["Curve Clone", "Bezier Clone", "B-Spline Clone"] {
        let mut a = cube();
        let c = Cmd::all().into_iter().find(|c| c.label() == name).unwrap();
        a.press(c);
        assert_eq!(a.sess.as_ref().unwrap().params.i("count"), 24);
        a.sess.as_mut().unwrap().params.set("count", 5.0);
        click(&mut a, &l);
        let m = a.scene.mesh().unwrap();
        assert_eq!(m.polys.len(), 36, "{name}");
        assert!(middle(m, 8..16).distance(Vec3::from(l[0])) < 2e-2 && middle(m, 40..48).distance(Vec3::from(l[2])) < 2e-2, "{name}");
        sound(m, name);
    }
    let mut a = cube();
    a.press(Cmd::preset("Pen Instance"));
    click(&mut a, &l);
    assert_eq!(count(&a, |w| matches!(w, What::Instance(_))), 3);
    let mut a = pair();
    a.press(Cmd::preset("Transform Pen"));
    click(&mut a, &l[..2]);
    let m = a.scene.mesh().unwrap();
    assert!(m.polys.len() == 12 && near(middle(m, 0..8), l[0]) && near(middle(m, 8..16), l[1]));
    // A side drawn out along the path.
    for name in ["Curve Extrude", "Bezier Extrude", "B-Spline Extrude", "Pen Extrude"] {
        let mut a = cube();
        a.run(Cmd::Mode(Mode::Poly));
        let id = a.active().unwrap();
        let mut m = (**a.scene.mesh().unwrap()).clone();
        m.clear_sel();
        m.sel_p = vec![0];
        a.scene.set_mesh(id, m);
        let c = Cmd::all().into_iter().find(|c| c.label() == name).unwrap();
        a.press(c);
        click(&mut a, &[[0.0, 0.5, 0.0], [0.0, 2.0, 0.0], [2.0, 3.0, 0.0]]);
        assert!(faces(&a) > 6, "{name}: {}", a.note.0);
        sound(a.scene.mesh().unwrap(), name);
    }
}

#[test]
fn scattering() {
    let mut a = cube();
    with(&mut a, Cmd::Tool(Kind::Scatter), &[]);
    let m = a.scene.mesh().unwrap();
    assert_eq!(m.polys.len(), 54, "the original and eight copies");
    for i in 1..9 {
        let c = middle(m, i * 8..i * 8 + 8) - middle(m, 0..8);
        assert!(c.abs().max_element() <= 1.0001, "{c}");
    }
    let was = m.pos.clone();
    a.sess.as_mut().unwrap().params.set("seed", 9.0);
    a.refresh();
    assert!(a.scene.mesh().unwrap().pos != was, "another seed, other places");
    // On the surface of the rest of the mesh.
    let mut a = pair();
    let id = a.active().unwrap();
    let mut m = (**a.scene.mesh().unwrap()).clone();
    m.clear_sel();
    m.sel_p = (6..12).collect();
    a.scene.set_mesh(id, m);
    a.run(Cmd::Mode(Mode::Poly));
    with(&mut a, Cmd::Tool(Kind::Scatter), &[("on", 1.0), ("count", 20.0)]);
    assert_eq!(faces(&a), 12 + 120);
    sound(a.scene.mesh().unwrap(), "scatter");
}

#[test]
fn whole_items() {
    // In item mode the same tools copy items.
    let mut a = cube();
    a.run(Cmd::Mode(Mode::Item));
    with(&mut a, Cmd::Tool(Kind::Array), &[]);
    assert_eq!(count(&a, |w| matches!(w, What::Mesh(_))), 4);
    assert_eq!(a.scene.items.iter().filter_map(|i| i.mesh()).map(|m| m.polys.len()).max(), Some(6));
    let mut a = cube();
    a.run(Cmd::Mode(Mode::Item));
    with(&mut a, Cmd::preset("Instance Array"), &[]);
    a.run(Cmd::Drop);
    // Items that are there already are spread, and turning a setting back does not add up.
    let l: Vec<u32> = a.scene.items.iter().filter(|i| matches!(i.what, What::Mesh(_) | What::Instance(_))).map(|i| i.id).collect();
    a.scene.sel = l.clone();
    with(&mut a, Cmd::preset("Transform Array"), &[("nx", 4.0), ("nz", 1.0), ("ox", 3.0)]);
    let x = |a: &App| l.iter().map(|i| place(&a.scene, *i)).collect::<Vec<_>>();
    let one = x(&a);
    for (i, p) in one.iter().enumerate() {
        assert!(near(*p - one[0], [3.0 * i as f32, 0.0, 0.0]), "{one:?}");
    }
    a.refresh();
    assert!(x(&a).iter().zip(&one).all(|(a, b)| a.distance(*b) < 1e-3));
    a.run(Cmd::Undo);
    assert!(x(&a) != one);
}

#[test]
fn paste_tool() {
    let mut a = cube();
    a.run(Cmd::Copy);
    // It starts where it was copied; the middle of the underside is held.
    a.left = LeftTab::Duplicate;
    with(&mut a, Cmd::Tool(Kind::Paste), &[]);
    let m = a.scene.mesh().unwrap();
    assert_eq!(m.polys.len(), 12);
    assert!(middle(m, 8..16).distance(middle(m, 0..8)) < 1e-3);
    let mut a = cube();
    a.run(Cmd::Copy);
    with(&mut a, Cmd::Tool(Kind::Paste), &[("cx", 4.0), ("cy", 1.0), ("cz", 0.0), ("sx", 2.0)]);
    let m = a.scene.mesh().unwrap();
    let (lo, hi) = m.bounds(&(8..16).collect::<Vec<u32>>()).unwrap();
    assert!(near(lo, [3.0, 1.0, -0.5]) && near(hi, [5.0, 2.0, 0.5]), "{lo} {hi}");
    assert_eq!(m.sel_p.len(), 6, "what was pasted is selected");
    // And with the mouse.
    let mut p = Play::cube();
    p.app.run(Cmd::Copy);
    p.press_side("Duplicate");
    p.press("Paste");
    let at = p.at(Vec3::new(2.0, 0.0, 1.0));
    p.click(at, NONE);
    assert_eq!(p.mesh().polys.len(), 12);
    sound(p.mesh(), "paste");
}

#[test]
fn tack() {
    // The second cube is set on top of the first one, its left side down.
    let mut a = pair();
    a.run(Cmd::Mode(Mode::Poly));
    let id = a.active().unwrap();
    let mut m = (**a.scene.mesh().unwrap()).clone();
    let top = m.bounds_all().unwrap().1.y;
    let left = (6..12u32).find(|p| m.polys[*p as usize].v.iter().all(|v| (m.pos[*v as usize].x - 4.5).abs() < 1e-3)).unwrap();
    m.clear_sel();
    m.sel_p = vec![left];
    a.scene.set_mesh(id, m);
    a.press(Cmd::Tool(Kind::Tack));
    a.begin();
    a.sess.as_mut().unwrap().pts = vec![Vec3::new(0.1, top, 0.2)];
    a.refresh();
    let m = a.scene.mesh().unwrap();
    let (lo, hi) = m.bounds(&(8..16).collect::<Vec<u32>>()).unwrap();
    assert_eq!(m.polys.len(), 12);
    assert!(near(lo, [-0.4, top, -0.3]) && near(hi, [0.6, top + 1.0, 0.7]), "{lo} {hi}");
    sound(m, "tack");
    assert!(!a.note.1, "{}", a.note.0);
    // As a copy, the original stays.
    a.sess.as_mut().unwrap().params.set("copy", 1.0);
    a.refresh();
    let m = a.scene.mesh().unwrap();
    assert!(m.polys.len() == 18 && (middle(m, 8..16).x - 5.0).abs() < 1e-3);
    // With the mouse, twice: it sits where the last click was.
    let mut p = Play::new();
    p.app = a;
    p.app.run(Cmd::Undo);
    p.app.demo("run=Fit All");
    p.step(vec![], NONE);
    if p.app.sess.is_none() {
        p.app.press(Cmd::Tool(Kind::Tack));
    }
    for x in [-0.2, 0.2] {
        let at = p.at(Vec3::new(x, top, 0.1));
        p.click(at, NONE);
        let c = middle(p.mesh(), 8..16);
        assert!(p.mesh().polys.len() == 12 && (c.x - x).abs() < 0.05 && (c.y - top - 0.5).abs() < 0.01, "{c} {}", p.app.note.0);
    }
}

#[test]
fn duplicates_of_items() {
    let mut a = cube();
    let top = a.active().unwrap();
    let child = a.scene.add("Child", What::Mesh(a.scene.mesh().unwrap().clone()));
    let twin = a.scene.add("Twin", What::Instance(child));
    a.scene.get_mut(child).unwrap().parent = Some(top);
    a.scene.get_mut(twin).unwrap().parent = Some(child);
    a.scene.sel = vec![top];
    let n = a.scene.items.len();
    // The buttons of the tab mean items even while polygons are edited.
    a.run(Cmd::Mode(Mode::Poly));
    a.left = LeftTab::Duplicate;
    a.press(Cmd::Duplicate);
    assert_eq!(a.scene.items.len(), n + 1);
    a.run(Cmd::Undo);
    assert_eq!(a.scene.items.len(), n);
    a.scene.sel = vec![top];
    a.press(Cmd::X(Ext::DupTree));
    assert_eq!(a.scene.items.len(), n + 3);
    let new = a.scene.sel[0];
    let kid = a.scene.items.iter().find(|i| i.parent == Some(new)).unwrap();
    let low = a.scene.items.iter().find(|i| i.parent == Some(kid.id)).unwrap();
    assert!(matches!(low.what, What::Instance(o) if o == kid.id), "the copied instance shows the copied mesh");
    assert_eq!(a.scene.world(new), Mat4::IDENTITY * a.scene.world(top));
}
