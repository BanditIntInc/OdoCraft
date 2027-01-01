//! Selecting: the space key, every row of the Select tab, its windows, and the ways of picking.
use crate::app::*;
use crate::cmds::Ext;
use crate::mesh::*;
use crate::play::{Play, ctrl};
use crate::scene::What;
use crate::select::*;
use crate::way::{self, LoopRule, Plane};
use eframe::egui::{Event, Key as K, Modifiers};
use glam::{Vec2, Vec3};

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;

/// A cube of 1 m with four by four squares on every side.
fn block() -> App {
    let mut a = App::new(Default::default(), None);
    a.demo("unit=cube,drop,run=Subdivide Faceted,run=Subdivide Faceted");
    assert_eq!(a.scene.mesh().unwrap().polys.len(), 96);
    a
}
fn put(a: &mut App, f: impl FnOnce(&mut Mesh)) {
    let id = a.scene.active().unwrap();
    let mut m = (**a.scene.mesh().unwrap()).clone();
    f(&mut m);
    a.scene.set_mesh(id, m);
}
fn got(a: &App) -> [usize; 3] {
    let m = a.scene.mesh().unwrap();
    [m.sel_v.len(), m.sel_e.len(), m.sel_p.len()]
}
fn is(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}
/// The edge between two places.
fn edge(m: &Mesh, a: [f32; 3], b: [f32; 3]) -> E {
    let f = |p: [f32; 3]| m.pos.iter().position(|q| q.distance(Vec3::from(p)) < 1e-4).expect("a corner") as u32;
    ek(f(a), f(b))
}

#[test]
fn space_goes_round() {
    let mut p = Play::cube();
    assert_eq!(p.app.mode, Mode::Poly);
    for m in [Mode::Vert, Mode::Edge, Mode::Poly, Mode::Vert] {
        p.key(K::Space, NONE);
        assert_eq!(p.app.mode, m);
    }
    // The buttons at the top and the key work together.
    p.press("Edges");
    p.key(K::Space, NONE);
    assert_eq!(p.app.mode, Mode::Poly);
    // A tool is put away first and the kind of part stays.
    p.key(K::W, NONE);
    assert!(p.app.sess.is_some());
    p.key(K::Space, NONE);
    assert!(p.app.sess.is_none() && p.app.mode == Mode::Poly);
    p.key(K::Space, NONE);
    assert_eq!(p.app.mode, Mode::Vert);
    // Items and back to what it was.
    p.key(K::Space, SHIFT);
    assert_eq!(p.app.mode, Mode::Item);
    p.key(K::Space, SHIFT);
    assert_eq!(p.app.mode, Mode::Vert);
    // From items the plain key goes on with parts.
    p.key(K::Space, SHIFT);
    p.key(K::Space, NONE);
    assert_eq!(p.app.mode, Mode::Edge);
    // What is selected of each kind stays with it.
    put(&mut p.app, |m| m.sel_p = vec![2]);
    for _ in 0..3 {
        p.key(K::Space, NONE);
    }
    assert_eq!(p.mesh().sel_p, [2]);
}

#[test]
fn space_is_a_letter_in_a_name() {
    let mut p = Play::cube();
    p.press_side("Select");
    put(&mut p.app, |m| m.sel_p = vec![2]);
    p.press("Assign Selection Set...");
    assert!(p.app.how.ask.is_some());
    p.step(vec![], NONE);
    p.step(vec![Event::Text("My".into())], NONE);
    p.key(K::Space, NONE);
    p.step(vec![Event::Text(" side".into())], NONE);
    assert_eq!(p.app.mode, Mode::Poly);
    p.press("OK");
    assert!(p.app.how.ask.is_none());
    assert_eq!(p.mesh().sets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["My side"]);
}

#[test]
fn rows_are_pressed_by_mouse() {
    let mut p = Play::cube();
    p.high = 1100.0;
    p.step(vec![], NONE);
    p.press_side("Select");
    let all: Vec<String> = blocks().into_iter().flatten().map(|c| c.label()).collect();
    assert_eq!(all.len(), 31);
    for n in all.iter().map(|s| s.as_str()).chain(["Shortest Path", "Mesh Cleanup...", "New Mesh", "Move", "Rotate", "Scale", "Transform"]) {
        p.spot(n);
    }
    let dim = |p: &Play, c: Cmd| !p.app.usable(c);
    use Cmd::X;
    let list = [Cmd::Connected, Cmd::Grow, Cmd::Shrink, X(Ext::CloseLoop), Cmd::Loop, Cmd::LoopNext, Cmd::LoopPrev, Cmd::Ring, X(Ext::More), X(Ext::Between), X(Ext::Shortest), X(Ext::SetUse), X(Ext::SetDelete)];
    for c in list {
        assert!(dim(&p, c), "{} without a selection", c.label());
    }
    p.press("All");
    assert_eq!(p.mesh().sel_p.len(), 6);
    p.press("Invert");
    assert_eq!(p.mesh().sel_p.len(), 0);
    put(&mut p.app, |m| m.sel_p = vec![0]);
    p.step(vec![], NONE);
    assert!(!dim(&p, Cmd::Grow));
    p.press("Grow");
    assert_eq!(p.mesh().sel_p.len(), 5);
    p.press("Less");
    p.press("Connected");
    assert_eq!(p.mesh().sel_p.len(), 6);
    p.press("Convert");
    p.press(&Cmd::Convert(Mode::Edge).label());
    assert!(p.app.mode == Mode::Edge && p.mesh().sel_e.len() == 12);
    // The other falloffs are behind the small corner.
    p.press("More Falloff Selections");
    p.press("Select Falloff - Radial");
    assert_eq!(p.app.how.way, Some(Way::Fall(1)));
    p.press("Select Falloff - Radial");
    assert_eq!(p.app.how.way, None);
    // The box beside the shortest path, and the two lists.
    p.press("Shortest Path to Every Added Part");
    assert!(p.app.how.path);
    p.press("Lazy Selection");
    assert!(p.app.how.lazy);
    p.press("Lazy Selection");
    assert!(!p.app.how.lazy);
}

#[test]
fn corner_menu_in_a_low_window() {
    let mut p = Play::cube();
    p.press_side("Select");
    p.press("More Falloff Selections");
    p.press("Select Falloff - Radial");
    assert_eq!(p.app.how.way, Some(Way::Fall(1)));
}

#[test]
fn keys_of_the_tab() {
    let mut p = Play::cube();
    p.key(K::A, Modifiers { alt: true, shift: true, ..NONE });
    assert_eq!(p.mesh().sel_p.len(), 6);
    p.key(K::ArrowDown, NONE);
    assert!(p.mesh().sel_p.len() < 6);
    put(&mut p.app, |m| m.sel_p.clear());
    // Nothing is selected on the one body there is, so all of it is taken or none.
    p.key(K::OpenCurlyBracket, SHIFT);
    p.key(K::Num1, NONE);
    let (a, b) = {
        let m = p.mesh();
        let f = |q: Vec3| m.pos.iter().position(|p| p.distance(q) < 1e-4).unwrap() as u32;
        (f(Vec3::splat(-0.5)), f(Vec3::splat(0.5)))
    };
    put(&mut p.app, |m| m.sel_v = vec![a, b]);
    p.key(K::G, SHIFT);
    assert_eq!(p.mesh().sel_v.len(), 4, "three edges lie between opposite corners");
}

#[test]
fn loops_close() {
    // The rim of the top: everything on the top is inside.
    let mut a = block();
    let top = |p: Vec3| is(p.y, 0.5);
    let rim = move |p: Vec3| top(p) && (is(p.x.abs(), 0.5) || is(p.z.abs(), 0.5));
    let at = |m: &Mesh, v: u32| m.pos[v as usize];
    a.run(Cmd::Mode(Mode::Edge));
    put(&mut a, |m| m.sel_e = m.topo().edges.into_iter().filter(|e| rim(at(m, e.0)) && rim(at(m, e.1))).collect());
    assert_eq!(got(&a)[1], 16);
    a.run(Cmd::X(Ext::CloseLoop));
    assert_eq!(got(&a)[1], 40, "all edges of four by four squares");
    a.run(Cmd::Undo);
    assert_eq!(got(&a)[1], 16);
    a.run(Cmd::Mode(Mode::Vert));
    put(&mut a, |m| m.sel_v = (0..m.pos.len() as u32).filter(|v| rim(at(m, *v))).collect());
    a.run(Cmd::X(Ext::CloseLoop));
    assert_eq!(got(&a)[0], 25);
    // A belt of polygons just below the top; two neighbours of it are enough.
    a.run(Cmd::Mode(Mode::Poly));
    let belt: Vec<u32> = {
        let m = a.scene.mesh().unwrap();
        (0..96).filter(|p| is(m.poly_center(*p as usize).y, 0.375)).collect()
    };
    assert_eq!(belt.len(), 16);
    let all = belt.clone();
    put(&mut a, |m| m.sel_p = all);
    a.run(Cmd::X(Ext::CloseLoop));
    assert_eq!(got(&a)[2], 32);
    let pair: Vec<u32> = {
        let m = a.scene.mesh().unwrap();
        let mine = |p: &&u32| is(m.poly_center(**p as usize).z, 0.5) && m.poly_center(**p as usize).x > 0.0;
        belt.iter().filter(mine).copied().collect()
    };
    assert_eq!(pair.len(), 2);
    put(&mut a, |m| m.sel_p = pair);
    a.run(Cmd::X(Ext::CloseLoop));
    assert_eq!(got(&a)[2], 32);
    // Something open closes around nothing, and says so.
    put(&mut a, |m| m.sel_p = vec![belt[0]]);
    a.run(Cmd::X(Ext::CloseLoop));
    assert!(got(&a)[2] == 1 && a.note.1);
}

#[test]
fn loops_with_conditions() {
    let mut a = block();
    a.run(Cmd::Mode(Mode::Edge));
    let m = (**a.scene.mesh().unwrap()).clone();
    // Up the middle of the front.
    let e = edge(&m, [0.0, 0.0, 0.5], [0.0, 0.25, 0.5]);
    let n = |r: LoopRule| way::cond_loop(&m, e, &r).len();
    let r = LoopRule::default;
    assert_eq!(n(r()), 16, "once round the block");
    assert_eq!(n(LoopRule { method: 1, sharp: true, ..r() }), 4, "up to the bends");
    assert_eq!(n(LoopRule { most: 1, ..r() }), 3);
    assert_eq!(n(LoopRule { most: 2, both: false, ..r() }), 3);
    let mut held = m.clone();
    held.sel_e = vec![edge(&m, [-0.25, 0.25, 0.5], [0.0, 0.25, 0.5])];
    let l = [0, 1].map(|start| way::cond_loop(&held, e, &LoopRule { selected: true, both: false, start, ..r() }).len());
    assert_eq!(l.iter().min(), Some(&1), "stops where something is selected");
    // The entry uses the edge selected last; the tool the edge under the pointer.
    put(&mut a, |m| m.sel_e = vec![e]);
    a.run(Cmd::X(Ext::CondLoop));
    assert_eq!(got(&a)[1], 16);
    let mut p = Play::cube();
    p.app.run(Cmd::X(Ext::CondTool));
    assert!(p.app.mode == Mode::Edge && p.app.how.way == Some(Way::Loop));
    p.app.how.rule.method = 1;
    p.step(vec![], NONE);
    let at = p.at(Vec3::new(0.0, 0.5, 0.5));
    p.click(at, NONE);
    assert!(!p.mesh().sel_e.is_empty(), "the clicked edge at least");
    let some = p.mesh().sel_e.len();
    p.click(at, ctrl());
    assert!(p.mesh().sel_e.is_empty(), "Ctrl takes all {some} away again");
    p.key(K::Space, NONE);
    assert!(p.app.how.way.is_none() && p.app.mode == Mode::Edge);
}

#[test]
fn planes_and_bends() {
    let mut a = block();
    let m = (**a.scene.mesh().unwrap()).clone();
    let r = Plane::default;
    assert_eq!(way::coplanar(&m, 0, &r()).len(), 16);
    assert_eq!(way::coplanar(&m, 0, &Plane { connect: 0, ..r() }).len(), 16);
    assert_eq!(way::coplanar(&m, 0, &Plane { angle: 91.0, ..r() }).len(), 80, "all but the far side");
    let mut few = m.clone();
    few.sel_p = way::coplanar(&m, 0, &r())[..3].to_vec();
    assert_eq!(way::coplanar(&few, 0, &Plane { connect: 2, ..r() }).len(), 3);
    a.answer(Ask::Sharp { min: 89.55, max: 180.0 });
    assert!(a.mode == Mode::Edge && got(&a)[1] == 48, "twelve sides of four edges");
    a.answer(Ask::Sharp { min: 100.0, max: 180.0 });
    assert_eq!(got(&a)[1], 0);
    a.answer(Ask::Flat(0.002));
    assert_eq!(got(&a)[1], 6 * 24, "the inner edges of six sides");
    // With polygons selected only between those.
    a.run(Cmd::Mode(Mode::Poly));
    let side = way::coplanar(&m, 0, &r());
    put(&mut a, |m| m.sel_p = side);
    a.answer(Ask::Flat(0.002));
    assert_eq!(got(&a)[1], 24);
    // By mouse.
    let mut p = Play::cube();
    p.app.run(Cmd::X(Ext::CoplanarTool));
    p.step(vec![], NONE);
    let at = p.at(Vec3::new(0.0, 0.5, 0.0));
    p.click(at, NONE);
    assert_eq!(p.mesh().sel_p.len(), 1);
}

#[test]
fn diagonals_and_straight_lines() {
    let mut a = App::new(Default::default(), None);
    a.demo("unit=cube,drop,run=Triple");
    let ask = || Ask::Diagonal { flat: 0.2, max: 170.0, mat: true, part: true, set: false };
    a.answer(ask());
    assert_eq!(got(&a)[1], 6, "one on every side");
    let m = a.scene.mesh().unwrap();
    assert!(m.sel_e.iter().all(|e| is(m.pos[e.0 as usize].distance(m.pos[e.1 as usize]), 2f32.sqrt())));
    // A border of two materials is no diagonal.
    let e = m.sel_e[0];
    let p = m.topo().polys_of(e)[0] as usize;
    put(&mut a, |m| m.polys[p].part = 7);
    a.answer(ask());
    assert_eq!(got(&a)[1], 5);
    // One edge of a side alone, split in the middle: that point shapes nothing.
    let mut a = App::new(Default::default(), None);
    a.demo("unit=cube,drop");
    put(&mut a, |m| {
        let v = m.polys[0].v.clone();
        let mid = (m.pos[v[0] as usize] + m.pos[v[1] as usize]) * 0.5;
        let n = m.pos.len() as u32;
        m.pos.push(mid);
        m.polys.truncate(1);
        m.polys[0].v.insert(1, n);
        m.sel_e.clear();
        m.sel_p.clear();
    });
    a.answer(Ask::Line(1e-6));
    assert_eq!(a.mode, Mode::Vert);
    assert_eq!(a.scene.mesh().unwrap().sel_v, [8]);
    put(&mut a, |m| m.pos[8] += Vec3::splat(0.05));
    a.answer(Ask::Line(1e-6));
    assert_eq!(got(&a)[0], 0);
    a.answer(Ask::Line(0.2));
    assert_eq!(got(&a)[0], 1);
}

#[test]
fn shortest_way() {
    let mut a = block();
    a.run(Cmd::Mode(Mode::Vert));
    let find = |a: &App, p: [f32; 3]| a.scene.mesh().unwrap().pos.iter().position(|q| q.distance(Vec3::from(p)) < 1e-4).unwrap() as u32;
    let l = [find(&a, [-0.5, 0.5, 0.5]), find(&a, [0.0, 0.5, 0.5]), find(&a, [0.5, 0.5, 0.5])];
    put(&mut a, |m| m.sel_v = l.to_vec());
    a.run(Cmd::X(Ext::Shortest));
    assert_eq!(got(&a)[0], 5, "along the whole side");
    put(&mut a, |m| m.sel_v = l.to_vec());
    a.run(Cmd::X(Ext::Between));
    assert_eq!(got(&a)[0], 4, "only between the last two");
    // With the box ticked an added part brings the way along.
    let mut p = Play::cube();
    p.app.how.path = true;
    p.key(K::Num1, NONE);
    let (a, b) = (p.at(Vec3::new(-0.5, 0.5, 0.5)), p.at(Vec3::new(0.5, 0.5, -0.5)));
    p.click(a, NONE);
    assert_eq!(p.mesh().sel_v.len(), 1);
    p.click(b, SHIFT);
    assert_eq!(p.mesh().sel_v.len(), 3);
    p.key(K::Z, ctrl());
    assert_eq!(p.mesh().sel_v.len(), 1, "one step back");
}

#[test]
fn falloffs_select() {
    let mut a = block();
    a.run(Cmd::Mode(Mode::Vert));
    a.run(Cmd::X(Ext::FallPick(0)));
    let half = got(&a)[0];
    assert!(half > 0 && half < 98, "{half} of 98");
    let m = a.scene.mesh().unwrap();
    let on = m.vert_flags(&m.sel_v);
    let range = |want: bool| {
        let l: Vec<f32> = (0..98).filter(|v| on[*v] == want).map(|v| m.pos[v].y).collect();
        (l.iter().copied().fold(9.0, f32::min), l.iter().copied().fold(-9.0, f32::max))
    };
    let (yes, no) = (range(true), range(false));
    assert!(yes.0 > no.1 || no.0 > yes.1, "one end of the line: {yes:?} and {no:?}");
    a.how.weight = 0.9;
    a.fall_pick();
    assert!(got(&a)[0] < half);
    a.how.mix = 0;
    a.how.weight = 0.0;
    a.fall_pick();
    assert_eq!(got(&a)[0], 98);
    a.run(Cmd::Undo);
    assert_eq!(got(&a)[0], 0, "one step back");
    // The falloff of the other tools is what it was.
    a.run(Cmd::Drop);
    assert!(a.how.way.is_none() && a.falloff == App::new(Default::default(), None).falloff);
    // By a weight map.
    let mut a = block();
    a.run(Cmd::X(Ext::FallPick(2)));
    assert!(a.note.1 && a.how.way.is_none(), "there is no map yet");
    let mut p = vec![0.0; 98];
    p[3] = 1.0;
    let (mut s, mode) = ((**a.scene.mesh().unwrap()).clone(), Mode::Vert);
    way::by_value(&mut s, mode, &p, 0.5, 0, 1);
    assert_eq!(s.sel_v, [3]);
    way::by_value(&mut s, Mode::Edge, &p, 0.5, 0, 1);
    assert_eq!(s.sel_e.len(), 0, "all corners are asked");
    way::by_value(&mut s, Mode::Edge, &p, 0.5, 2, 1);
    assert_eq!(s.sel_e.len(), s.topo().vverts[3].len());
    way::by_value(&mut s, Mode::Vert, &p, 0.5, 0, 2);
    assert_eq!(s.sel_v.len(), 0);
}

#[test]
fn sets_are_kept() {
    let mut a = block();
    put(&mut a, |m| m.sel_p = vec![0, 1, 2]);
    let give = |n: &str, off: bool| Ask::Assign { name: n.into(), off };
    a.answer(give("nose", false));
    put(&mut a, |m| m.sel_p = vec![5]);
    a.answer(give("nose", false));
    put(&mut a, |m| m.sel_p = vec![1]);
    a.answer(give("nose", true));
    put(&mut a, |m| m.sel_p = vec![9]);
    a.answer(Ask::Use { k: 0, off: false });
    let mut l = a.scene.mesh().unwrap().sel_p.clone();
    l.sort();
    assert_eq!(l, [0, 2, 5, 9]);
    a.answer(Ask::Use { k: 0, off: true });
    assert_eq!(a.scene.mesh().unwrap().sel_p, [9]);
    // Points and edges have their own.
    a.run(Cmd::Mode(Mode::Edge));
    let e = a.scene.mesh().unwrap().topo().edges[7];
    put(&mut a, |m| m.sel_e = vec![e]);
    a.answer(give("nose", false));
    assert!(a.note.1, "the name is taken by polygons");
    a.answer(give("line", false));
    a.answer(give("", false));
    assert_eq!(a.set_names(), ["nose (Polygons)", "line (Edges)"]);
    a.run(Cmd::Mode(Mode::Vert));
    put(&mut a, |m| m.sel_e.clear());
    a.answer(Ask::Use { k: 1, off: false });
    assert!(a.mode == Mode::Edge && a.scene.mesh().unwrap().sel_e == [e]);
    // A group of every mesh that has it.
    let id = a.scene.active().unwrap();
    a.answer(Ask::Group { k: 0 });
    let g = a.scene.items.iter().find(|i| i.name == "nose").expect("a group");
    assert!(matches!(g.what, What::Group) && a.scene.get(id).unwrap().parent == Some(g.id));
    a.run(Cmd::Undo);
    assert!(a.scene.get(id).unwrap().parent.is_none());
    a.answer(Ask::Delete { k: 0, all: false });
    assert_eq!(a.set_names(), ["line (Edges)"]);
    assert!(a.scene.mesh().unwrap().polys.iter().all(|p| p.tag == 0));
    a.answer(Ask::Delete { k: 0, all: true });
    assert!(a.set_names().is_empty());
}

#[test]
fn outlines() {
    for k in 1..4 {
        let l = outline(k, Vec2::new(10.0, 20.0), Vec2::new(40.0, 60.0));
        let (a, b) = l.iter().fold((l[0], l[0]), |(a, b), p| (a.min(*p), b.max(*p)));
        let want = if k == 2 { (Vec2::new(-40.0, -30.0), Vec2::new(60.0, 70.0)) } else { (Vec2::new(10.0, 20.0), Vec2::new(40.0, 60.0)) };
        assert!(a.distance(want.0) < 0.1 && b.distance(want.1) < 0.1, "{}: {a} {b}", SHAPES[k]);
    }
    // One straight stroke past the cube, from corner to corner.
    let mut p = Play::cube();
    p.key(K::Num1, NONE);
    let r = p.app.view_at;
    let (a, b) = ((r.left() + 30.0, r.top() + 60.0), (r.right() - 30.0, r.bottom() - 40.0));
    p.app.run(Cmd::X(Ext::FallPick(3)));
    for (shape, some) in [(0, false), (1, true), (3, true), (0, false)] {
        p.app.how.shape = shape;
        p.drag(a, b, NONE);
        assert_eq!(p.mesh().sel_v.len() >= 7, some, "{} took {}", SHAPES[shape], p.mesh().sel_v.len());
    }
}

#[test]
fn near_is_enough() {
    let mut p = Play::cube();
    let r = p.app.view_at;
    let far = (r.left() + 60.0, r.bottom() - 120.0);
    for k in [K::Num1, K::Num2, K::Num3] {
        p.key(k, NONE);
        p.app.how.lazy = false;
        p.click(far, NONE);
        assert_eq!(got(&p.app), [0; 3]);
        p.app.how.lazy = true;
        p.click(far, NONE);
        assert_eq!(got(&p.app).iter().sum::<usize>(), 1, "{k:?}");
        p.app.run(Cmd::SelNone);
    }
}

#[test]
fn material_mode_follows_the_tag() {
    let mut p = Play::cube();
    let at = p.at(Vec3::new(0.0, 0.5, 0.0));
    let top = (0..6).find(|k| p.mesh().poly_center(*k).y > 0.4).unwrap();
    let low = (0..6).find(|k| p.mesh().poly_center(*k).y < -0.4).unwrap();
    put(&mut p.app, |m| {
        m.polys[top].part = 3;
        m.polys[low].part = 3;
        m.sel_p = vec![top as u32, 0, 1, 2, 3, 4, 5].into_iter().collect::<std::collections::BTreeSet<_>>().into_iter().filter(|p| *p as usize != low).collect();
    });
    p.app.answer(Ask::Assign { name: "all but one".into(), off: false });
    p.app.run(Cmd::Mode(Mode::Mat));
    for (tag, n) in [(0, 6), (1, 2), (2, 5)] {
        p.app.how.tag = tag;
        p.click(at, NONE);
        assert_eq!(p.mesh().sel_p.len(), n, "{}", TAGS[tag]);
    }
}

#[test]
fn windows_open_and_close() {
    let mut p = Play::cube();
    p.high = 1100.0;
    p.step(vec![], NONE);
    p.press_side("Select");
    put(&mut p.app, |m| m.sel_p = vec![0]);
    p.app.answer(Ask::Assign { name: "one".into(), off: false });
    p.step(vec![], NONE);
    for n in ["Coplanar Edges...", "Colinear Vertices...", "Diagonal...", "Sharp...", "Create Selection Set Group...", "Use Selection Set...", "Delete Selection Set...", "Assign Selection Set..."] {
        p.press(n);
        assert!(p.app.how.ask.is_some(), "{n}");
        p.step(vec![], NONE);
        p.press("Cancel");
        assert!(p.app.how.ask.is_none(), "{n}");
    }
    assert_eq!(p.mesh().sel_p, [0]);
    p.press("Sharp...");
    p.step(vec![], NONE);
    p.press("OK");
    assert_eq!(p.mesh().sel_e.len(), 12);
    // The list of sets brings one back.
    p.press("Selection Sets");
    p.press("one (Polygons)");
    assert!(p.app.mode == Mode::Poly && p.mesh().sel_p == [0]);
}
