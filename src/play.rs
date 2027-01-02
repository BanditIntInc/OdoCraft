//! Uses the whole program the way a person would: mouse, keys and typing.
use crate::app::*;
use crate::mesh::*;
use crate::tools::Kind;
use glam::Vec3;
use eframe::egui::{self, Event, Key, Modifiers, PointerButton as Btn, Pos2};

pub struct Play {
    ctx: egui::Context,
    pub app: App,
    t: f64,
    /// Every labelled thing in the last picture and where it is.
    seen: Vec<(String, egui::Rect)>,
    /// Height of the window.
    pub high: f32,
}
const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
pub fn ctrl() -> Modifiers {
    Modifiers { ctrl: true, command: true, ..Default::default() }
}

impl Play {
    pub fn new() -> Play {
        let ctx = egui::Context::default();
        crate::ui::theme(&ctx);
        ctx.enable_accesskit();
        let app = App::new(ctx.clone(), None);
        let mut p = Play { ctx, app, t: 0.0, seen: vec![], high: 900.0 };
        p.step(vec![], NONE);
        p.step(vec![], NONE);
        p
    }
    /// One picture of the window with these things happening in it.
    pub fn step(&mut self, mut events: Vec<Event>, m: Modifiers) {
        events.insert(0, Event::ModifiersChanged(m));
        self.t += 0.05;
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1600.0, self.high))),
            time: Some(self.t),
            focused: true,
            events,
            ..Default::default()
        };
        if !self.ctx.egui_wants_keyboard_input() && self.app.ask.is_none() && self.app.how.ask.is_none() {
            self.app.keys(&mut raw);
        }
        let app = &mut self.app;
        let mut out = self.ctx.clone().run_ui(raw, |ui| app.frame(ui));
        out.textures_delta.clear();
        if let Some(u) = out.platform_output.accesskit_update.take() {
            self.seen = u
                .nodes
                .iter()
                .filter_map(|(_, n)| {
                    let b = n.bounds()?;
                    let t = n.label().or(n.value())?;
                    Some((t.to_string(), egui::Rect::from_min_max(Pos2::new(b.x0 as f32, b.y0 as f32), Pos2::new(b.x1 as f32, b.y1 as f32))))
                })
                .collect();
        }
    }
    fn to(&mut self, p: (f32, f32), m: Modifiers) {
        self.step(vec![Event::PointerMoved(p.into())], m);
    }
    fn button(&mut self, p: (f32, f32), b: Btn, down: bool, m: Modifiers) {
        self.step(vec![Event::PointerButton { pos: p.into(), button: b, pressed: down, modifiers: m }], m);
    }
    pub fn click(&mut self, p: (f32, f32), m: Modifiers) {
        self.t += 1.0;
        self.to(p, m);
        self.button(p, Btn::Primary, true, m);
        self.button(p, Btn::Primary, false, m);
        self.step(vec![], NONE);
    }
    pub fn path(&mut self, pts: &[(f32, f32)], b: Btn, m: Modifiers) {
        self.t += 1.0;
        self.to(pts[0], m);
        self.button(pts[0], b, true, m);
        for w in pts.windows(2) {
            for i in 1..=6 {
                let k = i as f32 / 6.0;
                self.to((w[0].0 + (w[1].0 - w[0].0) * k, w[0].1 + (w[1].1 - w[0].1) * k), m);
            }
        }
        self.button(*pts.last().unwrap(), b, false, m);
        self.step(vec![], NONE);
    }
    pub fn drag(&mut self, a: (f32, f32), b: (f32, f32), m: Modifiers) {
        self.path(&[a, b], Btn::Primary, m);
    }
    pub fn key(&mut self, k: Key, m: Modifiers) {
        for pressed in [true, false] {
            self.step(vec![Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: m }], m);
        }
    }
    /// Where something with this label is.
    fn find(&self, label: &str, side: bool) -> egui::Rect {
        // Side tabs are the narrow ones.
        let mut l = self.seen.iter().filter(|s| s.0 == label && (!side || s.1.width() < 23.0)).map(|s| s.1);
        let r = l.next();
        r.unwrap_or_else(|| panic!("no \"{label}\" in the window: {:?}", self.seen.iter().map(|s| &s.0).collect::<Vec<_>>()))
    }
    pub fn press(&mut self, label: &str) {
        let c = self.find(label, false).center();
        self.click((c.x, c.y), NONE);
    }
    /// The middle of the thing with this label.
    pub fn spot(&self, label: &str) -> (f32, f32) {
        let c = self.find(label, false).center();
        (c.x, c.y)
    }
    pub fn press_shelf(&mut self, label: &str) {
        let r = self.seen.iter().find(|s| s.0 == label && (20.0..42.0).contains(&s.1.center().y)).expect("a shelf").1;
        self.click((r.center().x, r.center().y), NONE);
    }
    pub fn press_side(&mut self, label: &str) {
        let c = self.find(label, true).center();
        self.click((c.x, c.y), NONE);
    }
    /// Where a point of the scene is in the window.
    pub fn at(&self, p: Vec3) -> (f32, f32) {
        let (q, _) = self.app.last_view.project(p);
        (self.app.view_at.left() + q.x, self.app.view_at.top() + q.y)
    }
    pub fn stroke(&mut self, a: Vec3, b: Vec3) {
        let (a, b) = (self.at(a), self.at(b));
        self.drag(a, b, NONE);
    }
    pub fn mesh(&self) -> &Mesh {
        self.app.scene.mesh().expect("a mesh is active")
    }
    pub fn cube() -> Play {
        let mut p = Play::new();
        p.app.run(Cmd::Unit(Kind::Cube));
        p.key(Key::Q, NONE);
        assert_eq!(p.mesh().polys.len(), 6);
        assert!(p.app.sess.is_none());
        p
    }
}
/// Spots on the unit cube, and one beside it.
const FRONT: Vec3 = Vec3::new(-0.3, 0.2, 0.5);
const TOP: Vec3 = Vec3::new(0.0, 0.5, 0.0);
const SIDE: Vec3 = Vec3::new(0.5, 0.1, 0.1);
const VOID: (f32, f32) = (400.0, 700.0);

pub fn sound(m: &Mesh, what: &str) {
    let n = m.pos.len() as u32;
    assert!(m.pos.iter().all(|p| p.is_finite()), "{what}: broken position");
    for p in &m.polys {
        assert!(p.v.iter().all(|v| *v < n), "{what}: polygon points at a missing vertex");
    }
    assert!(m.sel_v.iter().all(|v| *v < n), "{what}: selected vertex missing");
    assert!(m.sel_p.iter().all(|p| (*p as usize) < m.polys.len()), "{what}: selected polygon missing");
}

#[test]
fn draw_a_cube_and_undo() {
    let mut p = Play::new();
    p.press("Cube");
    assert!(p.app.sess.as_ref().is_some_and(|s| s.kind == Kind::Cube), "the button starts the tool");
    p.drag((600.0, 500.0), (900.0, 560.0), NONE);
    assert!(!p.mesh().polys.is_empty(), "dragging draws a shape");
    p.key(Key::Q, NONE);
    assert!(p.app.sess.is_none());
    let n = p.mesh().polys.len();
    for _ in 0..8 {
        p.key(Key::Z, ctrl());
    }
    assert!(p.mesh().polys.is_empty(), "undo goes back to the empty scene");
    for _ in 0..8 {
        p.key(Key::Z, Modifiers { shift: true, ..ctrl() });
    }
    assert_eq!(p.mesh().polys.len(), n, "redo brings the shape back");
}

/// What a Mac sends while Cmd is held: the Ctrl key is not part of it.
const CMD: Modifiers = Modifiers { alt: false, ctrl: false, shift: false, mac_cmd: true, command: true };

#[test]
fn cmd_takes_the_place_of_ctrl_on_a_mac() {
    let ctrl_key = Modifiers { ctrl: true, ..NONE };
    let mut p = Play::cube();
    let n = p.app.hist.undo.len();
    p.key(Key::Z, CMD);
    assert_eq!(p.app.hist.undo.len(), n - 1, "Cmd+Z undoes");
    p.key(Key::Z, Modifiers { shift: true, ..CMD });
    assert_eq!(p.app.hist.undo.len(), n, "Cmd+Shift+Z brings it back");
    // The Ctrl key of a Mac neither undoes nor counts as a plain key.
    p.key(Key::Z, ctrl_key);
    assert_eq!(p.app.hist.undo.len(), n);
    assert!(p.app.sess.is_none(), "Ctrl+Z started a tool");
    p.key(Key::T, CMD);
    assert_eq!(p.app.sess.as_ref().map(|s| s.kind), Some(Kind::SoftDrag));
    p.key(Key::Q, NONE);
    // The system keeps Cmd+H to itself, so Ctrl+H has to work.
    p.key(Key::Num3, NONE);
    let at = p.at(FRONT);
    p.click(at, NONE);
    p.key(Key::H, NONE);
    assert_eq!(p.mesh().polys.iter().filter(|q| q.hidden).count(), 1);
    p.key(Key::H, ctrl_key);
    assert_eq!(p.mesh().polys.iter().filter(|q| q.hidden).count(), 5);
    p.key(Key::U, NONE);
    // With the mouse: Shift adds, Cmd takes away.
    p.app.run(Cmd::SelNone);
    p.click(at, NONE);
    assert_eq!(p.mesh().sel_p.len(), 1);
    p.click(at, CMD);
    assert!(p.mesh().sel_p.is_empty(), "Cmd+click takes away");
}

#[test]
fn keys_are_called_as_on_a_mac() {
    use crate::ui::{MAC, key_names};
    assert_eq!(key_names("Ctrl + Alt + Z"), "Ctrl + Alt + Z");
    let mut p = Play::cube();
    // The menus are read once for all tests, so that must happen before.
    crate::menu::all();
    MAC.set(true);
    assert_eq!(key_names("[Alt]-Drag, Ctrl-click; Alternate (Ctrl+D)"), "[Option]-Drag, Cmd-click; Alternate (Cmd+D)");
    let old = |t: &str| t.split(|c: char| !c.is_alphanumeric()).any(|w| w == "Ctrl" || w == "Alt");
    for c in Cmd::all() {
        assert!(!old(&c.about()), "{}: {}", c.label(), c.about());
        assert!(c == Cmd::HideSwap || !old(&c.key()), "{}: {}", c.label(), c.key());
    }
    assert_eq!([Cmd::Undo.key(), Cmd::SelAll.key(), Cmd::HideSwap.key()], ["Cmd+Z", "Option+Shift+A", "Ctrl+H"]);
    p.app.show_help = true;
    p.step(vec![], NONE);
    p.step(vec![], NONE);
    assert!(p.seen.iter().any(|s| s.0 == "Cmd + Z, Cmd + Shift + Z"), "the help names the keys of a Mac");
    let left: Vec<&String> = p.seen.iter().map(|s| &s.0).filter(|t| old(t)).collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn pick_and_move() {
    let mut p = Play::cube();
    let at = p.at(FRONT);
    p.click(at, NONE);
    assert_eq!(p.mesh().sel_p.len(), 1);
    let at = p.at(TOP);
    p.click(at, SHIFT);
    assert_eq!(p.mesh().sel_p.len(), 2);
    let at = p.at(FRONT);
    p.click(at, ctrl());
    assert_eq!(p.mesh().sel_p.len(), 1);
    p.click(VOID, NONE);
    assert_eq!(p.mesh().sel_p.len(), 0);
    let at = p.at(FRONT);
    p.click(at, NONE);
    let before = p.mesh().pos.clone();
    p.key(Key::W, NONE);
    // The red arrow.
    let (a, b) = (p.at(Vec3::new(0.0, 0.0, 0.5)), p.at(Vec3::new(0.4, 0.0, 0.5)));
    let l = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    let on = |k: f32| (a.0 + (b.0 - a.0) / l * k, a.1 + (b.1 - a.1) / l * k);
    p.drag(on(55.0), on(115.0), NONE);
    let after = p.mesh().pos.clone();
    let moved: Vec<_> = before.iter().zip(&after).map(|(a, b)| *b - *a).filter(|d| d.length() > 1e-5).collect();
    assert_eq!(moved.len(), 4, "only the picked face moves");
    assert!(moved.iter().all(|d| d.x > 0.1 && d.y.abs() < 1e-5 && d.z.abs() < 1e-5), "only along X: {moved:?}");
    p.key(Key::Z, ctrl());
    assert_eq!(p.mesh().pos, before, "one step back");
}

#[test]
fn bevel_twice() {
    let mut p = Play::cube();
    let at = p.at(FRONT);
    p.click(at, NONE);
    p.key(Key::B, NONE);
    p.drag((500.0, 300.0), (470.0, 270.0), NONE);
    assert_eq!(p.mesh().polys.len(), 10);
    p.drag((500.0, 300.0), (490.0, 260.0), SHIFT);
    assert_eq!(p.mesh().polys.len(), 14, "Shift starts the tool again on the result");
    p.key(Key::Z, ctrl());
    assert_eq!(p.mesh().polys.len(), 10);
    p.key(Key::Q, NONE);
    sound(p.mesh(), "bevel");
}

#[test]
fn edges_and_loops() {
    let mut p = Play::cube();
    p.key(Key::Num2, NONE);
    // The upright edge nearest to the eye.
    let at = p.at(Vec3::new(0.5, -0.1, 0.5));
    p.click(at, NONE);
    assert_eq!(p.mesh().sel_e.len(), 1);
    p.key(Key::C, ALT);
    p.click(at, NONE);
    assert_eq!(p.mesh().polys.len(), 10, "a loop cut goes round four faces");
    p.key(Key::Q, NONE);
    sound(p.mesh(), "loop slice");
    p.key(Key::Num2, NONE);
    let at = p.mesh().pos[8..].iter().filter(|v| v.z > 0.4).sum::<Vec3>() * 0.5;
    let at = p.at(at);
    p.click(at, NONE);
    assert_eq!(p.mesh().sel_e.len(), 1);
    p.key(Key::L, NONE);
    assert_eq!(p.mesh().sel_e.len(), 4, "the whole loop");
}

#[test]
fn lasso_round_everything() {
    let mut p = Play::cube();
    p.key(Key::Num1, NONE);
    let v = p.app.view_at.shrink(110.0);
    let ring = [(v.left(), v.top()), (v.right(), v.top()), (v.right(), v.bottom()), (v.left(), v.bottom()), (v.left(), v.top() + 10.0)];
    p.path(&ring, Btn::Secondary, NONE);
    assert_eq!(p.mesh().sel_v.len(), 7, "the corner behind stays out");
    p.path(&ring, Btn::Middle, NONE);
    assert_eq!(p.mesh().sel_v.len(), 8, "the middle button goes through");
}

#[test]
fn looking_around() {
    let mut p = Play::cube();
    let steps = p.app.hist.undo.len();
    let (yaw, dist, c) = (p.app.views[1].yaw, p.app.views[1].dist, p.app.views[1].center);
    p.drag(VOID, (500.0, 650.0), ALT);
    assert!((p.app.views[1].yaw - yaw).abs() > 0.1);
    p.drag(VOID, (500.0, 650.0), Modifiers { shift: true, ..ALT });
    assert!(p.app.views[1].center.distance(c) > 0.01);
    p.step(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, 1.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: NONE }], NONE);
    assert!(p.app.views[1].dist < dist);
    assert_eq!(p.app.hist.undo.len(), steps, "looking around is not an edit");
    p.key(Key::A, NONE);
    p.app.run(Cmd::Quad);
    p.drag((400.0, 300.0), (450.0, 320.0), Modifiers { shift: true, ..ALT });
    assert_eq!(p.app.focus_view, 0);
}

#[test]
fn typing_a_size() {
    let mut p = Play::new();
    p.app.run(Cmd::Unit(Kind::Cube));
    p.step(vec![], NONE);
    // The Size X field.
    let r = p.find("Size X", false);
    p.click((r.right() - 60.0, r.center().y), NONE);
    p.key(Key::A, ctrl());
    p.step(vec![Event::Text("2 m".into())], NONE);
    p.key(Key::Enter, NONE);
    p.step(vec![], NONE);
    let w = p.mesh().pos.iter().fold(0f32, |a, v| a.max(v.x.abs()));
    assert!((w - 1.0).abs() < 1e-4, "two metres wide, got {}", w * 2.0);
    // Letters typed in a field are not shortcuts.
    assert!(p.app.sess.as_ref().is_some_and(|s| s.kind == Kind::Cube));
}

#[test]
fn cut_across() {
    let mut p = Play::cube();
    p.key(Key::C, SHIFT);
    p.drag((480.0, 480.0), (1100.0, 500.0), NONE);
    p.key(Key::Q, NONE);
    assert_eq!(p.mesh().polys.len(), 10, "four sides are cut in two");
    sound(p.mesh(), "slice");
}

#[test]
fn delete_and_smooth() {
    let mut p = Play::cube();
    let at = p.at(SIDE);
    p.click(at, NONE);
    p.key(Key::Delete, NONE);
    assert_eq!(p.mesh().polys.len(), 5);
    p.key(Key::Tab, NONE);
    assert!(p.mesh().polys.iter().all(|q| q.subd));
    p.key(Key::Tab, NONE);
    assert!(p.mesh().polys.iter().all(|q| !q.subd));
    p.key(Key::Num5, NONE);
    let at = p.at(FRONT);
    p.click(at, NONE);
    assert_eq!(p.app.scene.sel.len(), 1);
}

/// Thousands of random clicks, drags and keys. Nothing may crash or break a mesh.
fn wild(seed: u64, rounds: u32) -> std::collections::BTreeSet<String> {
    let mut did = std::collections::BTreeSet::new();
    let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut rnd = move |n: u32| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        ((x >> 20) % n as u64) as u32
    };
    let keys = [
        Key::W, Key::E, Key::R, Key::Y, Key::T, Key::B, Key::X, Key::Z, Key::F, Key::C, Key::V, Key::L, Key::D, Key::P, Key::H, Key::U, Key::Q,
        Key::Tab, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Delete, Key::Backspace, Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft,
        Key::ArrowRight, Key::ArrowUp, Key::ArrowDown, Key::OpenBracket, Key::CloseBracket, Key::Space, Key::Escape, Key::A,
    ];
    let mut p = Play::cube();
    let mut high = crate::cap::peak();
    let mut last = String::new();
    for i in 0..rounds {
        let m = match rnd(8) {
            0 => SHIFT,
            1 => ctrl(),
            2 => ALT,
            _ => NONE,
        };
        let at = (260.0 + rnd(1050) as f32, 100.0 + rnd(740) as f32);
        let near = (600.0 + rnd(380) as f32, 290.0 + rnd(390) as f32);
        match rnd(13) {
            0..=3 => {
                let k = keys[rnd(keys.len() as u32) as usize];
                last = format!("{k:?} {m:?}");
                p.key(k, m);
            }
            4 => {
                let k = Kind::ALL[rnd(Kind::ALL.len() as u32) as usize];
                last = format!("{k:?}");
                p.app.run(Cmd::Tool(k));
            }
            5 | 6 => p.click(near, m),
            7 | 8 => p.drag(near, at, m),
            9 => p.path(&[at, near, (300.0, 200.0), at], if m == SHIFT { Btn::Middle } else { Btn::Secondary }, NONE),
            // Hair, particles and their brushes.
            11 if rnd(2) == 0 => {
                let l: Vec<&str> = crate::kits::all().iter().filter(|t| matches!(t.0, "Hair Tools" | "Particle Tools" | "Particles")).flat_map(|t| &t.1).flat_map(crate::kits::bits).filter_map(|b| if let crate::menu::To::Word(w) = b.to { Some(w) } else { None }).collect();
                let w = l[rnd(l.len() as u32) as usize];
                last = w.into();
                p.app.kit_do(w);
                if rnd(3) == 0 {
                    p.app.playing = !p.app.playing;
                }
            }
            11 if rnd(3) == 0 => p.click((350.0 + rnd(940) as f32, 31.0), NONE),
            // The toolbox and the tool's settings.
            10 => match rnd(6) {
                // The tool bar, the buttons above the view, and the lists on the right.
                0 => p.click((5.0 + rnd(1590) as f32, 57.0), m),
                1 => p.click((250.0 + rnd(900) as f32, 86.0), NONE),
                2 => p.click((1165.0 + rnd(425) as f32, 80.0 + rnd(780) as f32), m),
                _ => p.click((4.0 + rnd(228) as f32, 78.0 + rnd(790) as f32), NONE),
            },
            _ => {
                let a = (1340.0 + rnd(230) as f32, 495.0 + rnd(360) as f32);
                p.drag(a, (a.0 + rnd(80) as f32 - 40.0, a.1), NONE)
            }
        }
        // A single step that needs a lot of memory is worth a look.
        if crate::cap::peak() > high + (200 << 20) {
            high = crate::cap::peak();
            eprintln!("seed {seed} step {i} after {last}: {} MB, log {:?}, {:?}", high >> 20, p.app.log.iter().rev().take(3).collect::<Vec<_>>(), p.app.sess.as_ref().map(|s| (s.kind, s.params.0.iter().map(|a| (a.key, a.val)).collect::<Vec<_>>())));
        }
        if p.app.ask.is_some() {
            p.app.ask = None;
        }
        p.app.how.ask = None;
        did.extend(p.app.log.last().cloned());
        assert!(p.app.views.iter().all(|v| v.center.is_finite() && v.dist.is_finite()), "seed {seed} step {i} after {last}: broken view");
        for it in &p.app.scene.items {
            if let crate::scene::What::Mesh(m) = &it.what {
                let how = p.app.sess.as_ref().map(|s| (s.kind, s.center, s.params.0.iter().map(|a| (a.key, a.val)).collect::<Vec<_>>(), s.base.pos.iter().all(|p| p.is_finite())));
                sound(m, &format!("seed {seed} step {i} after {last}, {:?}, {how:?}", p.app.log.last()));
            }
        }
        // Keep the model small and near.
        if p.app.scene.mesh().is_none_or(|m| m.polys.len() > 1500 || m.polys.is_empty()) || i % 60 == 59 {
            p = Play::cube();
            if rnd(2) == 0 {
                p.key(Key::Tab, NONE);
            }
        }
    }
    did
}
#[test]
fn wild_1() {
    wild(1, 500);
}
#[test]
fn wild_2() {
    wild(2, 500);
}
#[test]
fn wild_3() {
    wild(3, 500);
}
#[test]
fn wild_4() {
    wild(4, 500);
}
/// The long version: `cargo test wild_long -- --ignored --nocapture`
#[test]
#[ignore]
fn wild_long() {
    // 48 runs wait in one line, so no thread is idle while another still has several to do.
    // Only a few at a time: each one holds scenes, steps back and pictures of its own.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let work = || {
        let mut did = std::collections::BTreeSet::new();
        loop {
            let k = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if k >= 48 {
                return did;
            }
            did.extend(wild(100 + k, 1500));
        }
    };
    let t: Vec<_> = (0..8).map(|_| std::thread::spawn(work)).collect();
    let mut all = std::collections::BTreeSet::new();
    let mut bad = 0;
    for h in t {
        match h.join() {
            Ok(s) => all.extend(s),
            Err(_) => bad += 1,
        }
    }
    println!("{} different edits: {:?}", all.len(), all);
    assert_eq!(bad, 0);
}
#[test]
#[ignore]
fn wild_pair() {
    let t = [113, 130].map(|k| std::thread::spawn(move || wild(k, 1500)));
    assert!(t.map(|h| h.join().is_ok()).iter().all(|o| *o));
}
