//! The five modelling tabs, the windows that ask, and the menu bar.
use crate::app::*;
use crate::cmds::Ext;
use crate::deform::Row;
use crate::forms::Form;
use crate::menu::{self, Entry, To};
use crate::mesh::*;
use crate::play::{Play, sound};
use crate::select::Ask;
use crate::shelf::LeftTab;
use crate::tools::*;
use crate::view::Pick;
use eframe::egui::{Key as K, Modifiers};
use glam::Vec3;

const NONE: Modifiers = Modifiers::NONE;

fn app(demo: &str) -> App {
    let mut a = App::new(Default::default(), None);
    a.demo(demo);
    a
}
/// Opens a window, changes settings in it and presses OK.
fn answer(a: &mut App, f: Form, set: &[(&'static str, f32)], text: &str) {
    a.note = Default::default();
    a.run(Cmd::X(Ext::Ask(f)));
    let Some(Ask::Form { f, mut p, col, .. }) = a.how.ask.take() else { panic!("{f:?} did not open: {}", a.note.0) };
    set.iter().for_each(|(k, v)| p.set(k, *v));
    a.do_form(f, &p, text, col);
}
fn m(a: &App) -> &Mesh {
    a.scene.mesh().unwrap()
}
fn shown(t: LeftTab) -> Vec<Vec<String>> {
    let all = crate::deform::shared();
    crate::rows::rows(t)
        .into_iter()
        .map(|(_, l)| {
            l.into_iter()
                .map(|r| {
                    let c = match r {
                        Row::No(n, _) => return n.to_string(),
                        Row::One(c) => c,
                        Row::Some(i) => all[i][0],
                    };
                    crate::rows::shown(t, c).map_or_else(|| c.label(), |s| s.to_string())
                })
                .collect()
        })
        .collect()
}

/// The rows stand in the order of the person's pictures "Toolbox 1 - tab 05" to "tab 09".
#[test]
fn tabs_follow_the_pictures() {
    let want: [(LeftTab, &str); 5] = [
        (LeftTab::Edit, "Polygon Slice,Curve Slice,Edge Slice,Pen Slice,Loop Slice,Primitive Slice|Polygon Axis Slice,Dicer,Julienne|X,Y,Z,All|SDS Subdivide,Faceted,Smooth,Options...,UnSubdivide|Freeze...|Boolean...,Solid Drill...,Axis Drill...,Curve Boolean...|Fix Black Dots,Edge Zip,Diagonal Re-Direct|Automatic Retopology,Retopo Edge Lock,Retopo Edge Flow|Conditional Commands..."),
        (LeftTab::Vertex, "Create|Bevel,Extrude|Merge,Weld,Tear|Slide|New Vertex...,Make Polygon|Show Vertices|Split,Split Edge...,Split Polygon|Set Position...,Align...|Merge...,Join...,Join Averaged,Collapse,Remove,Remove Edge...|Reorder Index,Sync Index Order"),
        (LeftTab::Edge, "Bevel,Extrude,Extend|Bridge,Slide,Edge Relax,Edge Chamfer|Add Loop,Add Point|Edge Crease Tool|Grow Quads...,Fill Quads...|Set Position...|Split...,Split Normals...|Spin|Join...,Join Averaged,Collapse,Remove...|Edges To Curves,Unbevel,Edge Subdivide"),
        (LeftTab::Polygon, "Pen|Bevel,Extrude,Chamfer Edit|Smooth Shift,Thicken,Spike,Poly Haul|Sketch Extrude,Bridge|Polygon Reduction|Make|Set Position...|Split,Triple,Quadruple|Spin Quad,Flip,Align|Merge,Remove,Collapse,Unify...|Scale Offset...,Flatten Ngons|Set Material...,Set Part..."),
        (LeftTab::Curve, "Bezier,Curve,B-Spline,Sketch,Retopo Sketch|Solid Sketch,Tube,Patch|Hair Guide|Set Curves Color,Freeze,Align Winding|Make Open Curve,Make Closed Curves,Make Curve Fill,Edges to Curves|Open Curve Offset,Closed Curve Offset|Curve to B-Spline,Bezier Tangent"),
    ];
    for (t, w) in want {
        let w: Vec<Vec<String>> = w.split('|').map(|g| g.split(',').map(|s| s.to_string()).collect()).collect();
        assert_eq!(shown(t), w, "{}", t.label());
    }
}

fn walk<'a>(l: &'a [Entry], f: &mut dyn FnMut(&'a Entry)) {
    for e in l {
        f(e);
        if let To::Menu(l) = &e.to {
            walk(l, f);
        }
    }
}

#[test]
fn menus_are_complete() {
    let names: Vec<&str> = menu::all().iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["File", "Edit", "View", "Select", "Item", "Geometry", "Texture", "Vertex Map", "Animate", "Dynamics", "Render", "Octane", "Layout", "System", "Help"]);
    let unknown: Vec<&str> = include_str!("menus.txt")
        .lines()
        .map(|l| l.trim().split(" | ").next().unwrap())
        .filter_map(|l| l.strip_suffix(" =").or(l.split_once(" = ").map(|x| x.1)))
        .filter(|n| menu::by_name(n).is_none())
        .collect();
    assert!(unknown.is_empty(), "the menus name unknown commands: {unknown:?}");
    let (mut works, mut grey) = (0, 0);
    let mut found = vec![];
    walk(menu::all(), &mut |e| match &e.to {
        To::Cmd(c) => {
            works += 1;
            found.push(*c);
        }
        To::Word(w) => {
            works += 1;
            let mut a = app("unit=cube,drop");
            assert!(a.menu_do(w), "nothing happens for \"{}\" ({w})", e.name);
            crate::play::sound(m(&a), w);
        }
        To::Nothing if !e.name.is_empty() => grey += 1,
        To::Menu(l) => assert!(!l.is_empty()),
        _ => {}
    });
    println!("{works} rows work, {grey} are grey");
    assert!(works > 330, "{works}");
    // Nothing got lost: every command is in a menu, on a tab or on the tool bar.
    let on_tabs: Vec<Cmd> = LeftTab::ALL.iter().flat_map(|t| crate::shelf::buttons(*t)).flat_map(|g| g.1).chain(crate::deform::shared().into_iter().flatten()).collect();
    let lost: Vec<String> = Cmd::all().into_iter().filter(|c| !matches!(c, Cmd::Unit(_)) && !found.contains(c) && !on_tabs.contains(c)).map(|c| c.label())
        // Keys and the tool form (Q, Apply), settings of a row, and the window that took over from Join.
        .filter(|n| !["Drop Tool", "Apply Tool", "Join", "Fusion"].contains(&n.as_str()) && !n.starts_with("Select Falloff"))
        .collect();
    assert!(lost.is_empty(), "cannot be reached: {lost:?}");
}

/// No company, no licence business: this is an open program.
#[test]
fn no_company_names() {
    for f in std::fs::read_dir("src").unwrap().chain(std::fs::read_dir(".").unwrap()).filter_map(|f| f.ok()).map(|f| f.path()) {
        let Some(x) = f.extension() else { continue };
        if !["rs", "txt", "md", "json", "toml"].iter().any(|e| x == *e) || f.ends_with("tests9.rs") || f.ends_with("tests10.rs") {
            continue;
        }
        // The note on sharing the source, and the file it points to, belong to the project itself.
        let t = std::fs::read_to_string(&f).unwrap().replace("\r", "").replace("## License\n[MIT](LICENSE)", "").to_lowercase();
        for w in [concat!("foun", "dry"), concat!("luxo", "logy"), "licens", "licenc"] {
            assert!(!t.contains(w), "{} says \"{w}\"", f.display());
        }
    }
}

/// Every window opens, and OK with the starting values leaves sound meshes and one undo step.
#[test]
fn every_window_answers() {
    let scenes = [
        "unit=cube,drop,poly=0", "unit=cube,drop,mode=e,edge=0", "unit=cube,drop,mode=e,edge=0,loop", "unit=sphere,drop,mode=v,vert=5,vert=6,vert=7", "unit=cube,drop,subd", "unit=torus,drop,mode=e,edge=3,loop",
        "tool=curve,pt=0:0:0,pt=1:0:0,pt=1:1:0,closed=1,drop", "unit=cube,drop,run=New Mesh,unit=sphere,cx=0.4,drop",
        "unit=cube,drop,mode=p,poly=0,run=Delete,mode=e,run=Boundary", "unit=cube,drop,mode=e,edge=0", "unit=cube,drop,run=Subdivide Faceted",
    ];
    let mut idle = vec![];
    for f in Form::ALL {
        let mut did = 0;
        for s in scenes {
            let mut a = app(s);
            let was = serde_json::to_string(&a.scene).unwrap();
            let set: &[(&str, f32)] = match f {
                Form::Merge => &[("range", 1.0), ("dist", 0.6)],
                Form::Time => &[("end", 50.0)],
                _ => &[],
            };
            answer(&mut a, f, set, "Wing");
            for i in a.scene.items.iter().filter_map(|i| i.mesh()) {
                sound(i, &format!("{f:?} after {s}"));
            }
            if serde_json::to_string(&a.scene).unwrap() != was {
                did += 1;
                (0..4).for_each(|_| a.run(Cmd::Undo));
            }
        }
        // There is nothing to repair here and the numbers are in order already.
        if did == 0 && !matches!(f, Form::Unify | Form::Cleanup | Form::Reorder) {
            idle.push(f);
        }
    }
    assert!(idle.is_empty(), "never did anything: {idle:?}");
}

#[test]
fn what_the_windows_do() {
    // A vertex at a typed place.
    let mut a = app("unit=cube,drop");
    answer(&mut a, Form::NewVert, &[("cx", 2.0), ("cy", 1.0)], "");
    assert_eq!(*m(&a).pos.last().unwrap(), Vec3::new(2.0, 1.0, 0.0));
    assert!(a.mode == Mode::Vert && m(&a).sel_v == [8]);
    // Everything selected at one height.
    let mut a = app("unit=cube,drop,mode=p,all");
    answer(&mut a, Form::SetPos, &[("axis", 1.0), ("at", 0.25)], "");
    assert!(m(&a).pos.iter().all(|p| p.y == 0.25));
    // On one line, evenly.
    let mut a = app("unit=cube,drop,mode=v");
    let l: Vec<u32> = (0..3).map(|i| [[-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.5, 0.5, 0.5]][i]).map(|q| m(&a).pos.iter().position(|p| p.distance(Vec3::from(q)) < 1e-4).unwrap() as u32).collect();
    let id = a.active().unwrap();
    let mut x = m(&a).clone();
    x.sel_v = l.clone();
    a.scene.set_mesh(id, x);
    answer(&mut a, Form::Align, &[("even", 1.0)], "");
    assert!(m(&a).pos[l[1] as usize].length() < 1e-5, "{}", m(&a).pos[l[1] as usize]);
    // Merging by a fixed distance: the cube of 1 m falls together at 2 m.
    let mut a = app("unit=cube,drop");
    answer(&mut a, Form::Merge, &[("range", 1.0), ("dist", 0.5)], "");
    assert_eq!(m(&a).pos.len(), 8);
    answer(&mut a, Form::Merge, &[("range", 1.0), ("dist", 2.0)], "");
    assert!(m(&a).polys.is_empty());
    // Dissolving an edge, with and without its ends.
    let mut a = app("unit=cube,drop,mode=e,edge=0");
    answer(&mut a, Form::RemoveEdge, &[], "");
    assert_eq!((m(&a).polys.len(), m(&a).pos.len()), (5, 6), "corners between two edges go too");
    a.run(Cmd::Undo);
    answer(&mut a, Form::RemoveEdge, &[("keep", 1.0)], "");
    assert_eq!((m(&a).polys.len(), m(&a).pos.len()), (5, 8));
    // Cutting a cube open round its middle, with lids and a gap.
    let mut a = app("unit=cube,drop,tool=loopslice,count=1,run=Apply Tool,drop");
    if m(&a).polys.len() == 6 {
        // The tool needs an edge first.
        a = app("unit=cube,drop,run=Subdivide Faceted,mode=e");
        let l: Vec<E> = m(&a).topo().edges.iter().copied().filter(|e| m(&a).pos[e.0 as usize].y.abs() < 1e-5 && m(&a).pos[e.1 as usize].y.abs() < 1e-5).filter(|e| [e.0, e.1].iter().all(|v| m(&a).pos[*v as usize].x.abs().max(m(&a).pos[*v as usize].z.abs()) > 0.49)).collect();
        let id = a.active().unwrap();
        let mut x = m(&a).clone();
        x.sel_e = l;
        a.scene.set_mesh(id, x);
    }
    assert_eq!(m(&a).sel_e.len(), 8);
    let (v, p) = (m(&a).pos.len(), m(&a).polys.len());
    answer(&mut a, Form::SplitEdge, &[("caps", 1.0), ("gap", 0.2)], "");
    assert_eq!((m(&a).pos.len(), m(&a).polys.len()), (v + 8, p + 2));
    let ys: Vec<f32> = m(&a).pos.iter().map(|p| p.y).filter(|y| y.abs() < 0.3).collect();
    assert!(ys.len() == 16 && ys.iter().all(|y| (y.abs() - 0.1).abs() < 1e-4), "{ys:?}");
    // Twice the same polygon: one stays, unless the parts differ.
    let mut a = app("unit=cube,drop,poly=0");
    let id = a.active().unwrap();
    let mut x = m(&a).clone();
    let mut twin = x.polys[0].clone();
    twin.v.rotate_left(1);
    twin.uv.clear();
    twin.part = 7;
    x.polys.push(twin);
    a.scene.set_mesh(id, x);
    answer(&mut a, Form::Unify, &[], "");
    assert_eq!(m(&a).polys.len(), 7);
    answer(&mut a, Form::Unify, &[("force", 1.0)], "");
    assert_eq!(m(&a).polys.len(), 6);
    // Subdividing and going back.
    let mut a = app("unit=cube,drop");
    answer(&mut a, Form::Subdivide, &[], "");
    answer(&mut a, Form::Subdivide, &[], "");
    assert_eq!(m(&a).polys.len(), 96);
    answer(&mut a, Form::UnSub, &[("times", 2.0)], "");
    assert_eq!(m(&a).polys.len(), 6);
    // Named parts, in the file as well.
    let mut a = app("unit=cube,drop,poly=2");
    answer(&mut a, Form::Part, &[], "Wing");
    assert_eq!(m(&a).parts_used(), ["Default", "Wing"]);
    let s: crate::scene::Scene = serde_json::from_str(&serde_json::to_string(&a.scene).unwrap()).unwrap();
    assert_eq!(s.mesh().unwrap().parts_used(), ["Default", "Wing"]);
    // Numbers: the picked vertices come first.
    let mut a = app("unit=cube,drop,mode=v,vert=6,vert=3");
    let (p, q) = (m(&a).pos[6], m(&a).pos[3]);
    answer(&mut a, Form::Reorder, &[("mode", 1.0)], "");
    assert!(m(&a).pos[0] == p && m(&a).pos[1] == q);
    sound(m(&a), "reordered");
    // Boolean with the mesh in the background.
    let mut a = app("unit=cube,drop,run=New Mesh,unit=cube,cx=0.5,cy=0.5,cz=0.5,drop");
    answer(&mut a, Form::Boolean, &[], "");
    let vol = |m: &Mesh| (0..m.polys.len()).map(|p| m.normal(p).dot(m.pos[m.polys[p].v[0] as usize]) * m.area(p) / 3.0).sum::<f32>();
    assert!((vol(m(&a)) - 0.875).abs() < 0.01, "{}", vol(m(&a)));
    // Edges into curves of a mesh of their own.
    let mut a = app("unit=cube,drop,mode=e,edge=0,loop");
    let n = a.scene.items.len();
    answer(&mut a, Form::ToCurves, &[("new", 1.0), ("kind", 2.0)], "");
    assert_eq!(a.scene.items.len(), n + 1);
    assert!(m(&a).curves.len() == 1 && m(&a).curves[0].kind == Line::BSpline && m(&a).polys.is_empty());
    // Time.
    answer(&mut a, Form::Time, &[("start", 10.0), ("end", 5.0)], "");
    assert!(a.note.1);
    answer(&mut a, Form::Time, &[("start", 10.0), ("end", 50.0)], "");
    assert!(a.scene.time.start == 10.0 && a.scene.time.end == 50.0 && a.scene.time.now >= 10.0);
}

#[test]
fn small_commands() {
    // Two neighbours of a cube: the edge between them turns.
    let mut a = app("unit=cube,drop,run=Subdivide Faceted,mode=p");
    let t = m(&a).topo();
    let e = t.edges.iter().position(|e| m(&a).normal(t.polys_of(*e)[0] as usize).dot(m(&a).normal(t.polys_of(*e)[1] as usize)) > 0.9).unwrap();
    let ps: Vec<u32> = t.polys_of(t.edges[e]).to_vec();
    a.pick(&[Pick::Poly(ps[0]), Pick::Poly(ps[1])], true);
    let was = t.edges.clone();
    a.run(Cmd::X(Ext::SpinQuad));
    assert!(!a.note.1, "{}", a.note.0);
    assert_ne!(m(&a).topo().edges, was);
    assert_eq!(m(&a).polys.len(), 24);
    // A net turned by 45 degrees keeps its outline.
    let mut a = app("unit=cube,drop,run=Subdivide Faceted");
    a.run(Cmd::X(Ext::Redirect));
    assert!(!a.note.1, "{}", a.note.0);
    assert!(m(&a).polys.len() == 12 && m(&a).polys.iter().all(|p| p.v.len() == 4), "one quad round every other point");
    sound(m(&a), "redirected");
    // The centre on top of the mesh; the mesh stays.
    let mut a = app("unit=cube,drop,mode=i");
    a.run(Cmd::X(Ext::BoxSide(1)));
    let i = a.scene.get(a.active().unwrap()).unwrap();
    assert!((i.pos.y - 0.5).abs() < 1e-5);
    let b = m(&a).bounds_all().unwrap();
    assert!((b.1.y).abs() < 1e-5 && (b.0.y + 1.0).abs() < 1e-5);
    a.run(Cmd::X(Ext::Zero(0)));
    assert!(a.scene.get(a.active().unwrap()).unwrap().pos == Vec3::ZERO);
    // Two axes at once.
    let mut a = app("unit=cube,cx=3,cy=2,cz=1,drop");
    a.run(Cmd::X(Ext::Center2(0)));
    let (l, h) = m(&a).bounds_all().unwrap();
    assert!((l + h).truncate().length() < 1e-4 && ((l + h).z - 2.0).abs() < 1e-4);
    // Sharp edges by the tool.
    let mut a = app("unit=cube,drop,mode=e,edge=0,tool=crease,amount=0.5,drop");
    assert_eq!(m(&a).crease.values().copied().collect::<Vec<_>>(), [0.5]);
    a.run(Cmd::Undo);
    assert!(m(&a).crease.is_empty());
    // The camera stands where the view was.
    let mut a = app("unit=cube,drop");
    let eye = a.view_eye().at.to_scale_rotation_translation().2;
    a.run(Cmd::X(Ext::NewCamera));
    assert!(a.scene.get(a.scene.sel[0]).unwrap().pos.distance(eye) < 1e-3);
}

#[test]
fn tabs_by_mouse() {
    let mut p = Play::cube();
    p.high = 1300.0;
    p.step(vec![], NONE);
    p.press_side("Vertex");
    p.step(vec![], NONE);
    p.press("Show Vertices");
    assert!(p.app.show_verts);
    p.step(vec![], NONE);
    p.press("New Vertex...");
    assert!(matches!(p.app.how.ask, Some(Ask::Form { f: Form::NewVert, .. })));
    p.step(vec![], NONE);
    p.press("Cancel");
    assert!(p.app.how.ask.is_none() && p.mesh().pos.len() == 8);
    p.step(vec![], NONE);
    p.press("New Vertex...");
    p.step(vec![], NONE);
    p.key(K::Enter, NONE);
    assert!(p.app.how.ask.is_none() && p.mesh().pos.len() == 9);
    // Center on the Edit tab; Alt takes two axes.
    let mut p = Play::cube();
    p.high = 1300.0;
    p.app.demo("run=New Mesh,unit=cube,cx=2,cy=3,cz=4,drop,mode=p");
    p.press_side("Edit");
    p.step(vec![], NONE);
    p.press("X");
    let mid = |p: &Play| p.mesh().bounds_all().map(|(a, b)| (a + b) * 0.5).unwrap();
    assert!(mid(&p).distance(Vec3::new(0.0, 3.0, 4.0)) < 1e-4, "{}", mid(&p));
    p.step(vec![], NONE);
    p.press("All");
    assert!(mid(&p).length() < 1e-4);
}

#[test]
fn menus_by_mouse() {
    let mut p = Play::cube();
    p.high = 1300.0;
    p.step(vec![], NONE);
    let open = |p: &mut Play, l: &[&str]| {
        for n in l {
            p.press(n);
            (0..3).for_each(|_| p.step(vec![], NONE));
        }
    };
    open(&mut p, &["Edit", "Symmetry"]);
    open(&mut p, &["X"]);
    assert_eq!(p.app.sym, Some(0));
    // A whole way down: a new item with a sphere.
    let n = p.app.scene.items.len();
    open(&mut p, &["Geometry", "Unit Primitives", "In New Mesh", "Sphere"]);
    assert_eq!(p.app.scene.items.len(), n + 1);
    assert!(p.mesh().polys.len() > 100);
    p.app.run(Cmd::Drop);
    // Grey rows do nothing and stay open.
    open(&mut p, &["Dynamics", "Make Soft Body"]);
    assert_eq!(p.app.scene.items.len(), n + 1);
    p.key(K::Escape, NONE);
    p.app.show_about = false;
    p.step(vec![], NONE);
    open(&mut p, &["Help", "About OdoCraft"]);
    assert!(p.app.show_about);
    p.step(vec![], NONE);
    assert!(p.app.logo.as_ref().is_some_and(|t| t.size() == [512, 512]), "the logo shows there");
}

#[test]
fn new_keys() {
    let alt = Modifiers::ALT;
    let shift = Modifiers::SHIFT;
    let ctrl = Modifiers { ctrl: true, command: true, ..NONE };
    let mut p = Play::cube();
    p.key(K::S, alt);
    assert!(p.app.act == Act::Selection);
    p.key(K::A, alt);
    assert!(p.app.act == Act::Auto);
    p.key(K::G, NONE);
    assert_eq!(p.app.sess.as_ref().map(|s| s.kind), Some(Kind::EdgeSlice));
    p.key(K::Q, NONE);
    p.key(K::D, shift);
    assert!(matches!(p.app.how.ask, Some(Ask::Form { f: Form::Subdivide, .. })));
    p.step(vec![], NONE);
    p.key(K::Escape, NONE);
    assert!(p.app.how.ask.is_none());
    p.key(K::Tab, shift);
    assert!(p.mesh().has_subd());
    p.key(K::Tab, NONE);
    // Remove closes the gap where Delete leaves a hole.
    p.app.demo("mode=e,edge=0");
    p.key(K::Backspace, NONE);
    assert_eq!(p.mesh().polys.len(), 5);
    p.key(K::Z, ctrl);
    p.app.demo("mode=v,vert=0,vert=3");
    p.key(K::F8, NONE);
    assert!(p.app.preview);
}
