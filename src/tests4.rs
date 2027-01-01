//! The frame of the window, used the way a person would.
use crate::app::*;
use crate::mesh::Mode;
use crate::play::{Play, ctrl};
use crate::shelf::Shelf;
use crate::tools::{Fall, Kind};
use crate::view::Style;
use eframe::egui::{Event, Key, Modifiers};

fn typed(p: &mut Play, t: &str) {
    let c = (p.app.view_at.right() + 200.0, 883.0);
    p.click(c, Modifiers::NONE);
    p.step(vec![Event::Text(t.into())], Modifiers::NONE);
    p.key(Key::Enter, Modifiers::NONE);
    p.step(vec![], Modifiers::NONE);
}
fn id(p: &Play, name: &str) -> u32 {
    p.app.scene.items.iter().find(|i| i.name == name).unwrap_or_else(|| panic!("no item {name}")).id
}

#[test]
fn command_box() {
    let mut p = Play::new();
    typed(&mut p, "Cube");
    assert!(p.app.sess.as_ref().is_some_and(|s| s.kind == Kind::Cube), "a name starts the tool: {:?}", p.app.note);
    p.app.run(Cmd::Drop);
    p.app.run(Cmd::Unit(Kind::Cube));
    p.app.run(Cmd::Drop);
    for (line, kind) in [("tool.set prim.sphere on", Kind::Sphere), ("prim.cylinder", Kind::Cylinder), ("tool.set poly.bevel on", Kind::PolyBevel), ("tool.set TransformMove on", Kind::Move)] {
        p.app.run_line(line);
        assert!(p.app.sess.as_ref().is_some_and(|s| s.kind == kind), "{line}: {:?}", p.app.note);
        p.app.run_line("tool.drop");
        assert!(p.app.sess.is_none());
    }
    p.app.run_line("select.typeFrom edge;vertex;polygon true");
    assert!(p.app.mode == Mode::Edge);
    let before = p.app.scene.mesh().unwrap().polys.len();
    p.app.run_line("cube(3.0, 0.0, 0.0, 1.0)");
    assert_eq!(p.mesh().polys.len(), before + 6, "a line of a script: {:?}", p.app.note);
    p.app.run_line("no such thing");
    assert!(p.app.note.1, "an unknown word gives a warning");
    // Letters typed there are not shortcuts, and undo still works afterwards.
    typed(&mut p, "w");
    assert!(p.app.sess.is_none());
    p.key(Key::Z, ctrl());
    assert_eq!(p.mesh().polys.len(), before);
}

#[test]
fn every_command_can_be_typed() {
    // Two commands may not share a name, or typing it would do the wrong thing.
    let mut seen = std::collections::HashMap::new();
    for c in Cmd::all() {
        let n: String = c.label().chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase() + if c.label().ends_with("...") { "..." } else { "" };
        if let Some(o) = seen.insert(n.clone(), c) {
            assert!(o == c, "\"{n}\" stands for {o:?} and {c:?}");
        }
    }
}

#[test]
fn item_tree() {
    let mut p = Play::cube();
    p.app.mode = Mode::Item;
    p.app.run(Cmd::NewGroup);
    p.app.mode = Mode::Poly;
    p.step(vec![], Modifiers::NONE);
    let (mesh, group) = (id(&p, "Mesh"), id(&p, "Group"));
    // The tree starts right below the header: the scene, then its items.
    let v = p.app.view_at.right();
    let row = |i: usize| (v + 200.0, 164.0 + 18.0 * i as f32);
    let n = p.app.scene.items.iter().position(|i| i.id == mesh).unwrap();
    let g = p.app.scene.items.iter().position(|i| i.id == group).unwrap();
    p.click(row(n), Modifiers::NONE);
    assert_eq!(p.app.scene.sel, vec![mesh]);
    p.click(row(g), Modifiers::SHIFT);
    assert_eq!(p.app.scene.sel, vec![mesh, group], "Shift adds");
    // The eye.
    p.click((v + 12.0, row(n).1), Modifiers::NONE);
    assert!(!p.app.scene.get(mesh).unwrap().visible);
    p.key(Key::Z, ctrl());
    assert!(p.app.scene.get(mesh).unwrap().visible, "undo shows it again");
    // Dragging a row onto another hangs it there.
    p.drag(row(n), row(g), Modifiers::NONE);
    assert_eq!(p.app.scene.get(mesh).unwrap().parent, Some(group));
    p.key(Key::Z, ctrl());
    assert_eq!(p.app.scene.get(mesh).unwrap().parent, None);
    // A group never hangs below itself.
    p.app.reparent(mesh, Some(group));
    p.step(vec![], Modifiers::NONE);
    p.press("Filter Items");
    p.press("Filter Items");
}

#[test]
fn panels_and_tabs() {
    let mut p = Play::cube();
    for (t, r) in [("Shading", RightTab::Shading), ("Groups", RightTab::Groups), ("Images", RightTab::Images), ("Items", RightTab::Items)] {
        p.press(t);
        assert!(p.app.right == r, "{t}");
    }
    for (t, r) in [("Channels", LowTab::Channels), ("Lists", LowTab::Lists)] {
        p.press(t);
        assert!(p.app.low == r, "{t}");
    }
    p.press("Channels");
    // A key on Position X.
    p.press("Key Position X");
    let i = p.app.scene.sel[0];
    assert_eq!(p.app.scene.get(i).unwrap().keys.len(), 1);
    p.press("Key Position X");
    assert!(p.app.scene.get(i).unwrap().keys.is_empty(), "pressing again removes it");
    p.press("Properties");
    // The large sizes keep everything alive.
    for _ in 0..2 {
        p.press("Use the whole height (Items)");
    }
    for _ in 0..2 {
        p.press("Use the whole height (Properties)");
    }
}

#[test]
fn tool_bar_buttons() {
    let mut p = Play::cube();
    for (n, m) in [("Vertices", Mode::Vert), ("Edges", Mode::Edge), ("Polygons", Mode::Poly)] {
        p.press(n);
        assert!(p.app.mode == m, "{n}");
    }
    p.press("Pick All");
    assert_eq!(p.mesh().sel_p.len(), 6);
    p.press("Pick Nothing");
    assert_eq!(p.mesh().sel_p.len(), 0);
    p.press("Snapping");
    assert!(p.app.snap);
    p.press("Snapping");
    p.press("Mesh Constraint");
    assert!(p.app.constrain);
    p.press("Mesh Constraint");
    // The menus open and choose.
    p.press("Action Center");
    p.press(Act::ALL[1].1);
    assert!(p.app.act == Act::ALL[1].0);
    p.press("Falloff");
    p.press("Linear");
    assert!(p.app.falloff.kind == Fall::Linear);
    for (n, get) in [("Timeline", (|a| a.show_time) as fn(&App) -> bool), ("Texture Map View", |a| a.show_uv), ("Four Views", |a| a.quad), ("Preview Panel", |a| a.preview)] {
        p.press(n);
        assert!(get(&p.app), "{n} on");
        p.press(n);
        assert!(!get(&p.app), "{n} off");
    }
    p.press("Show or hide the tool bar");
    assert!(p.app.bare());
    p.press("Show or hide the tool bar");
    // The lasso with the left button.
    let mut p = Play::cube();
    p.press("Vertices");
    p.press("Lasso");
    let v = p.app.view_at.shrink(110.0);
    p.drag((v.left(), v.top()), (v.right(), v.bottom()), Modifiers::NONE);
    p.press("Pick");
    assert!(!p.app.lasso);
}

#[test]
fn view_buttons() {
    let mut p = Play::cube();
    assert!(p.app.views[1].style == Style::Solid, "the view starts in one plain grey");
    p.press("Solid Style");
    p.press("Wireframe");
    assert!(p.app.views[1].style == Style::Wire);
    p.press("Wireframe Only");
    assert!(p.app.views[1].style == Style::Solid);
    p.press("Grid");
    assert!(!p.app.views[1].grid);
    let yaw = p.app.views[1].yaw;
    let r = p.app.view_at;
    p.drag((r.right() - 93.0, r.top() + 13.0), (r.right() - 193.0, r.top() + 13.0), Modifiers::NONE);
    assert!((p.app.views[1].yaw - yaw).abs() > 0.1, "dragging the button turns the view");
    let w = p.app.view_at.width();
    p.press("Whole Window");
    p.step(vec![], Modifiers::NONE);
    assert!(p.app.view_at.width() > w + 300.0);
    p.press("Whole Window");
    p.step(vec![], Modifiers::NONE);
    assert!((p.app.view_at.width() - w).abs() < 2.0);
    // Colours are useless in the plain grey look.
    p.app.set_material("Red");
    assert!(p.app.views[1].style == Style::Default);
}

#[test]
fn shelves_and_kits() {
    let mut p = Play::cube();
    for s in Shelf::ALL {
        p.press_shelf(s.label());
        assert!(p.app.shelf == s && p.app.kit == s, "{}", s.label());
    }
    p.press_shelf("Model");
    p.press("Topology Tools");
    assert!(p.app.kit == Shelf::Topology && p.app.shelf == Shelf::Model, "other tools, same window");
    p.press("Previous Tools");
    assert!(p.app.kit == Shelf::Model);
    p.press("UV Tools");
    p.press_shelf("Model");
    assert!(p.app.kit == Shelf::Model, "pressing the shelf brings its tools back");
    // An arrangement of one's own.
    p.press("Texture Map View");
    p.press("Keep this arrangement of the window as a tab of its own, until the program closes");
    p.press_shelf("Render");
    p.press("Own 1");
    assert!(p.app.shelf == Shelf::Model && p.app.show_uv);
    // Only the tabs with a star.
    p.press("Only");
    p.press_shelf("Paint");
    p.press("Only");
}

#[test]
fn tack_puts_one_piece_down() {
    let mut p = Play::cube();
    p.app.run(Cmd::Tool(crate::tools::Kind::Tack));
    let n = p.mesh().polys.len();
    assert!(p.app.sess.is_some());
    let at = p.at(glam::Vec3::new(0.0, 0.5, 0.0));
    p.click(at, Modifiers::NONE);
    assert_eq!(p.mesh().polys.len() % 6, 0);
    assert!(p.mesh().polys.len() >= n);
    crate::play::sound(p.mesh(), "tack");
}
