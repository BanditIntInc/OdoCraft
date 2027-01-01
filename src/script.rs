//! Small programs that drive the modeler.
use crate::app::*;
use crate::mesh::Mode;
use crate::tools::*;
use crate::ui::*;
use crate::view::Pick;
use eframe::egui::{self, Color32, RichText, Ui, vec2};
use glam::Vec3;
use rhai::{Array, Dynamic, Engine, EvalAltResult, Map};
use std::cell::RefCell;
use std::rc::Rc;

pub struct Script {
    pub text: String,
    /// What the last run said, and whether it is a problem.
    pub out: Vec<(String, bool)>,
}
impl Default for Script {
    fn default() -> Self {
        Script { text: SAMPLES[0].1.into(), out: vec![] }
    }
}

pub const SAMPLES: [(&str, &str); 3] = [
    ("Stairs", "// A flight of stairs\nclear();\nlet steps = 10;\nfor i in 0..steps {\n  tool(\"Cube\", #{\n    \"Position Y\": 0.1 + i * 0.2, \"Position Z\": -0.3 * i,\n    \"Size X\": 1.2, \"Size Y\": 0.2, \"Size Z\": 0.3\n  });\n}\nprint(`${count_polygons()} polygons`);\n"),
    ("Gear", "// A gear wheel\nclear();\ntool(\"Cylinder\", #{ \"Radius X\": 1.0, \"Radius Y\": 0.15, \"Radius Z\": 1.0, \"Sides\": 32 });\nmode(\"Polygons\");\nfor i in 0..count_polygons() {\n  let n = polygon_points(i);\n  if n == 4 && i % 2 == 0 { select_polygon(i); }\n}\ntool(\"Polygon Bevel\", #{ \"Shift\": 0.2, \"Inset\": 0.02 });\n"),
    ("Random Boxes", "// Boxes of random height\nclear();\nlet seed = 7;\nfor x in 0..8 { for z in 0..8 {\n  seed = (seed * 1103 + 12345) % 65536;\n  let h = 0.2 + seed / 65536.0 * 1.5;\n  tool(\"Cube\", #{ \"Position X\": x * 0.5, \"Position Y\": h / 2, \"Position Z\": z * 0.5,\n    \"Size X\": 0.4, \"Size Y\": h, \"Size Z\": 0.4 });\n} }\nfit();\n"),
];

type Out<T> = Result<T, Box<EvalAltResult>>;
fn num(d: &Dynamic) -> Option<f32> {
    d.as_float().ok().or_else(|| d.as_int().ok().map(|i| i as f32)).or_else(|| d.as_bool().ok().map(|b| b as u8 as f32))
}
fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}
/// Most points one tool takes from a script.
const MAX_POINTS: usize = 10_000;
/// Most message lines a run keeps; one more note says that others were left out.
const PRINT_LINES: usize = 1000;

impl App {
    /// Uses a tool once with the given settings.
    fn script_tool(&mut self, name: &str, set: &Map) -> Result<(), String> {
        let k = Kind::ALL.iter().copied().find(|k| plain(k.label()) == plain(name) || plain(&format!("{k:?}")) == plain(name)).ok_or(format!("There is no tool called \"{name}\""))?;
        self.note = Default::default();
        self.start_tool(k);
        if self.sess.is_none() {
            return Err(self.note.0.clone());
        }
        self.begin();
        for (key, v) in set {
            let s = self.sess.as_mut().unwrap();
            let is = plain(key);
            if is == "points" {
                let Some(list) = v.clone().try_cast::<Array>() else { return Err("points must be a list of [x, y, z] points".into()) };
                if list.len() > MAX_POINTS {
                    return Err(format!("A tool takes at most {MAX_POINTS} points"));
                }
                for p in list {
                    let c: Vec<f32> = p.try_cast::<Array>().unwrap_or_default().iter().filter_map(num).collect();
                    let [x, y, z] = c[..] else { return Err("Every point needs three numbers".into()) };
                    s.pts.push(Vec3::new(x, y, z));
                }
                continue;
            }
            if is == "text" {
                s.text = v.to_string();
                continue;
            }
            let Some(a) = s.params.0.iter().find(|a| plain(a.label) == is || a.key == is).copied() else {
                let l: Vec<&str> = s.params.0.iter().map(|a| a.label).collect();
                return Err(format!("{} has no setting \"{key}\". It knows: {}", k.label(), l.join(", ")));
            };
            let x = match num(v) {
                Some(x) => x,
                None => a.choices.iter().position(|c| plain(c) == plain(&v.to_string())).ok_or(format!("\"{v}\" does not fit {}", a.label))? as f32,
            };
            // Params::set would drop this silently, so the script is told instead.
            if !x.is_finite() {
                return Err(format!("\"{v}\" is not a usable number for {}", a.label));
            }
            s.params.set(a.key, x);
        }
        self.note = Default::default();
        self.refresh();
        let bad = self.note.1.then(|| self.note.0.clone());
        self.drop_tool();
        bad.map_or(Ok(()), Err)
    }

    pub fn run_script(&mut self) {
        let text = self.script.text.clone();
        let before = self.state();
        // The undo steps from before the run are set aside, so the script's own steps never reach the list.
        let hist = std::mem::take(&mut self.hist);
        // The program is lent to the script while it runs.
        let blank = App::new(self.ctx.clone(), None);
        let app = Rc::new(RefCell::new(std::mem::replace(self, blank)));
        let out: Rc<RefCell<Vec<(String, bool)>>> = Rc::default();
        let mut e = Engine::new();
        // Endless loops come to an end by themselves.
        e.set_max_operations(20_000_000);
        e.set_max_expr_depths(128, 128);
        // Strings, lists and maps that grow without end are stopped too.
        e.set_max_string_size(4 << 20);
        e.set_max_array_size(100_000);
        e.set_max_map_size(10_000);
        let t = std::time::Instant::now();
        e.on_progress(move |_| (t.elapsed().as_secs() > 30).then(|| "The script took too long and was stopped".into()));
        let o = out.clone();
        e.on_print(move |s| {
            let mut lines = o.borrow_mut();
            if lines.len() < PRINT_LINES {
                lines.push((s.into(), false));
            } else if lines.len() == PRINT_LINES {
                lines.push(("More lines are not shown".into(), false));
            }
        });
        let a = app.clone();
        e.register_fn("tool", move |n: &str, m: Map| -> Out<()> { a.borrow_mut().script_tool(n, &m).map_err(Into::into) });
        let a = app.clone();
        e.register_fn("tool", move |n: &str| -> Out<()> { a.borrow_mut().script_tool(n, &Map::new()).map_err(Into::into) });
        for (n, k, half) in [("cube", "Cube", 1.0f32), ("sphere", "Sphere", 0.5), ("cylinder", "Cylinder", 0.5), ("cone", "Cone", 0.5)] {
            let a = app.clone();
            e.register_fn(n, move |x: Dynamic, y: Dynamic, z: Dynamic, s: Dynamic| -> Out<()> {
                let mut m = Map::new();
                let v = [x, y, z, s].map(|d| num(&d));
                let [Some(x), Some(y), Some(z), Some(s)] = v else { return Err("Four numbers are needed: x, y, z and the size".into()) };
                for (key, v) in CEN.iter().zip([x, y, z]).chain(SCL.iter().zip([s * half; 3])) {
                    m.insert((*key).into(), Dynamic::from_float(v));
                }
                a.borrow_mut().script_tool(k, &m).map_err(Into::into)
            });
        }
        let a = app.clone();
        e.register_fn("run", move |n: &str| -> Out<()> {
            let c = Cmd::all().into_iter().find(|c| plain(&c.label()) == plain(n)).ok_or(format!("There is no command called \"{n}\""))?;
            let mut a = a.borrow_mut();
            a.note = Default::default();
            a.run(c);
            if a.note.1 { Err(a.note.0.clone().into()) } else { Ok(()) }
        });
        let a = app.clone();
        e.register_fn("mode", move |n: &str| -> Out<()> {
            let m = [Mode::Vert, Mode::Edge, Mode::Poly, Mode::Mat, Mode::Item].into_iter().find(|m| plain(&Cmd::Mode(*m).label()) == plain(n));
            a.borrow_mut().run(Cmd::Mode(m.ok_or("The modes are Vertices, Edges, Polygons, Materials and Items")?));
            Ok(())
        });
        for (n, m) in [("select_polygon", Mode::Poly), ("select_point", Mode::Vert)] {
            let a = app.clone();
            e.register_fn(n, move |i: i64| -> Out<()> {
                let mut a = a.borrow_mut();
                let n = a.scene.mesh().map(|k| if m == Mode::Poly { k.polys.len() } else { k.pos.len() }).unwrap_or(0);
                if i < 0 || i as usize >= n {
                    return Err(format!("There is no part number {i}; the last one is {}", n as i64 - 1).into());
                }
                a.mode = m;
                a.pick(&[if m == Mode::Poly { Pick::Poly(i as u32) } else { Pick::Vert(i as u32) }], true);
                Ok(())
            });
        }
        let a = app.clone();
        e.register_fn("select_item", move |n: &str| -> Out<()> {
            let mut a = a.borrow_mut();
            let id = a.scene.items.iter().find(|i| i.name == n).map(|i| i.id).ok_or(format!("There is no item called \"{n}\""))?;
            a.scene.sel = vec![id];
            Ok(())
        });
        let a = app.clone();
        e.register_fn("clear", move || {
            let mut a = a.borrow_mut();
            a.drop_tool();
            if let Some(i) = a.active() {
                a.scene.set_mesh(i, Default::default());
            }
        });
        let a = app.clone();
        e.register_fn("fit", move || a.borrow_mut().fit(None));
        let a = app.clone();
        e.register_fn("material", move |n: &str| a.borrow_mut().set_material(n));
        let a = app.clone();
        e.register_fn("material", move |n: &str, r: Dynamic, g: Dynamic, b: Dynamic| {
            let mut a = a.borrow_mut();
            a.set_material(n);
            if let (Some(k), [Some(r), Some(g), Some(b)]) = (a.mat_now(), [r, g, b].map(|d| num(&d))) {
                a.scene.materials[k].diff_col = [r, g, b];
            }
        });
        let a = app.clone();
        e.register_fn("count_polygons", move || a.borrow().scene.mesh().map(|m| m.polys.len()).unwrap_or(0) as i64);
        let a = app.clone();
        e.register_fn("count_points", move || a.borrow().scene.mesh().map(|m| m.pos.len()).unwrap_or(0) as i64);
        let a = app.clone();
        e.register_fn("polygon_points", move |i: i64| a.borrow().scene.mesh().and_then(|m| m.polys.get(i as usize).map(|p| p.v.len())).unwrap_or(0) as i64);
        let a = app.clone();
        e.register_fn("point", move |i: i64| -> Array {
            a.borrow().scene.mesh().and_then(|m| m.pos.get(i as usize).copied()).map(|p| p.to_array().map(Dynamic::from_float).to_vec()).unwrap_or_default()
        });
        let a = app.clone();
        e.register_fn("frame", move |t: i64| a.borrow_mut().scene.go_to(t as f32));
        // Whole and broken numbers mix freely.
        type I = i64;
        e.register_fn("+", |x: I, y: f32| x as f32 + y);
        e.register_fn("+", |x: f32, y: I| x + y as f32);
        e.register_fn("-", |x: I, y: f32| x as f32 - y);
        e.register_fn("-", |x: f32, y: I| x - y as f32);
        e.register_fn("*", |x: I, y: f32| x as f32 * y);
        e.register_fn("*", |x: f32, y: I| x * y as f32);
        e.register_fn("/", |x: I, y: f32| x as f32 / y);
        e.register_fn("/", |x: f32, y: I| x / y as f32);
        let r = e.run(&text);
        drop(e);
        if let Ok(a) = Rc::try_unwrap(app) {
            *self = a.into_inner();
        }
        self.drop_tool();
        // However much a script does, it is one step back; a run that changed nothing adds none.
        let changed = serde_json::to_string(&self.scene).ok() != serde_json::to_string(&before.scene).ok();
        self.hist = hist;
        if changed {
            self.hist.push("Script", before);
            self.dirty = true;
            self.log.push("Script".into());
        }
        self.script.out = out.take();
        match r {
            Ok(()) => {
                self.script.out.push(("Finished".into(), false));
                self.say("The script is finished");
            }
            Err(e) => {
                self.script.out.push((e.to_string(), true));
                self.warn("The script stopped with a problem; see below the script");
            }
        }
    }

    pub fn script_view(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if chip(ui, "Run", false, vec2(60.0, 22.0)).on_hover_text("Run the script (Ctrl+Enter)").clicked() || ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter)) {
                self.run_script();
            }
            if ui.button("Open...").clicked()
                && let Some(p) = crate::io::FileDialog::new().add_filter("Script", &["rhai", "txt"]).pick_file()
            {
                match std::fs::read_to_string(&p) {
                    Ok(t) => self.script.text = t,
                    Err(e) => self.warn(format!("Could not open the script: {e}")),
                }
            }
            if ui.button("Save...").clicked()
                && let Some(p) = crate::io::FileDialog::new().add_filter("Script", &["rhai"]).set_file_name("Script.rhai").save_file()
                && let Err(e) = std::fs::write(&p, &self.script.text)
            {
                self.warn(format!("Could not save the script: {e}"));
            }
            ui.menu_button("Examples", |ui| {
                for (n, t) in SAMPLES {
                    if ui.button(n).clicked() {
                        self.script.text = t.into();
                        ui.close();
                    }
                }
            });
            let r = ui.button("Help");
            egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                ui.set_width(330.0);
                self.script_help(ui);
            });
        });
        let h = ui.available_height();
        egui::ScrollArea::vertical().id_salt("code").max_height(h).min_scrolled_height(h).show(ui, |ui| {
            field(ui, 0.0, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.script.text).code_editor().text_color(Color32::BLACK).desired_width(f32::INFINITY).desired_rows((h / 15.0) as usize));
            });
        });
    }
    /// What scripts wrote, and everything done so far.
    pub fn script_out(&mut self, ui: &mut Ui) {
        ui.columns(2, |c| {
            heading(&mut c[0], "Messages");
            egui::ScrollArea::vertical().id_salt("out").auto_shrink([false; 2]).show(&mut c[0], |ui| {
                for (t, bad) in &self.script.out {
                    ui.label(RichText::new(t).color(if *bad { hex(0xffb060) } else { TEXT }));
                }
            });
            heading(&mut c[1], "Command History");
            egui::ScrollArea::vertical().id_salt("log").auto_shrink([false; 2]).stick_to_bottom(true).show(&mut c[1], |ui| {
                let l = self.log.clone();
                for (i, t) in l.iter().enumerate() {
                    let known = Cmd::all().iter().any(|c| c.label() == *t);
                    let (r, resp) = list_row(ui, i, false);
                    ui.painter().text(r.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, t, egui::FontId::proportional(11.5), Color32::from_black_alpha(if known { 255 } else { 140 }));
                    if known && resp.on_hover_text("Click to add this to the script").clicked() {
                        self.script.text += &format!("run(\"{t}\");\n");
                    }
                }
            });
        });
    }
    pub fn script_help(&mut self, ui: &mut Ui) {
        heading(ui, "Words for Scripts");
        for (a, b) in [
            ("tool(\"Cube\", #{ \"Size X\": 2 })", "uses any tool; settings have the names shown in its form"),
            ("tool(\"Tube\", #{ points: [[0,0,0],[0,1,0]] })", "tools with points"),
            ("run(\"Subdivide SDS\")", "runs any button or menu entry by its name"),
            ("cube(x, y, z, size)", "also sphere, cylinder, cone"),
            ("mode(\"Polygons\")", "Vertices, Edges, Polygons, Items"),
            ("select_polygon(0)", "also select_point, select_item"),
            ("material(\"Red\", 1, 0, 0)", "name and colour"),
            ("count_polygons()", "also count_points, polygon_points(i), point(i)"),
            ("clear(), fit(), frame(24)", "empty the mesh, fit the view, go to a frame"),
            ("print(...)", "writes a message"),
        ] {
            ui.label(RichText::new(a).monospace().size(10.5).color(ACCENT));
            ui.label(RichText::new(b).size(11.0));
            ui.add_space(3.0);
        }
    }
}
