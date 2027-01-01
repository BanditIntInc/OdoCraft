//! Particles in the program: making their items, their forms, turning them into meshes and curves
//! and back, and how they look in the view.
use crate::app::*;
use crate::grains::*;
use crate::mesh::*;
use crate::props::{dead, list_row, push, tickbox};
use crate::scene::*;
use crate::tools::*;
use crate::ui::*;
use crate::gl::Geo;
use crate::wool::{sheet, sheet_all};
use eframe::egui::{self, Ui};
use glam::{Mat4, Vec3};
use std::sync::Arc;

/// A list of items to pick from, with "(none)" or another word for nothing first.
fn item_list(ui: &mut Ui, label: &str, none: &str, now: &mut Option<u32>, l: &[(u32, String)]) -> bool {
    let names: Vec<&str> = [none].into_iter().chain(l.iter().map(|x| x.1.as_str())).collect();
    let mut k = now.and_then(|n| l.iter().position(|x| x.0 == n)).map_or(0, |k| k + 1);
    let c = list_row(ui, label, &mut k, &names);
    if c {
        *now = k.checked_sub(1).map(|k| l[k].0);
    }
    c
}
fn named(s: &Scene, f: impl Fn(&Item) -> bool) -> Vec<(u32, String)> {
    s.items.iter().filter(|i| f(i)).map(|i| (i.id, i.name.clone())).collect()
}
fn gives(i: &Item) -> bool {
    matches!(&i.what, What::Grains(g) if g.sort.gives())
}
/// The form of a particle item.
pub fn grain_form(ui: &mut Ui, s: &Scene, id: u32, g: &mut Grain) -> bool {
    let mut any = false;
    if section(ui, g.sort.label()) {
        let fall = g.p.0.iter().position(|a| a.key == "fall").unwrap_or(g.p.0.len());
        any |= sheet_all(ui, &mut g.p, 0, fall);
        if g.sort == Sort::Expression {
            let (r, _) = crate::props::line(ui, "Expression", 18.0, false);
            any |= crate::props::text_in(ui, r, "Expression", &mut g.text);
            if !sound_formula(&g.text) {
                crate::paint::note(ui, "This formula cannot be read yet");
            }
            crate::paint::note(ui, "Names: A B C D, i (number in the list), id, n, x y z, age, speed, rand; sin(), cos(), abs() and so on. The result times Position, Rotation and Scale moves every particle.");
        }
        let meshes = || named(s, |i| i.mesh().is_some_and(|m| !m.pos.is_empty()));
        if g.sort.on_mesh() {
            let to = if g.sort == Sort::Snap { &mut g.sim } else { &mut g.of };
            any |= item_list(ui, "Mesh", "(none)", to, &meshes());
        }
        if g.sort == Sort::Source {
            any |= item_list(ui, "Source", "All Other Particles", &mut g.of, &meshes());
        }
        if g.sort.changes() {
            any |= item_list(ui, "Particles", "(none)", &mut g.of, &named(s, |i| i.id != id && gives(i)));
        }
        if !g.sort.gives() {
            any |= item_list(ui, "Simulation", "Every One", &mut g.sim, &named(s, |i| matches!(&i.what, What::Grains(g) if g.sort == Sort::Sim)));
        }
        if let Some(l) = s.dust.of(id) {
            dead(ui, &[&format!("Particles Now={}", l.len())]);
        }
    }
    if g.p.has("fall") && section(ui, "Falloff") {
        any |= sheet(ui, &mut g.p, &["fall", "range", "core", "decayMode"]);
    }
    any
}
/// The form of a replicator that stands on particles.
pub fn feed_form(ui: &mut Ui, s: &Scene, f: &mut Feed) -> bool {
    let mut any = false;
    let mut from = Some(f.from);
    any |= item_list(ui, "Point Source", "(none)", &mut from, &named(s, |i| gives(i) || i.feed.is_none() && i.mesh().is_some_and(|m| !m.pos.is_empty())));
    f.from = from.unwrap_or(0);
    any |= num_row(ui, "Density", &mut f.density, Unit::Pct, 0.0, 1.0);
    any |= crate::props::int_row(ui, "Random Seed", &mut f.seed, 0, 1_000_000);
    any |= num_row(ui, "Base Scale", &mut f.base, Unit::Pct, 0.0001, 1000.0);
    any |= row(ui, "", |ui, _| tickbox(ui, &mut f.fly, "Align to Path")).changed();
    for (n, v, u) in [("Random Offset", &mut f.offset, Unit::Dist), ("Random Twist", &mut f.twist, Unit::Angle), ("Random Scale", &mut f.scale, Unit::Pct)] {
        for (a, x) in ["X", "Y", "Z"].iter().enumerate() {
            any |= num_row(ui, &if a == 0 { format!("{n} X") } else { x.to_string() }, &mut v[a], u, 0.0, 1e5);
        }
    }
    any |= row(ui, "", |ui, _| tickbox(ui, &mut f.uniform, "Uniform Scale")).changed();
    any
}

impl App {
    pub fn grain_can(&self, w: &str) -> bool {
        let s = &self.scene;
        let (k, v) = w.split_once(' ').unwrap_or((w, ""));
        let mesh = || s.mesh().is_some_and(|m| !m.pos.is_empty());
        match k {
            "new" => match Sort::ALL.iter().find(|x| x.word() == v) {
                Some(Sort::Line | Sort::Path) => s.items.iter().any(|i| i.mesh().is_some_and(|m| !m.curves.is_empty())),
                Some(x) if x.on_mesh() => mesh(),
                _ => true,
            },
            "tomesh" | "tocurves" | "tocloud" => s.items.iter().any(gives),
            "frommesh" => mesh(),
            "replicate" => mesh() && s.items.iter().any(gives) || s.sel.len() > 1,
            "freeze" | "face" => s.sel.iter().filter_map(|i| s.get(*i)).any(|i| matches!(i.what, What::Replica(..)) || gives(i)),
            "fromcopy" => s.sel.iter().filter_map(|i| s.get(*i)).any(|i| matches!(i.what, What::Instance(_))),
            _ => true,
        }
    }
    pub fn grain_on(&self, w: &str) -> bool {
        w == "auto" && self.comb.auto
    }
    pub fn grain_do(&mut self, w: &str) -> bool {
        let (k, v) = w.split_once(' ').unwrap_or((w, ""));
        match k {
            "new" => {
                let Some(s) = Sort::ALL.iter().copied().find(|s| s.word() == v) else { return false };
                self.new_grain(s);
            }
            "tomesh" => self.grains_to_mesh(),
            "frommesh" | "tocloud" => {
                if k == "tocloud" {
                    self.grains_to_mesh();
                }
                if !self.note.1 || k == "frommesh" {
                    self.new_grain(Sort::Cloud);
                }
            }
            "tocurves" => self.grains_to_curves(),
            "auto" => {
                self.comb.auto = !self.comb.auto;
                if self.comb.auto {
                    self.say("New meshes from particles now follow them");
                } else {
                    self.scene.items.iter_mut().filter(|i| i.mesh().is_some()).for_each(|i| i.feed = None);
                    self.say("Meshes from particles stay as they are now");
                }
            }
            "replicate" => self.replicate(),
            "freeze" => self.freeze_grains(),
            "face" => {
                let Some(c) = self.scene.main_cam() else {
                    self.warn("There is no camera to look at");
                    return true;
                };
                let l: Vec<u32> = self.scene.sel.iter().copied().filter(|i| self.scene.get(*i).is_some_and(|i| i.feed.is_some())).collect();
                if l.is_empty() {
                    self.warn("Select a replicator that stands on particles first");
                    return true;
                }
                let _ = c;
                self.remember("Replicator Face Camera");
                for r in l {
                    let from = self.scene.get(r).unwrap().feed.as_ref().unwrap().from;
                    let mut g = Grain::new(Sort::LookAt);
                    g.p.set("target", 3.0);
                    g.of = Some(from);
                    let m = self.scene.add(Sort::LookAt.label(), What::Grains(Box::new(g)));
                    self.scene.get_mut(r).unwrap().feed.as_mut().unwrap().from = m;
                }
                self.scene.settle_dust();
                self.say("Every copy now looks at the camera");
            }
            "fromcopy" => {
                let l: Vec<(u32, u32)> = self.scene.sel.iter().filter_map(|i| Some((*i, if let What::Instance(o) = self.scene.get(*i)?.what { o } else { return None }))).collect();
                let Some(of) = l.first().map(|x| x.1) else {
                    self.warn("Select instances first");
                    return true;
                };
                self.remember("Instance to Replicator");
                self.drop_tool();
                let l: Vec<u32> = l.into_iter().filter(|x| x.1 == of).map(|x| x.0).collect();
                let at = l.iter().map(|i| self.scene.world(*i)).collect::<Vec<Mat4>>();
                let name = format!("{} Replicator", self.scene.get(of).map(|i| i.name.clone()).unwrap_or_default());
                let n = at.len();
                let id = self.scene.add(&name, What::Replica(of, Arc::new(at)));
                self.scene.delete_items(&l);
                self.select_items(vec![id]);
                self.say(format!("{n} instances became one replicator"));
            }
            "clear" => {
                forget();
                self.scene.dust = Dust::default();
                self.say("The simulation starts anew");
            }
            "save" => self.say("Simulations are worked out again from the saved scene, so there is nothing to save"),
            "now" => {
                self.scene.settle_dust();
                let n: usize = self.scene.items.iter().filter(|i| self.scene.grain(i.id).is_some_and(|g| g.sort == Sort::Sim)).filter_map(|i| self.scene.dust.of(i.id)).map(|l| l.len()).sum();
                self.say(format!("{n} particles at frame {}", self.scene.time.now.round()));
            }
            "play" => {
                self.show_time = true;
                self.playing = !self.playing;
            }
            _ => return false,
        }
        true
    }
    /// A new item of this kind, put to work right away.
    pub fn new_grain(&mut self, sort: Sort) {
        let solid = |i: &Item| match sort {
            Sort::Line | Sort::Path => i.mesh().is_some_and(|m| !m.curves.is_empty()),
            Sort::Cloud => i.mesh().is_some_and(|m| !m.pos.is_empty()),
            _ => i.mesh().is_some_and(|m| !m.polys.is_empty()),
        };
        let mesh = self.scene.sel.iter().rev().filter_map(|i| self.scene.get(*i)).chain(self.scene.items.iter()).find(|i| solid(i)).map(|i| i.id);
        if sort.on_mesh() && mesh.is_none() {
            return self.warn(match sort {
                Sort::Line | Sort::Path => "This needs a mesh with a curve. Draw one on the Curve tab first",
                _ => "This needs a mesh. Add a shape first",
            });
        }
        let from = self.scene.sel.iter().rev().filter_map(|i| self.scene.get(*i)).find(|i| gives(i)).or_else(|| self.scene.items.iter().rev().find(|i| gives(i))).map(|i| i.id);
        if sort.changes() && from.is_none() {
            return self.warn("This changes particles, and there are none yet. Add a generator or an emitter first");
        }
        self.remember(&format!("New {}", sort.label()));
        self.drop_tool();
        let mut g = Grain::new(sort);
        match sort {
            Sort::Snap => (g.of, g.sim) = (from, mesh),
            k if k.changes() => g.of = from,
            k if k.on_mesh() => g.of = mesh,
            _ => {}
        }
        if sort.emits() && self.scene.first_sim().is_none() {
            self.scene.add(Sort::Sim.label(), What::Grains(Box::new(Grain::new(Sort::Sim))));
        }
        let id = self.scene.add(sort.label(), What::Grains(Box::new(g)));
        if matches!(sort, Sort::Wind) {
            // Forces act along their own Y; a wind that blows sideways is the usual one.
            self.scene.get_mut(id).unwrap().rot.z = -90.0;
        }
        // A replicator on the particles takes the changed ones from now on.
        if sort.changes() {
            self.scene.items.iter_mut().filter(|i| i.id != id).filter_map(|i| i.feed.as_mut()).filter(|f| Some(f.from) == from).for_each(|f| f.from = id);
        }
        self.scene.settle_dust();
        self.select_items(vec![id]);
        self.low = LowTab::Properties;
        self.right = RightTab::Items;
        self.show_time |= sort.emits();
        self.say(match sort {
            k if k.emits() => "Press Play to see the particles fly. A replicator puts a shape on every one",
            Sort::Sim => "Emitters and forces work in every simulation unless they name one",
            Sort::Collider => "Particles now bounce off the mesh",
            k if k.pushes() => "The force works on all particles; turn the item to turn the force",
            Sort::Generator => "Add a replicator to put a shape on every point",
            _ => sort.label(),
        });
    }
    /// The giver of particles that a command should use.
    fn giver(&mut self) -> Option<u32> {
        self.scene.settle_dust();
        let s = &self.scene;
        // The end of a chain of modifiers counts, not its beginning.
        let end = |i: &&Item| gives(i) && !s.items.iter().any(|k| matches!(&k.what, What::Grains(g) if g.sort.changes() && g.of == Some(i.id)));
        s.sel.iter().rev().filter_map(|i| s.get(*i)).find(|i| gives(i)).or_else(|| s.items.iter().rev().find(end)).map(|i| i.id)
    }
    fn grains_to_mesh(&mut self) {
        let l = self.giver().and_then(|g| Some((g, self.scene.dust.of(g)?.clone())));
        let Some((from, l)) = l.filter(|l| !l.1.is_empty()) else {
            return self.warn("There are no particles at this frame. Press Play first, or move the time");
        };
        self.remember("Particles To Mesh");
        self.drop_tool();
        let id = self.scene.add("Particle Mesh", What::Mesh(points(&l).into()));
        if self.comb.auto {
            self.scene.get_mut(id).unwrap().feed = Some(Feed { from, ..Default::default() });
        }
        self.select_items(vec![id]);
        self.mode = Mode::Vert;
        self.say(format!("{} particles became points of a mesh", l.len()));
    }
    fn grains_to_curves(&mut self) {
        let sims: Vec<u32> = self.scene.items.iter().filter(|i| matches!(&i.what, What::Grains(g) if g.sort == Sort::Sim)).map(|i| i.id).collect();
        let Some(id) = self.scene.sel.iter().copied().find(|i| sims.contains(i)).or(sims.first().copied()) else {
            return self.warn("Only simulations leave curves behind. Add an emitter first");
        };
        self.scene.settle_dust();
        let l = self.scene.trails(id);
        if l.is_empty() {
            return self.warn("No particle has moved yet. Press Play first, or move the time");
        }
        self.remember("Particles To Curves");
        self.drop_tool();
        let mut m = Mesh::default();
        l.iter().for_each(|p| crate::curve::add(&mut m, p, Line::Curve, false));
        let k = self.scene.add("Particle Curves", What::Mesh(m.into()));
        self.select_items(vec![k]);
        self.say(format!("The ways of {} particles became curves", l.len()));
    }
    /// Puts a mesh on every particle.
    fn replicate(&mut self) {
        let polys = |i: &Item| i.mesh().is_some_and(|m| !m.polys.is_empty());
        let sel: Vec<u32> = self.scene.sel.clone();
        let of = sel.iter().filter_map(|i| self.scene.get(*i)).chain(self.scene.items.iter()).find(|i| polys(i) && i.feed.is_none()).map(|i| i.id);
        let Some(of) = of else { return self.warn("A replicator needs a mesh to repeat. Add a shape first") };
        // A second chosen mesh offers its points.
        let other = sel.iter().copied().find(|i| *i != of && self.scene.get(*i).is_some_and(|i| i.mesh().is_some()));
        let chosen = sel.iter().copied().find(|i| self.scene.get(*i).is_some_and(gives));
        let Some(from) = chosen.or(other).or_else(|| self.giver()) else {
            return self.warn("A replicator needs points. Add a generator or an emitter, or select a second mesh");
        };
        self.remember("Add Replicator");
        self.drop_tool();
        let name = format!("{} Replicator", self.scene.get(of).unwrap().name);
        let id = self.scene.add(&name, What::Replica(of, Default::default()));
        self.scene.get_mut(id).unwrap().feed = Some(Feed { from, ..Default::default() });
        self.scene.settle_dust();
        self.select_items(vec![id]);
        let n = if let Some(What::Replica(_, at)) = self.scene.get(id).map(|i| &i.what) { at.len() } else { 0 };
        self.say(if n == 0 { "The copies appear with the particles; press Play".into() } else { format!("{n} copies stand on the particles") });
    }
    /// Turns replicators and generators into plain meshes that no longer change.
    fn freeze_grains(&mut self) {
        self.scene.settle_dust();
        let l: Vec<u32> = self.scene.sel.iter().copied().filter(|i| self.scene.get(*i).is_some_and(|i| matches!(i.what, What::Replica(..)) || gives(i))).collect();
        if l.is_empty() {
            return self.warn("Select a replicator or a generator first");
        }
        self.remember("Freeze");
        self.drop_tool();
        for id in l {
            let m = match self.scene.dust.of(id) {
                Some(d) => {
                    let back = self.scene.world(id).inverse();
                    let mut m = points(d);
                    m.pos.iter_mut().for_each(|p| *p = back.transform_point3(*p));
                    Some((Arc::new(m), 2))
                }
                None => self.scene.shape(id),
            };
            if let (Some((m, level)), Some(i)) = (m, self.scene.get_mut(id)) {
                i.what = What::Mesh(m);
                i.level = level;
                i.feed = None;
            }
        }
        self.scene.settle_dust();
        self.say("These are plain meshes now");
    }
}

/// Lines and points that show particle items in the view.
pub fn show(s: &Scene, i: &Item, c: [f32; 3], on: bool, g: &mut Geo) {
    let What::Grains(k) = &i.what else { return };
    let w = s.world(i.id);
    let mut l = |a: Vec3, b: Vec3| g.line(w.transform_point3(a), w.transform_point3(b), c, if on { 1.6 } else { 1.0 });
    let ring = |r: f32, y: f32, l: &mut dyn FnMut(Vec3, Vec3)| {
        let p = |i: i32| Vec3::new((i as f32 / 16.0 * std::f32::consts::TAU).cos() * r, y, (i as f32 / 16.0 * std::f32::consts::TAU).sin() * r);
        (0..16).for_each(|i| l(p(i), p(i + 1)));
    };
    let arrow = |h: f32, l: &mut dyn FnMut(Vec3, Vec3)| {
        l(Vec3::ZERO, Vec3::Y * h);
        for d in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z] {
            l(Vec3::Y * h, Vec3::Y * (h - 0.05) + d * 0.03);
        }
    };
    match k.sort {
        Sort::Radial | Sort::Source | Sort::Surface | Sort::Line => {
            // A cone as wide as the one particles leave in, or a star for every direction.
            let a = if k.sort == Sort::Radial { k.p.f("angle").to_radians() } else { 9.0 };
            if a < 1.55 {
                let (r, h) = (a.sin() * 0.25, a.cos() * 0.25);
                ring(r, h, &mut l);
                for d in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z] {
                    l(Vec3::ZERO, d * r + Vec3::Y * h);
                }
            } else {
                for n in 0..26 {
                    let q = [0, 1, 2].map(|a| ((n + (n >= 13) as i32) / 3i32.pow(a) % 3 - 1) as f32);
                    let d = Vec3::from(q).normalize_or_zero();
                    l(d * 0.05, d * 0.14);
                }
            }
        }
        Sort::Wind => {
            for x in [-0.08, 0.0, 0.08] {
                let mut m = |a: Vec3, b: Vec3| l(a + Vec3::X * x, b + Vec3::X * x);
                arrow(0.3, &mut m);
            }
        }
        Sort::Linear => arrow(0.35, &mut l),
        Sort::Vortex => {
            arrow(0.3, &mut l);
            ring(0.15, 0.0, &mut l);
            ring(0.1, 0.1, &mut l);
            ring(0.06, 0.2, &mut l);
        }
        Sort::Pull | Sort::Newton => {
            for a in Vec3::AXES {
                for s in [-1.0, 1.0] {
                    l(a * s * 0.2, a * s * 0.06);
                }
            }
            ring(0.06, 0.0, &mut l);
        }
        Sort::Drag | Sort::Turbulence => {
            for y in [-0.06, 0.0, 0.06] {
                for k in 0..10 {
                    let p = |k: i32| Vec3::new(-0.15 + k as f32 * 0.03, y + if k % 2 == 0 { 0.02 } else { -0.02 }, 0.0);
                    l(p(k), p(k + 1));
                }
            }
        }
        Sort::Killer => {
            let r = k.p.f("radius");
            if k.p.u("shape") == 0 {
                ring(r, 0.0, &mut l);
                for t in 0..24 {
                    let p = |t: i32| (t as f32 / 24.0 * std::f32::consts::TAU).sin_cos();
                    let (a, b) = (p(t), p(t + 1));
                    l(Vec3::new(a.0, a.1, 0.0) * r, Vec3::new(b.0, b.1, 0.0) * r);
                    l(Vec3::new(0.0, a.1, a.0) * r, Vec3::new(0.0, b.1, b.0) * r);
                }
            } else {
                crate::viewport::boxed(Vec3::splat(-r), Vec3::splat(r), &mut l);
            }
        }
        _ => {
            for a in Vec3::AXES {
                l(-a * 0.08, a * 0.08);
            }
        }
    }
    if k.p.has("fall") && k.p.u("fall") == 1 && on {
        ring(k.p.f("range"), 0.0, &mut l);
    }
    if let Some(d) = s.dust.of(i.id) {
        // What a modifier or a replicator takes over is not shown twice.
        let used = s.items.iter().any(|o| matches!(&o.what, What::Grains(g) if g.sort.changes() && g.of == Some(i.id) && s.shown(o.id)));
        if !used || on {
            let col = if on { c } else if k.p.has("color.R") { ["color.R", "color.G", "color.B"].map(|n| k.p.f(n)) } else { [0.9, 0.95, 1.0] };
            d.iter().for_each(|d| g.point(d.at, col, 2.2));
        }
    }
}
/// The picture of a particle item in lists.
pub fn mark(p: &egui::Painter, c: egui::Pos2, s: Sort) {
    use egui::{Stroke, vec2};
    let pen = |h: u32| Stroke::new(1.3, hex(h));
    match s {
        k if k.pushes() => {
            for y in [-3.5, 0.0, 3.5] {
                p.line_segment([c + vec2(-5.0, y), c + vec2(4.0, y)], pen(0x2a6a8c));
                p.line_segment([c + vec2(4.0, y), c + vec2(1.5, y - 1.8)], pen(0x2a6a8c));
            }
        }
        k if k.emits() => {
            for i in 0..8 {
                let d = egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([c + d * 2.0, c + d * 5.0], pen(0x1e8a50));
                p.circle_filled(c + d * 6.4, 0.9, hex(0xf4f4f4));
            }
        }
        Sort::Collider | Sort::Killer => {
            p.circle_stroke(c, 5.5, pen(0xa04030));
            p.line_segment([c + vec2(-3.5, 3.5), c + vec2(3.5, -3.5)], pen(0xa04030));
        }
        _ => {
            for i in 0..12 {
                let d = egui::Vec2::angled(i as f32 * 2.4) * (i as f32).sqrt() * 1.8;
                p.circle_filled(c + d, 1.2, if k_dark(s) { hex(0x34506c) } else { hex(0x8c5a20) });
            }
        }
    }
}
fn k_dark(s: Sort) -> bool {
    !s.changes()
}
pub fn about(w: &str) -> &'static str {
    match w {
        "new radialEmitter" => "Particles leave a point in every direction, or within a cone",
        "new surfEmitter" => "Particles leave the surface of the selected mesh",
        "new curveEmitter" => "Particles leave along the curves of the selected mesh",
        "new sourceEmitter" => "Every particle gives off further particles",
        "new particleSim" => "Moves particles from frame to frame",
        "new flockingOp" => "Particles keep together like birds",
        "new dynamicCollider" => "Particles bounce off the selected mesh",
        "new terminator" => "Particles end inside a ball or a box",
        "new pMod.generator" => "Points in a block, a ring or a row",
        "new pMod.basic" => "Moves, turns and scales all particles alike",
        "new pMod.random" => "Moves, turns and scales every particle a little differently",
        "new pMod.step" => "Every particle is moved, turned and scaled a step more than the one before",
        "new pMod.sieve" => "Lets only some particles through",
        "new pMod.expression" => "Moves, turns and scales particles by a formula",
        "new pMod.lookat" => "Turns particles towards something",
        "new pMod.snap" => "Puts particles onto a mesh",
        "new force.wind" => "Carries particles along until they are as fast as the wind",
        "new force.radial" => "Pulls particles to a point",
        "tomesh" => "A mesh with a point where every particle is now",
        "frommesh" => "The points of the selected mesh count as particles",
        "tocurves" => "A curve along the way of every particle up to now",
        "tocloud" => "Keeps the particles of this frame for good",
        "auto" => "Meshes made from particles follow them from then on",
        "replicate" => "Puts a copy of the selected mesh on every particle",
        "freeze" => "The selected replicator or generator becomes a plain mesh",
        "clear" => "Works the simulation out again from the first frame",
        _ => "",
    }
}
/// Buttons under the settings of an item, as words for `kit_do`.
pub fn more(ui: &mut Ui, sort: Sort) -> Option<&'static str> {
    let l: &[(&str, &str)] = match sort {
        Sort::Sim => &[("Add Replicator", "grain replicate"), ("Particles To Mesh", "grain tomesh"), ("Particles To Curves", "grain tocurves"), ("Clear Simulation Cache", "grain clear")],
        k if k.gives() => &[("Add Replicator", "grain replicate"), ("Freeze", "grain freeze")],
        _ => &[],
    };
    l.iter().filter(|x| push(ui, x.0, true)).map(|x| x.1).next()
}
