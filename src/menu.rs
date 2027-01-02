//! The menu bar. `menus.txt` lists what stands where; this file reads it, draws it and runs it.
//!
//! One line is one row, and rows that stand further in belong to the row above them:
//! `Name =` runs the command of that name, `Name = Command` one that is called otherwise,
//! `Name : word` something that is no command (see `menu_do`), `-` is a line, `| Key` names a key.
//! A name alone is something this program does not have yet; it shows in grey.
//! Commands that cannot be used with the present selection or scene are grey as well; a click says so.
use crate::app::*;
use crate::cmds::Ext;
use crate::mesh::Mode;
use crate::scene::What;
use crate::shelf::{LeftTab, Shelf};
use crate::tools::{Fall, Kind};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Sense, Stroke, Ui, vec2};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug)]
pub enum To {
    Nothing,
    Cmd(Cmd),
    Word(&'static str),
    Menu(Vec<Entry>),
}
#[derive(Debug)]
pub struct Entry {
    /// Empty for a line.
    pub name: String,
    pub to: To,
    pub key: String,
}

const BACK: Color32 = Color32::from_rgb(0x48, 0x48, 0x48);
const LIGHT: Color32 = Color32::from_rgb(0x50, 0x5a, 0x64);
const TEXT: Color32 = Color32::from_rgb(0xdc, 0xdc, 0xdc);
const GREY: Color32 = Color32::from_rgb(0x8a, 0x8a, 0x8a);
const ROW: f32 = 17.5;
const LINE: f32 = 6.0;

/// The command that is called exactly this.
pub fn by_name(name: &str) -> Option<Cmd> {
    static ALL: OnceLock<HashMap<String, Cmd>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut m = HashMap::new();
        for c in Cmd::all().into_iter().chain([Cmd::Quit, Cmd::Material]).chain(crate::view::Look::ALL.map(|l| Cmd::Look(l.0))) {
            m.entry(c.label()).or_insert(c);
        }
        m
    })
    .get(name)
    .copied()
}
/// All menus, in the order of the bar.
pub fn all() -> &'static [Entry] {
    static ALL: OnceLock<Vec<Entry>> = OnceLock::new();
    ALL.get_or_init(|| {
        let lines: Vec<(usize, &'static str)> =
            include_str!("menus.txt").lines().filter(|l| !l.trim().is_empty()).map(|l| ((l.len() - l.trim_start().len()) / 2, l.trim())).collect();
        read(&lines, &mut 0, 0)
    })
}
fn read(l: &[(usize, &'static str)], at: &mut usize, deep: usize) -> Vec<Entry> {
    let mut out = vec![];
    while let Some(&(d, s)) = l.get(*at).filter(|x| x.0 >= deep) {
        debug_assert_eq!(d, deep, "{s}");
        *at += 1;
        if s == "-" {
            out.push(Entry { name: String::new(), to: To::Nothing, key: String::new() });
            continue;
        }
        if s == "@uv" {
            // Every way to lay a surface flat.
            out.extend((0..crate::uv::WAYS.len()).map(|i| Cmd::X(Ext::Uv(i))).map(|c| Entry { name: c.label(), to: To::Cmd(c), key: String::new() }));
            continue;
        }
        let (s, key) = s.split_once(" | ").map_or((s, None), |(a, b)| (a, Some(b)));
        // A test sees to it that every name is known.
        let find = |n: &str| by_name(n).map_or(To::Nothing, To::Cmd);
        let (name, to) = if let Some(n) = s.strip_suffix(" =") {
            (n, find(n))
        } else if let Some((n, c)) = s.split_once(" = ") {
            (n, find(c))
        } else if let Some((n, w)) = s.split_once(" : ") {
            (n, To::Word(w))
        } else if l.get(*at).is_some_and(|x| x.0 > deep) {
            (s, To::Menu(read(l, at, deep + 1)))
        } else {
            (s, To::Nothing)
        };
        let key = key.map(|k| k.to_string()).unwrap_or_else(|| if let To::Cmd(c) = &to { c.key().into() } else { String::new() });
        out.push(Entry { name: name.into(), to, key });
    }
    out
}

impl App {
    pub fn menus(&mut self, ui: &mut Ui) {
        use egui::containers::menu::{MenuBar, MenuConfig, menu_style};
        let look = MenuConfig::new().style(|s: &mut egui::Style| {
            menu_style(s);
            s.visuals.window_fill = BACK;
            s.spacing.menu_margin = egui::Margin::symmetric(1, 2);
        });
        MenuBar::new().config(look).ui(ui, |ui| {
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing.x += 5.0;
            for m in all() {
                if let To::Menu(l) = &m.to {
                    let r = ui.menu_button(&m.name, |ui| self.menu(ui, l)).response;
                    if self.open_menu.split('/').next() == Some(&m.name) {
                        egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&r));
                    }
                }
            }
        });
    }
    fn menu(&mut self, ui: &mut Ui, l: &'static [Entry]) {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let font = FontId::proportional(11.5);
        let wide = |s: &str| ui.painter().layout_no_wrap(s.into(), font.clone(), TEXT).size().x;
        let names = l.iter().map(|e| wide(&self.menu_name(e))).fold(40.0, f32::max);
        let keys = l.iter().map(|e| wide(&e.key)).fold(0.0, f32::max);
        let w = 18.0 + names + if keys > 0.0 { 16.0 + keys } else { 0.0 } + 20.0;
        ui.set_width(w);
        let room = ui.ctx().content_rect().height() - 40.0;
        let high = l.iter().map(|e| if e.name.is_empty() { LINE } else { ROW }).sum::<f32>().min(room);
        ui.set_min_height(high);
        egui::ScrollArea::vertical().max_height(room).min_scrolled_height(high).show(ui, |ui| {
            for (i, e) in l.iter().enumerate() {
                if e.name.is_empty() {
                    let (r, _) = ui.allocate_exact_size(vec2(w, LINE), Sense::hover());
                    ui.painter().hline(r.left() + 5.0..=r.right() - 5.0, r.center().y, Stroke::new(1.0, Color32::from_gray(0x36)));
                    continue;
                }
                let name = self.menu_name(e);
                let (can, on) = match &e.to {
                    To::Nothing => (false, false),
                    To::Cmd(c) => (self.usable(*c), !matches!(c, Cmd::Tool(_) | Cmd::Preset(_)) && self.on(*c)),
                    To::Word(s) => (true, self.menu_on(s)),
                    To::Menu(_) => (true, false),
                };
                let (r, _) = ui.allocate_exact_size(vec2(w, ROW), Sense::hover());
                let resp = ui.interact(r, ui.scope_id().with(("menu", i, &e.name)), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, can, &name));
                let sub = egui::containers::menu::SubMenu::id_from_widget_id(resp.id);
                if matches!(e.to, To::Menu(_)) && self.open_menu.split('/').skip(1).any(|n| n == e.name) {
                    egui::containers::menu::MenuState::from_ui(ui, |s, _| s.open_item = Some(sub));
                }
                let open = matches!(e.to, To::Menu(_)) && egui::containers::menu::MenuState::from_ui(ui, |s, _| s.open_item == Some(sub));
                let p = ui.painter();
                if open || can && resp.hovered() {
                    p.rect_filled(r, 0.0, LIGHT);
                }
                let c = if can { TEXT } else { GREY };
                let y = r.center().y;
                p.text(Pos2::new(r.left() + 18.0, y), Align2::LEFT_CENTER, &name, font.clone(), c);
                if !e.key.is_empty() {
                    p.text(Pos2::new(r.left() + 18.0 + names + 16.0, y), Align2::LEFT_CENTER, &e.key, font.clone(), c);
                }
                if on {
                    let t = Pos2::new(r.left() + 8.0, y);
                    p.line(vec![t + vec2(-3.5, 0.0), t + vec2(-1.0, 2.5), t + vec2(3.5, -3.5)], Stroke::new(1.6, Color32::WHITE));
                }
                match &e.to {
                    To::Nothing => {
                        resp.on_hover_text(crate::forms::NOT_YET);
                    }
                    To::Menu(l) => {
                        let t = Pos2::new(r.right() - 7.0, y);
                        p.add(egui::Shape::convex_polygon(vec![t + vec2(-2.0, -3.5), t + vec2(2.0, 0.0), t + vec2(-2.0, 3.5)], Color32::from_gray(0xb0), Stroke::NONE));
                        egui::containers::menu::SubMenu::default().show(ui, &resp, |ui| self.menu(ui, l));
                    }
                    To::Cmd(c) => {
                        if resp.clicked() {
                            if can { self.act(*c) } else { self.grey(*c) }
                            ui.close();
                        }
                    }
                    To::Word(s) => {
                        if resp.clicked() {
                            self.menu_do(s);
                            ui.close();
                        }
                    }
                }
            }
        });
    }
    /// A click on a greyed entry only says that it cannot be used. Running it would start tools,
    /// open windows or add empty undo steps, and many commands would even report success.
    pub fn grey(&mut self, c: Cmd) {
        match c {
            Cmd::Copy | Cmd::Cut => self.warn("There is nothing to copy"),
            Cmd::Paste => self.warn("There is nothing to paste"),
            _ => self.warn(format!("{} cannot be used with the current selection or scene", c.label().trim_end_matches("..."))),
        }
    }
    fn menu_name(&self, e: &Entry) -> String {
        if matches!(e.to, To::Word("current")) {
            return self.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or(e.name.clone());
        }
        e.name.clone()
    }
    /// Does this row carry a tick?
    pub fn menu_on(&self, s: &str) -> bool {
        let (k, v) = s.split_once(' ').unwrap_or((s, ""));
        let n = v.parse::<usize>().ok();
        match k {
            "current" => true,
            "sym" => self.sym == n,
            "act" => self.act.label() == v,
            "fall" => self.falloff.kind.label() == v,
            "snap" => self.snap,
            "lasso" => Some(self.how.shape) == n,
            "tag" => Some(self.how.tag) == n,
            "path" => self.how.path,
            "shelf" => self.shelf.label() == v,
            "new" | "unit" => false,
            "uv" => self.show_uv,
            "preview" => self.preview,
            "render" => self.show_render,
            "bar" => !self.bare(),
            "wide" => self.desk.wide,
            "quad" => self.quad,
            "time" => self.show_time,
            "names" => self.names,
            "hair" => self.hair_on(v),
            "grain" => self.grain_on(v),
            _ => false,
        }
    }
    /// Runs a row that is no command. False when nothing is called this.
    pub fn menu_do(&mut self, s: &str) -> bool {
        let (k, v) = s.split_once(' ').unwrap_or((s, ""));
        let n = v.parse::<usize>().ok();
        let kind = Kind::ALL.iter().copied().find(|k| k.label() == v);
        match k {
            "current" => {}
            "sym" if v == "off" || n.is_some_and(|n| n < 3) => self.sym = n,
            "act" => {
                let Some(a) = Act::ALL.iter().find(|a| a.1 == v) else { return false };
                self.act = a.0;
                if self.sess.as_ref().is_some_and(|s| s.kind.is_deform()) {
                    self.rebase();
                }
                self.say(format!("Action Center: {}", a.1));
            }
            "fall" => {
                let Some(f) = Fall::ALL.iter().find(|a| a.1 == v) else { return false };
                // The same one again takes it away.
                self.falloff.kind = if self.falloff.kind == f.0 { Fall::None } else { f.0 };
                if self.falloff.kind != Fall::None {
                    self.fall_fit(self.falloff.axis);
                }
            }
            "snap" => self.snap = !self.snap,
            "plane" => self.views.iter_mut().for_each(|w| w.plane = None),
            "lasso" if n.is_some_and(|n| n < 4) => self.how.shape = n.unwrap(),
            "tag" if n.is_some_and(|n| n < 3) => self.how.tag = n.unwrap(),
            "path" => self.how.path = !self.how.path,
            "items" => {
                let l: Vec<u32> = self
                    .scene
                    .items
                    .iter()
                    .filter(|i| {
                        matches!(
                            (&i.what, v),
                            (What::Camera(_), "camera") | (What::Light(_), "light") | (What::Group, "group") | (What::Joint, "joint") | (What::Mesh(_), "mesh") | (What::Instance(_) | What::Replica(..), "instance")
                        )
                    })
                    .map(|i| i.id)
                    .collect();
                if !matches!(v, "camera" | "light" | "group" | "joint" | "mesh" | "instance") {
                    return false;
                }
                if l.is_empty() {
                    self.warn("There is no item of this kind");
                    return true;
                }
                if !self.item_mode() {
                    self.run(Cmd::Mode(Mode::Item));
                }
                self.say(format!("Picked {} items", l.len()));
                self.scene.sel = l;
            }
            "new" | "unit" => {
                let Some(t) = kind.filter(|k| k.is_prim()) else { return false };
                if k == "new" {
                    self.run(Cmd::NewMesh);
                }
                self.run(Cmd::Unit(t));
            }
            "rename" => {
                self.right = RightTab::Items;
                match self.scene.sel.last().and_then(|i| self.scene.get(*i)).map(|i| (i.id, i.name.clone())) {
                    Some(x) => self.rename = Some(x),
                    None => self.warn("Select an item first"),
                }
            }
            "extrude" => self.run(Cmd::Tool(match self.mode.comp() {
                Mode::Vert => Kind::VertExtrude,
                Mode::Edge => Kind::EdgeExtrude,
                _ => Kind::Extrude,
            })),
            "bevel" => self.run(Cmd::Tool(match self.mode.comp() {
                Mode::Vert => Kind::VertBevel,
                Mode::Edge => Kind::EdgeBevel,
                _ => Kind::PolyBevel,
            })),
            "tab" => {
                let Some(t) = LeftTab::ALL.iter().copied().find(|t| t.label() == v) else { return false };
                self.desk.wide = false;
                if self.shelf.boxless() {
                    self.go_shelf(Shelf::Model);
                }
                self.show_tab(t);
            }
            "shelf" => {
                let Some(t) = Shelf::ALL.iter().copied().find(|t| t.label() == v) else { return false };
                self.go_shelf(t);
            }
            "right" => {
                self.desk.wide = false;
                self.bring_pane(match v {
                    "Items" => Pane::Items,
                    "Shading" => Pane::Shading,
                    "Groups" => Pane::Groups,
                    "Images" => Pane::Images,
                    _ => return false,
                });
            }
            "low" => {
                self.desk.wide = false;
                self.bring_pane(match v {
                    "Properties" => Pane::Properties,
                    "Channels" => Pane::Channels,
                    "Lists" => Pane::Lists,
                    _ => return false,
                });
            }
            "brush" => {
                use crate::paint::Brush as B;
                let Some(b) = B::ALL.into_iter().find(|b| b.label() == v) else { return false };
                self.go_shelf(Shelf::Paint);
                self.go_tab(match b {
                    b if b.on_weights() => LeftTab::Weights,
                    b if b.on_hair() => LeftTab::Hair,
                    b if b.on_grains() => LeftTab::Particle,
                    b if b.on_picture() => LeftTab::Paint,
                    _ => LeftTab::Sculpt,
                });
                self.paint.brush = Some(b);
            }
            "frame" => {
                let t = &self.scene.time;
                let to = (t.now.round() + v.parse::<f32>().unwrap_or(0.0)).clamp(t.start, t.end);
                self.scene.go_to(to);
            }
            "uv" => self.show_uv = !self.show_uv,
            "preview" => self.preview = !self.preview,
            "render" => self.show_render = !self.show_render,
            "bar" => self.flip_bar(),
            "wide" => self.desk.wide = !self.desk.wide,
            "quad" => self.quad = !self.quad,
            "time" => self.show_time = !self.show_time,
            "names" => self.names = !self.names,
            "forget" => {
                let n = self.hist.undo.len() + self.hist.redo.len();
                self.hist = Default::default();
                self.say(format!("Forgot {n} steps"));
            }
            "help" => self.show_help = true,
            "hair" => return self.hair_do(v),
            "grain" => return self.grain_do(v),
            "about" => self.show_about = true,
            _ => return false,
        }
        true
    }
}
