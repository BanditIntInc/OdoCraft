//! The Deform tab: its rows and corners, the tools with their own falloff, the bend, and the aligning tools.
use crate::app::*;
use crate::cmds::Ext;
use crate::deform;
use crate::mesh::*;
use crate::play::{Play, ctrl};
use crate::select::Ask;
use crate::tools::*;
use eframe::egui::{Key as K, Modifiers};
use glam::Vec3;
use std::f32::consts::{PI, TAU};

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;

fn app(demo: &str) -> App {
    let mut a = App::new(Default::default(), None);
    a.demo(demo);
    a
}
/// A cube of 1 m with four by four squares on every side.
fn block() -> App {
    app("unit=cube,drop,run=Subdivide Faceted,run=Subdivide Faceted")
}
fn put(a: &mut App, f: impl FnOnce(&mut Mesh)) {
    let id = a.scene.active().unwrap();
    let mut m = (**a.scene.mesh().unwrap()).clone();
    f(&mut m);
    a.scene.set_mesh(id, m);
}
fn pos(a: &App) -> Vec<Vec3> {
    a.scene.mesh().unwrap().pos.clone()
}
fn find(m: &Mesh, p: [f32; 3]) -> usize {
    m.pos.iter().position(|q| q.distance(Vec3::from(p)) < 1e-4).expect("a corner there")
}
fn near(a: Vec3, b: [f32; 3]) -> bool {
    a.distance(Vec3::from(b)) < 2e-3
}
/// Starts a tool, gives it settings and applies it.
fn with(a: &mut App, c: Cmd, set: &[(&str, f32)]) {
    a.press(c);
    assert!(a.sess.is_some(), "{} did not start: {}", c.label(), a.note.0);
    a.begin();
    set.iter().for_each(|(k, v)| a.sess.as_mut().unwrap().params.set(k, *v));
    a.refresh();
}

#[test]
fn rows_like_the_picture() {
    let mut p = Play::cube();
    p.high = 1100.0;
    p.step(vec![], NONE);
    p.press_side("Deform");
    let want = [
        "Element Move", "Element Push", "Flex", "Soft Drag", "Smooth", "Soft Selection Move", "Twist", "Bend", "Vortex", "Swirl", "Push", "Sculpt", "Taper", "Bulge", "Radial", "Linear", "Quick Align",
        "Relax Mesh...",
    ];
    let y: Vec<f32> = want.iter().map(|n| p.spot(n).1).collect();
    assert!(y.windows(2).all(|w| w[0] < w[1]), "not in the order of the picture: {y:?}");
    assert_eq!(p.spot("Quick Align").1, p.spot("Ground Align").1);
    let key = |n: &str| Cmd::all().into_iter().find(|c| c.label() == n).unwrap().key();
    assert_eq!([key("Element Move"), key("Flex"), key("Bend")], ["T", "Shift+Y", "Ctrl+E"]);
    // Every tool lights up when pressed and goes out when pressed again.
    for n in &want[..14] {
        let c = Cmd::all().into_iter().find(|c| c.label() == *n).unwrap();
        p.press(n);
        assert!(p.app.on(c), "{n} is not on");
        p.press(n);
        assert!(!p.app.on(c), "{n} is still on");
    }
    assert_eq!(p.mesh().polys.len(), 6);
    // Nothing selected: the two aligning tools are grey and say what is missing.
    for (n, k) in [("Radial", Kind::RadialAlign), ("Linear", Kind::LinearAlign)] {
        assert!(!p.app.usable(Cmd::Tool(k)));
        p.press(n);
        assert!(p.app.sess.is_none() && p.app.note.1, "{n}");
    }
}

/// Aligning with nothing selected says what is missing, from the shelf and by key.
#[test]
fn aligning_nothing_says_why() {
    let mut p = Play::cube();
    p.app.run(Cmd::SelNone);
    for k in [Kind::RadialAlign, Kind::LinearAlign] {
        let c = Cmd::Tool(k);
        assert!(!p.app.usable(c), "{} should be grey", c.label());
        p.app.act(c);
        assert!(p.app.sess.is_none() && p.app.note.1, "{}: {}", c.label(), p.app.note.0);
    }
}
/// A click on a greyed entry warns, closes the menu and does nothing else.
#[test]
fn greyed_entries_only_talk() {
    let mut p = Play::new();
    p.high = 1300.0;
    for n in ["Geometry", "Automatic Retopology..."] {
        (0..3).for_each(|_| p.step(vec![], NONE));
        p.press(n);
    }
    assert_eq!(p.app.note, ("Automatic Retopology cannot be used with the current selection or scene".to_string(), true));
    assert!(!eframe::egui::Popup::is_any_open(&p.app.ctx), "the menu stays open");
    // Nothing was run.
    assert!(p.app.how.ask.is_none() && p.app.hist.undo.is_empty() && p.app.sess.is_none() && !p.app.dirty);
    for c in [Cmd::Cut, Cmd::Copy, Cmd::Paste] {
        p.app.grey(c);
        assert!(p.app.note.1 && p.app.note.0.starts_with("There is nothing to"), "{}", p.app.note.0);
    }
}
/// The system clipboard is written when something was copied, and only then.
#[test]
fn only_a_real_copy_reaches_the_clipboard() {
    let wrote = |demo: &str, c: Cmd| {
        let mut a = app(demo);
        a.run(c);
        a.ctx.output(|o| o.commands.iter().any(|c| matches!(c, eframe::egui::OutputCommand::CopyText(_))))
    };
    for c in [Cmd::Copy, Cmd::Cut] {
        assert!(!wrote("", c), "{} of nothing", c.label());
        assert!(wrote("unit=cube,drop", c), "{} of a cube", c.label());
    }
}

#[test]
fn corners_hold_more() {
    let mut p = Play::cube();
    p.high = 1100.0;
    p.step(vec![], NONE);
    p.press_side("Deform");
    for l in deform::shared().into_iter().take(4) {
        let mut shown = l[0].label();
        for c in l[1..].iter().chain([&l[0]]) {
            p.press(&format!("More like {shown}"));
            p.press(&c.label());
            assert!(p.app.on(*c), "{} from the corner of {shown}", c.label());
            shown = c.label();
            p.spot(&format!("More like {shown}"));
            p.key(K::Q, NONE);
        }
    }
    // In a low window the scroll bar must not be in the way.
    let mut p = Play::cube();
    p.press_side("Deform");
    p.press("More like Soft Drag");
    p.press("Shear");
    assert!(p.app.on(Cmd::preset("Shear")));
}

#[test]
fn falloff_comes_and_goes_with_the_tool() {
    let mut p = Play::cube();
    let plain = p.app.falloff.clone();
    p.press_side("Deform");
    p.press("Twist");
    assert_eq!(p.app.falloff.kind, Fall::Linear);
    p.press("Swirl");
    assert_eq!(p.app.falloff.kind, Fall::Radial);
    p.key(K::Q, NONE);
    assert!(p.app.falloff == plain);
    // One the person chose stays.
    p.app.falloff.kind = Fall::Noise;
    p.press("Bulge");
    assert!(p.app.falloff.kind == Fall::Radial && p.app.falloff.shape == 3);
    p.key(K::W, NONE);
    assert_eq!(p.app.falloff.kind, Fall::Noise);
    // Undo brings a tool back together with its falloff.
    let mut a = block();
    with(&mut a, Cmd::preset("Twist"), &[("ry", 90.0)]);
    a.begin();
    a.sess.as_mut().unwrap().params.set("ry", 45.0);
    a.refresh();
    let was = pos(&a);
    a.run(Cmd::Drop);
    a.run(Cmd::SelAll);
    assert_eq!(a.falloff.kind, Fall::None);
    a.run(Cmd::Undo);
    a.run(Cmd::Undo);
    assert!(a.sess.is_some() && a.falloff.kind == Fall::Linear);
    a.run(Cmd::Undo);
    assert!(a.falloff.kind == Fall::None || a.sess.is_some());
    assert!(pos(&a) != was);
}

#[test]
fn twist_shear_taper_bulge() {
    // Everything at the top, half in the middle, nothing at the bottom.
    let mut a = block();
    let m = a.scene.mesh().unwrap().clone();
    let at = |y: f32| find(&m, [0.5, y, 0.5]);
    with(&mut a, Cmd::preset("Twist"), &[("ry", 90.0)]);
    let q = pos(&a);
    assert!(near(q[at(-0.5)], [0.5, -0.5, 0.5]) && near(q[at(0.5)], [0.5, 0.5, -0.5]), "{}", q[at(0.5)]);
    let half = Vec3::new(0.5f32.sqrt(), 0.0, 0.0);
    assert!(near(q[at(0.0)], half.into()), "an eighth of a turn: {}", q[at(0.0)]);
    let mut a = block();
    with(&mut a, Cmd::preset("Shear"), &[("px", 1.0)]);
    let q = pos(&a);
    assert!(near(q[at(-0.5)], [0.5, -0.5, 0.5]) && near(q[at(0.0)], [1.0, 0.0, 0.5]) && near(q[at(0.5)], [1.5, 0.5, 0.5]));
    let mut a = block();
    with(&mut a, Cmd::preset("Taper"), &[("sx", 0.0), ("sz", 0.0)]);
    let q = pos(&a);
    assert!(near(q[at(0.5)], [0.0, 0.5, 0.0]) && near(q[at(0.0)], [0.25, 0.0, 0.25]) && near(q[at(-0.5)], [0.5, -0.5, 0.5]));
    let mut a = block();
    with(&mut a, Cmd::preset("Bulge"), &[("sx", 2.0), ("sz", 2.0)]);
    let q = pos(&a);
    let far = |v: usize| q[v].distance(m.pos[v]);
    assert!(far(find(&m, [0.5, 0.0, 0.0])) > far(find(&m, [0.5, 0.25, 0.0])) && far(find(&m, [0.5, 0.25, 0.0])) > far(at(0.5)), "strongest round the middle");
    // Dragging sideways turns round the line of the falloff.
    let mut p = Play::cube();
    p.app.run(Cmd::preset("Twist"));
    let (a, b) = ((500.0, 700.0), (620.0, 700.0));
    p.drag(a, b, NONE);
    let r = p.app.sess.as_ref().unwrap().params.v3(ROT);
    assert!(r.x == 0.0 && r.z == 0.0 && r.y.abs() > 10.0, "{r}");
    let m = p.mesh();
    assert_eq!(m.pos.iter().filter(|p| p.y < -0.49 && (p.x.abs() - 0.5).abs() < 1e-4 && (p.z.abs() - 0.5).abs() < 1e-4).count(), 4, "the bottom stays");
}

#[test]
fn bending() {
    let (b, s) = (Vec3::ZERO, Vec3::Y * 2.0);
    let f = |x: f32, y: f32, w: f32| crate::align::bend(Vec3::new(x, y, 0.0), w, b, s, Vec3::Z, PI / 2.0);
    // The spine keeps its length: a quarter circle with a radius of 2 / (pi / 2).
    let r = 4.0 / PI;
    assert!(near(f(0.0, 0.0, 1.0), [0.0; 3]) && near(f(0.0, 2.0, 1.0), [r, r, 0.0]));
    assert!(near(f(0.0, 1.0, 1.0), [r - r * (PI / 4.0).cos(), r * (PI / 4.0).sin(), 0.0]));
    // Past the end it goes on straight, before the start nothing moves.
    assert!(near(f(0.0, 3.0, 1.0), [r + 1.0, r, 0.0]) && near(f(0.3, -1.0, 1.0), [0.3, -1.0, 0.0]));
    assert!(near(f(0.3, 1.0, 0.0), [0.3, 1.0, 0.0]), "no falloff, no bend");
    // The tool puts the spine from the bottom to the top.
    let mut a = block();
    let m = a.scene.mesh().unwrap().clone();
    with(&mut a, Cmd::Tool(Kind::Bend), &[("angle", 180.0)]);
    let q = pos(&a);
    let r = 1.0 / PI;
    let mid = (q[find(&m, [0.5, 0.5, 0.0])] + q[find(&m, [-0.5, 0.5, 0.0])]) * 0.5;
    assert!(near(mid, [2.0 * r, -0.5, 0.0]), "half a circle comes back down: {mid}");
    assert!(near(q[find(&m, [0.5, -0.5, 0.5])], [0.5, -0.5, 0.5]));
}

#[test]
fn rounding_up() {
    // The rim of the top becomes a circle, what lies inside follows.
    let mut a = block();
    let top = |m: &Mesh| (0..96u32).filter(|p| m.poly_center(*p as usize).y > 0.49).collect::<Vec<_>>();
    put(&mut a, |m| m.sel_p = top(m));
    let m = a.scene.mesh().unwrap().clone();
    with(&mut a, Cmd::Tool(Kind::RadialAlign), &[("size", 0.5)]);
    let q = pos(&a);
    let rim: Vec<Vec3> = (0..q.len()).filter(|i| m.pos[*i].y > 0.49 && (m.pos[*i].x.abs() > 0.49 || m.pos[*i].z.abs() > 0.49)).map(|i| q[i]).collect();
    assert_eq!(rim.len(), 16);
    assert!(rim.iter().all(|p| (p.x.hypot(p.z) - 0.5).abs() < 1e-3 && (p.y - 0.5).abs() < 1e-3), "{rim:?}");
    let mut turn: Vec<f32> = rim.iter().map(|p| p.z.atan2(p.x)).collect();
    turn.sort_by(f32::total_cmp);
    assert!(turn.windows(2).all(|w| (w[1] - w[0] - TAU / 16.0).abs() < 1e-2), "even: {turn:?}");
    let inside = (0..q.len()).filter(|i| m.pos[*i].y > 0.49 && m.pos[*i].x.abs() < 0.49 && m.pos[*i].z.abs() < 0.49);
    assert!(inside.map(|i| q[i]).all(|p| p.x.hypot(p.z) < 0.45));
    // Neighbours stay neighbours.
    let t = m.topo();
    assert!(t.edges.iter().filter(|e| m.pos[e.0 as usize].y > 0.49 && m.pos[e.1 as usize].y > 0.49).all(|e| q[e.0 as usize].distance(q[e.1 as usize]) < 0.35));
    // A polygon with four sides: every point lies on a square.
    let mut a = block();
    put(&mut a, |m| m.sel_p = top(m));
    with(&mut a, Cmd::Tool(Kind::RadialAlign), &[("size", 1.0), ("mode", 2.0), ("side", 4.0)]);
    let r: Vec<f32> = (0..q.len()).filter(|i| m.pos[*i].y > 0.49 && (m.pos[*i].x.abs() > 0.49 || m.pos[*i].z.abs() > 0.49)).map(|i| pos(&a)[i]).map(|p| p.x.hypot(p.z)).collect();
    assert_eq!(r.iter().filter(|r| (**r - 1.0).abs() < 1e-3).count(), 4, "{r:?}");
    assert_eq!(r.iter().filter(|r| (**r - 0.5f32.sqrt()).abs() < 1e-3).count(), 4);
    // An arc between the ends of a row of edges.
    let mut a = block();
    a.run(Cmd::Mode(Mode::Edge));
    put(&mut a, |m| m.sel_e = m.topo().edges.into_iter().filter(|e| [e.0, e.1].iter().all(|v| m.pos[*v as usize].y > 0.49 && m.pos[*v as usize].z > 0.49)).collect());
    with(&mut a, Cmd::Tool(Kind::RadialAlign), &[("mode", 1.0), ("arc", 180.0)]);
    let q = pos(&a);
    let l = [-0.5, -0.25, 0.0, 0.25, 0.5].map(|x| q[find(&m, [x, 0.5, 0.5])]);
    let c = Vec3::new(0.0, 0.5, 0.5);
    assert!(near(l[0], [-0.5, 0.5, 0.5]) && near(l[4], [0.5; 3]) && l.iter().all(|p| (p.distance(c) - 0.5).abs() < 1e-3), "{l:?}");
}

#[test]
fn lining_up() {
    let mut a = block();
    a.run(Cmd::Mode(Mode::Edge));
    let row = [-0.5, -0.25, 0.0, 0.25, 0.5].map(|x| [x, 0.5, 0.25]);
    put(&mut a, |m| {
        let v = row.map(|p| find(m, p) as u32);
        m.sel_e = v.windows(2).map(|w| ek(w[0], w[1])).collect();
        m.pos[v[1] as usize] += Vec3::new(-0.1, 0.3, 0.1);
        m.pos[v[3] as usize] += Vec3::new(0.1, -0.2, 0.0);
    });
    let v = {
        let m = block();
        row.map(|p| find(m.scene.mesh().unwrap(), p))
    };
    let was = pos(&a);
    with(&mut a, Cmd::Tool(Kind::LinearAlign), &[]);
    let q = pos(&a);
    for (i, p) in row.iter().enumerate() {
        assert!(near(q[v[i]], *p), "{i}: {}", q[v[i]]);
    }
    let set = |a: &mut App, k: &str, x: f32| {
        a.sess.as_mut().unwrap().params.set(k, x);
        a.refresh();
        pos(a)
    };
    assert!(near(set(&mut a, "len", 2.0)[v[0]], [-1.0, 0.5, 0.25]));
    set(&mut a, "len", 1.0);
    assert!(near(set(&mut a, "mix", 0.0)[v[1]], was[v[1]].into()));
    set(&mut a, "mix", 1.0);
    let c = set(&mut a, "mode", 1.0);
    assert!(near(c[v[0]], row[0]) && near(c[v[4]], row[4]) && c[v[1]].y > 0.55, "a curve leaves the way the row does");
    // Not on polygons.
    let mut a = block();
    put(&mut a, |m| m.sel_p = vec![0]);
    a.press(Cmd::Tool(Kind::LinearAlign));
    assert!(a.sess.is_none() && a.note.1);
}

/// A small cube beside a large one.
fn two() -> Play {
    let mut p = Play::new();
    p.app.demo("unit=cube,drop,tool=cube,cx=1.5,cy=0.2,cz=0,sx=0.4,sy=0.4,sz=0.4,drop,none");
    p.step(vec![], NONE);
    p.app.run(Cmd::Fit);
    p.step(vec![], NONE);
    assert_eq!(p.mesh().polys.len(), 12);
    p
}
fn side(m: &Mesh, body: std::ops::Range<usize>, n: Vec3) -> usize {
    body.into_iter().find(|p| m.normal(*p).dot(n) > 0.9).unwrap()
}

#[test]
fn quick_align() {
    // The left side of the small cube goes to the right side of the large one... seen from above: to its top.
    let mut p = two();
    let (low, top) = (side(p.mesh(), 6..12, -Vec3::Y), side(p.mesh(), 0..6, Vec3::Y));
    put(&mut p.app, |m| m.sel_p = vec![low as u32]);
    p.app.press(Cmd::Tool(Kind::QuickAlign));
    let at = p.at(p.mesh().poly_center(top));
    p.click(at, SHIFT);
    let m = p.mesh();
    assert!(near(m.poly_center(low), [0.0, 0.5, 0.0]), "{}", m.poly_center(low));
    let up = side(m, 6..12, Vec3::Y);
    assert!(near(m.poly_center(up), [0.0, 0.9, 0.0]), "the rest comes along");
    p.key(K::Z, ctrl());
    assert!(near(p.mesh().poly_center(low), [1.5, 0.0, 0.0]));
    // A drag upward moves only up; without Shift only the selected side goes.
    p.app.press(Cmd::Tool(Kind::QuickAlign));
    if p.app.sess.is_none() {
        p.app.press(Cmd::Tool(Kind::QuickAlign));
    }
    p.drag(at, (at.0, at.1 - 60.0), NONE);
    let m = p.mesh();
    assert!(near(m.poly_center(low), [1.5, 0.5, 0.0]), "{}", m.poly_center(low));
    assert!(near(m.poly_center(side(m, 6..12, Vec3::X)), [1.7, 0.45, 0.0]) || m.pos.iter().filter(|p| (p.y - 0.4).abs() < 1e-4).count() == 4);
    // Turning: the side faces the way the clicked one does.
    let m = {
        let q = two();
        q.mesh().clone()
    };
    let mut s = m.clone();
    let right = side(&m, 6..12, Vec3::X);
    s.sel_p = vec![right as u32];
    let mut set = Kind::QuickAlign.defaults();
    set.set("mode", 1.0);
    set.set("conn", 1.0);
    let go = |s: &Mesh, set: &Params| evaluate(Kind::QuickAlign, s, set, &Cx { mode: Mode::Poly, ..Default::default() }).unwrap();
    let r = go(&s, &set);
    assert!(r.normal(right).y > 0.999 && near(r.poly_center(right), [1.7, 0.2, 0.0]), "round its own middle");
    assert!((0..6).all(|p| r.poly_center(p) == m.poly_center(p)), "the other body stays");
    // Flattened onto the plane of the target.
    let mut f = m.clone();
    f.sel_p = (6..12).collect();
    set.set("mode", 0.0);
    set.set("flat", 1.0);
    let r = go(&f, &set);
    assert!((6..12).all(|p| r.poly_center(p).y.abs() < 1e-4));
}

#[test]
fn onto_the_ground() {
    let mut p = Play::cube();
    let id = p.app.scene.active().unwrap();
    p.app.scene.get_mut(id).unwrap().pos = Vec3::new(2.0, 3.0, 1.0);
    p.step(vec![], NONE);
    p.app.run(Cmd::Fit);
    p.step(vec![], NONE);
    p.app.press(Cmd::Tool(Kind::GroundAlign));
    let low = |p: &Play| {
        let w = p.app.scene.world(id);
        p.mesh().pos.iter().map(|v| w.transform_point3(*v)).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)))
    };
    let at = (700.0, 500.0);
    p.click(at, NONE);
    let (a, b) = low(&p);
    assert!(near(a, [1.5, 0.0, 0.5]) && near(b, [2.5, 1.0, 1.5]), "{a} {b}");
    p.click(at, ctrl());
    let (a, b) = low(&p);
    assert!(near(a, [-0.5, 0.0, -0.5]) && near(b, [0.5, 1.0, 0.5]), "{a} {b}");
    // A tilted cube is set down on its selected side.
    let mut a = app("unit=cube,drop");
    let q = euler(Vec3::new(20.0, 0.0, 15.0));
    put(&mut a, |m| m.pos.iter_mut().for_each(|p| *p = q * *p + Vec3::Y * 2.0));
    let down = side(a.scene.mesh().unwrap(), 0..6, -Vec3::Y);
    a.press(Cmd::Tool(Kind::GroundAlign));
    a.begin();
    a.sess.as_mut().unwrap().params.set("mode", 2.0);
    a.refresh();
    assert!(a.scene.mesh().unwrap().normal(down).y > -0.99, "nothing is selected, so nothing turns");
    a.run(Cmd::Drop);
    put(&mut a, |m| m.sel_p = vec![down as u32]);
    with(&mut a, Cmd::Tool(Kind::GroundAlign), &[("mode", 2.0)]);
    let m = a.scene.mesh().unwrap();
    assert!(m.polys[down].v.iter().all(|v| m.pos[*v as usize].y.abs() < 1e-4) && m.normal(down).y < -0.999);
}

#[test]
fn sculpt_and_relax() {
    let mut p = Play::new();
    p.app.demo("unit=cube,drop,run=Subdivide Faceted,run=Subdivide Faceted,run=Subdivide Faceted");
    p.step(vec![], NONE);
    p.press_side("Deform");
    p.press("Sculpt");
    assert!(p.app.on(Cmd::X(Ext::Sculpt)));
    let was = p.mesh().pos.clone();
    p.stroke(Vec3::new(-0.2, 0.5, 0.1), Vec3::new(0.2, 0.5, 0.1));
    assert!(p.mesh().pos.iter().any(|v| v.y > 0.51), "the surface was pushed out");
    p.key(K::Z, ctrl());
    assert!(p.mesh().pos == was);
    p.key(K::Q, NONE);
    assert!(!p.app.on(Cmd::X(Ext::Sculpt)));
    // The small window of Relax Mesh.
    let id = p.app.scene.active().unwrap();
    let mut m = p.mesh().clone();
    let v = find(&m, [0.0, 0.5, 0.0]);
    m.pos[v].x += 0.1;
    p.app.scene.set_mesh(id, m);
    p.high = 1100.0;
    p.step(vec![], NONE);
    p.press("Relax Mesh...");
    assert!(matches!(p.app.how.ask, Some(Ask::Relax { .. })));
    p.step(vec![], NONE);
    p.press("OK");
    assert!(p.app.how.ask.is_none());
    assert!(p.mesh().pos[v].x.abs() < 0.05 && (p.mesh().pos[v].y - 0.5).abs() < 0.05, "{}", p.mesh().pos[v]);
}
