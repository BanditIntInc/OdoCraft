//! The Shading tab: the shader tree as a table, and the settings of its layers.
use crate::app::*;
use crate::desk::{Art, Cell, FAINT, RIM, bold, cell, font, glyph, group};
use crate::mesh::Mode;
use crate::paint::note;
use crate::render::encode;
use crate::scene::*;
use crate::shade::*;
use crate::tools::Unit;
use crate::ui::*;
use eframe::egui::{self, Align2, Color32, Key as K, Painter, Popup, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, vec2};
use glam::Vec3;
use std::collections::HashSet;

const LIGHTS: u32 = 3;
const PLACES: u32 = 4;
/// Folding marks of single lights start here.
const LAMP: u32 = 1 << 30;
const HIGH: f32 = 18.0;

pub struct Tree {
    pub open: HashSet<u32>,
    view: usize,
    filter: usize,
    find: Option<String>,
    rename: Option<(u32, String)>,
    /// The pointer is over the table, so its keys count.
    pub over: bool,
}
impl Default for Tree {
    fn default() -> Self {
        Tree { open: HashSet::from([RENDER]), view: 0, filter: 0, find: None, rename: None, over: false }
    }
}
/// Layers on their way to another place.
struct Carry(u32);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    Render,
    Layer(u32),
    Library,
    Nodes,
    Lights,
    Light(u32),
    Glow(u32),
    Places,
    Place,
    Bake,
    Fx,
}
const VIEWS: [&str; 4] = ["Shader Tree", "Materials", "Textures", "Render Outputs"];
const FILTERS: [&str; 3] = ["(none)", "Selected Items", "Selected Polygons"];
const SHORT: [&str; 15] = ["", "A", "S", "D", "NM", "/", "M", "Sc", "O", "SL", "HL", "Dk", "L", "CD", "CB"];

fn ball(p: &Painter, c: Pos2, tone: [u32; 3]) {
    p.circle_filled(c, 6.4, hex(tone[0]));
    p.circle_filled(c + vec2(-0.5, -0.6), 5.0, hex(tone[1]));
    p.circle_filled(c + vec2(-1.8, -2.2), 2.0, hex(tone[2]));
}
fn folder(p: &Painter, c: Pos2, tone: Color32) {
    let l = |v: &[(f32, f32)], f: Color32| {
        p.add(Shape::convex_polygon(v.iter().map(|q| c + vec2(q.0, q.1)).collect(), f, Stroke::new(0.8, hex(0x202428))));
    };
    l(&[(-6.0, -4.5), (-1.5, -4.5), (-0.5, -3.0), (4.5, -3.0), (4.5, 5.0), (-6.0, 5.0)], tone.gamma_multiply(0.8));
    l(&[(-3.0, -0.5), (7.0, -0.5), (4.5, 5.0), (-6.0, 5.0)], tone);
}
fn picture(p: &Painter, c: Pos2) {
    let r = Rect::from_center_size(c, vec2(13.0, 10.0));
    p.rect_filled(r, 0.0, hex(0x181818));
    let i = r.shrink2(vec2(1.5, 1.5));
    p.rect_filled(i, 0.0, hex(0xf2e08a));
    p.add(Shape::convex_polygon(vec![i.left_bottom(), i.left_bottom() + vec2(3.5, -4.5), i.left_bottom() + vec2(7.0, 0.0)], hex(0x282828), Stroke::NONE));
    p.circle_filled(i.right_top() + vec2(-3.0, 2.6), 1.3, hex(0xd8883a));
}
fn mark(p: &Painter, c: Pos2, s: &Scene, l: &Layer) {
    let square = Rect::from_center_size(c, vec2(11.0, 11.0));
    let edge = Stroke::new(0.8, hex(0x202428));
    match &l.kind {
        Kind::Group { by, .. } => {
            folder(p, c, hex(0xc4c8cc));
            if let By::Material(k) = by
                && let Some(m) = s.materials.get(*k as usize)
            {
                let q = (m.base() + Vec3::from(m.lum_col) * m.lum).to_array().map(encode);
                p.circle(c + vec2(2.5, 2.0), 3.6, Color32::from_rgb(q[0], q[1], q[2]), edge);
            }
        }
        Kind::Material { .. } => ball(p, c, [0x1c4a38, 0x4c9478, 0xc4f0dc]),
        Kind::Shader(_) => ball(p, c, [0x4c4c4c, 0xb4b4b4, 0xffffff]),
        Kind::Output(_) => picture(p, c),
        Kind::Env => ball(p, c, [0x28486c, 0x6ca0d0, 0xe4f4ff]),
        Kind::Image { .. } => {
            p.rect(square, 1.0, hex(0x9cc4e4), edge, StrokeKind::Middle);
            p.add(Shape::convex_polygon(vec![square.left_bottom(), c + vec2(-1.0, -1.0), square.right_bottom()], hex(0x4c8450), Stroke::NONE));
        }
        Kind::Constant { color, .. } => {
            let q = color.map(encode);
            p.rect(square, 1.0, Color32::from_rgb(q[0], q[1], q[2]), edge, StrokeKind::Middle);
        }
        Kind::Gradient { .. } => {
            for i in 0..11 {
                p.vline(square.left() + i as f32 + 0.5, square.y_range(), Stroke::new(1.0, Color32::from_gray(20 + i * 22)));
            }
            p.rect_stroke(square, 1.0, edge, StrokeKind::Middle);
        }
        Kind::Fur(_) => {
            for (x, d) in [(-4.5, -2.0), (-1.5, -0.6), (1.5, 0.8), (4.5, 2.2)] {
                p.add(Shape::line(vec![c + vec2(x, 5.5), c + vec2(x + d * 0.4, 0.0), c + vec2(x + d, -5.5)], Stroke::new(1.7, hex(0xc89868))));
            }
            p.hline(square.x_range(), c.y + 6.0, Stroke::new(1.4, hex(0x202428)));
        }
        Kind::Pattern(_) => {
            p.rect(square, 1.0, hex(0xe4e4e4), edge, StrokeKind::Middle);
            for d in [vec2(-2.75, -2.75), vec2(2.75, 2.75)] {
                p.rect_filled(Rect::from_center_size(c + d, vec2(5.0, 5.0)), 0.0, hex(0x404040));
            }
        }
    }
}
/// A choice from a list. True when it changed.
use crate::kits::groove;
use crate::props::{dead, list_row as choose, tick_row as tick};
fn letter(i: usize) -> &'static str {
    ["X", "Y", "Z"][i]
}

impl App {
    /// The material the chosen layer belongs to.
    pub fn mat_now(&self) -> Option<usize> {
        if self.focus != Focus::Layer {
            return None;
        }
        self.scene.layer_mat(*self.picked.last()?).filter(|k| *k < self.scene.materials.len())
    }
    /// Shows a material in the tree and in the form.
    pub fn focus_mat(&mut self, k: usize) {
        self.scene.settle();
        let up = if k == 0 { Some(RENDER) } else { self.scene.group_of(k) };
        self.picked = up.and_then(|u| self.scene.kids(u).find(|l| matches!(l.kind, Kind::Material { .. })).map(|l| l.id).or((u != RENDER).then_some(u))).into_iter().collect();
        self.tree.open.extend(up.into_iter().chain([RENDER]));
        self.focus = if self.picked.is_empty() { Focus::Items } else { Focus::Layer };
    }
    /// Undo may have taken chosen layers away.
    pub fn check_picked(&mut self) {
        let mut l = std::mem::take(&mut self.picked);
        l.retain(|i| self.scene.layer(*i).is_some());
        self.picked = l;
        if self.picked.is_empty() && self.focus == Focus::Layer {
            self.focus = Focus::Items;
        }
    }
    fn chosen(&self) -> Vec<u32> {
        if self.focus == Focus::Layer { self.picked.clone() } else { vec![] }
    }

    // ------------------------------------------------------------ changes
    /// Adds a layer above the chosen one, or inside it when that is a group.
    pub fn new_layer(&mut self, kind: Kind, effect: Option<&str>) {
        self.remember("Add Layer");
        self.scene.settle();
        let under = |s: &Scene| {
            let l: Vec<&Layer> = s.kids(RENDER).collect();
            let n = l.iter().position(|l| matches!(l.kind, Kind::Shader(_) | Kind::Output(_))).unwrap_or(l.len());
            n.checked_sub(1).map(|n| l[n].id)
        };
        let special = matches!(kind, Kind::Shader(_) | Kind::Group { .. } | Kind::Material { .. } | Kind::Fur(_));
        let (up, above) = if matches!(kind, Kind::Output(_)) {
            (RENDER, None)
        } else if self.focus == Focus::Env && !special {
            (ENV, None)
        } else {
            match self.chosen().last().and_then(|i| self.scene.layer(*i)) {
                Some(l) if matches!(l.kind, Kind::Group { .. }) => (l.id, None),
                Some(l) if !matches!(l.kind, Kind::Shader(_) | Kind::Output(_)) && !(special && self.scene.layer_under(l.id, ENV)) => (l.up, Some(l.id)),
                _ => (RENDER, under(&self.scene)),
            }
        };
        if matches!(kind, Kind::Image { .. }) && up != ENV {
            self.need_uv();
        }
        if !matches!(kind, Kind::Shader(_) | Kind::Output(_)) {
            self.show_colors();
        }
        let id = self.scene.add_layer(kind, up, above);
        if let Some(e) = effect {
            self.scene.layer_mut(id).unwrap().effect = e.into();
        }
        self.tree.open.extend([up, RENDER]);
        if up == ENV {
            self.tree.open.insert(PLACES);
        }
        self.picked = vec![id];
        self.focus = Focus::Layer;
        self.low = LowTab::Properties;
    }
    /// For test pictures: a layer by the name of its kind.
    pub fn demo_layer(&mut self, name: &str, effect: Option<&str>, opacity: Option<f32>) {
        let same = |a: &str| a.eq_ignore_ascii_case(name);
        let effect = effect.filter(|e| !e.is_empty());
        let kind = if let Some(p) = Pat::ALL.into_iter().find(|p| same(p.words().name)) {
            Kind::Pattern(Pattern::new(p))
        } else if same("gradient") {
            Kind::Gradient { input: 0, keys: vec![Key { at: 0.0, color: [0.8, 0.1, 0.05], value: 0.0 }, Key { at: 90.0, color: [0.1, 0.2, 1.0], value: 1.0 }] }
        } else if same("group") {
            Kind::Group { by: By::All, item: None }
        } else if same("output") {
            Kind::Output(Output { gamma: gamma_of(effect.unwrap_or("")), ..Default::default() })
        } else {
            Kind::Constant { value: 0.5, color: [0.2, 0.5, 0.9] }
        };
        self.new_layer(kind, effect);
        if let (Some(o), Some(l)) = (opacity, self.picked.last().and_then(|i| self.scene.layer_mut(*i))) {
            l.opacity = o;
        }
    }
    pub fn delete_layers(&mut self) {
        let l: Vec<u32> = self.chosen().into_iter().filter(|i| self.scene.layer(*i).is_some_and(|l| !matches!(l.kind, Kind::Env))).collect();
        if l.is_empty() {
            return self.warn("This layer has to stay");
        }
        self.remember("Delete Layer");
        self.scene.remove_layers(&l);
        self.check_picked();
    }
    pub fn copy_layers(&mut self) {
        let l = self.tops();
        if l.is_empty() {
            return;
        }
        self.remember("Duplicate Layer");
        self.picked = l.iter().filter_map(|i| self.scene.copy_layer(*i)).collect();
    }
    /// Chosen layers without those inside another chosen one, lowest first.
    fn tops(&self) -> Vec<u32> {
        let l = self.chosen();
        let own = |i: u32| self.scene.layer(i).is_some_and(|x| !matches!(x.kind, Kind::Env) && !l.iter().any(|o| *o != i && self.scene.layer_under(i, *o)));
        self.scene.layers.iter().map(|x| x.id).filter(|i| l.contains(i) && own(*i)).collect()
    }
    pub fn group_layers(&mut self) {
        let l = self.tops();
        let Some(top) = l.last().and_then(|i| self.scene.layer(*i)).map(|l| (l.up, l.id)) else { return };
        self.remember("Group Layers");
        let g = self.scene.add_layer(Kind::Group { by: By::All, item: None }, top.0, Some(top.1));
        self.scene.move_layers(&l, g, None);
        self.tree.open.insert(g);
        self.picked = vec![g];
    }
    /// Selects the polygons a group is for.
    fn polys_of(&mut self, id: u32) {
        let Some(Kind::Group { by, .. }) = self.scene.layer(id).map(|l| l.kind.clone()) else { return };
        self.edit("Select Polygons", |m, _| {
            let bit = |m: &crate::mesh::Mesh, n: &str| m.sets.iter().find(|s| s.mode == 2 && s.name == n).map(|s| 1u32 << s.bit).unwrap_or(0);
            m.clear_sel();
            m.sel_p = (0..m.polys.len() as u32)
                .filter(|p| {
                    let q = &m.polys[*p as usize];
                    !q.hidden
                        && match &by {
                            By::All => true,
                            By::Material(k) => q.mat == *k,
                            By::Part(k) => q.part == *k,
                            By::Set(n) => q.tag & bit(m, n) != 0,
                        }
                })
                .collect();
            Ok(())
        });
        self.run(Cmd::Mode(Mode::Poly));
    }
    /// Keys that belong to the tree while the pointer is over it.
    pub fn tree_key(&mut self, e: &egui::Event) -> bool {
        let egui::Event::Key { key, pressed: true, modifiers: m, .. } = e else { return false };
        if !self.tree.over || self.right != RightTab::Shading || self.chosen().is_empty() {
            return false;
        }
        match key {
            K::Delete | K::Backspace => self.delete_layers(),
            K::D if m.command => self.copy_layers(),
            K::G if m.command => self.group_layers(),
            K::Enter | K::F2 => {
                let id = *self.picked.last().unwrap();
                self.tree.rename = self.scene.layer(id).map(|l| (id, self.scene.layer_name(l)));
            }
            _ => return false,
        }
        true
    }
    fn name_layer(&mut self, id: u32, t: &str) {
        let t = t.trim();
        let Some(old) = self.scene.layer(id).map(|l| self.scene.layer_name(l)) else { return };
        if t != old {
            self.remember("Rename Layer");
            // An empty name brings the usual one back.
            self.scene.layer_mut(id).unwrap().name = t.into();
        }
    }

    // ------------------------------------------------------------ menus
    fn add_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(150.0);
        let mut new: Option<(Kind, Option<&str>)> = None;
        let mut plain = |ui: &mut Ui, n: &str, k: Kind| {
            if ui.button(n).clicked() {
                new = Some((k, None));
                ui.close();
            }
        };
        plain(ui, "Group", Kind::Group { by: By::All, item: None });
        plain(ui, "Material", Kind::Material { of: None, own: Default::default() });
        plain(ui, "Shader", Kind::Shader(Shader::default()));
        plain(ui, "Fur Material", Kind::Fur(Default::default()));
        ui.separator();
        let image = |p: usize| Kind::Image { pic: Some(p), low: 0.0, high: 1.0, alpha: 0 };
        ui.menu_button("Image Map", |ui| {
            if ui.button("(load image)").clicked() {
                if let Some(p) = crate::io::FileDialog::new().add_filter("PNG picture", &["png"]).pick_file() {
                    match crate::io::load_picture(&p) {
                        Ok(i) => {
                            self.remember("Load Image");
                            self.scene.images.push(i);
                            new = Some((image(self.scene.images.len() - 1), None));
                        }
                        Err(e) => self.warn(format!("Could not read the picture (PNG only): {e}")),
                    }
                }
                ui.close();
            }
            if ui.button("(new image)").clicked() {
                self.remember("New Image");
                let n = self.scene.images.len();
                self.scene.images.push(Picture::plain(&format!("Image {}", n + 1), 1024, [255; 3]));
                new = Some((image(n), None));
                ui.close();
            }
            for (i, p) in self.scene.images.iter().enumerate() {
                if ui.button(&p.name).clicked() {
                    new = Some((image(i), None));
                    ui.close();
                }
            }
        });
        let mut plain = |ui: &mut Ui, n: &str, k: Kind| {
            if ui.button(n).clicked() {
                new = Some((k, None));
                ui.close();
            }
        };
        ui.menu_button("Processing", |ui| {
            plain(ui, "Constant", Kind::Constant { value: 1.0, color: [1.0; 3] });
            let keys = vec![Key { at: 0.0, color: [0.0; 3], value: 0.0 }, Key { at: 90.0, color: [1.0; 3], value: 1.0 }];
            plain(ui, "Gradient", Kind::Gradient { input: 0, keys });
        });
        ui.menu_button("Textures", |ui| {
            for p in Pat::ALL {
                plain(ui, p.words().name, Kind::Pattern(Pattern::new(p)));
            }
        });
        ui.menu_button("Render Outputs", |ui| {
            for (g, n) in OUTPUT_GROUPS.iter().enumerate() {
                ui.menu_button(*n, |ui| {
                    for o in OUTPUTS.iter().filter(|o| o.2 as usize == g) {
                        if ui.button(o.1).clicked() {
                            new = Some((Kind::Output(Output { gamma: gamma_of(o.0), ..Default::default() }), Some(o.0)));
                            ui.close();
                        }
                    }
                });
            }
        });
        if let Some((k, e)) = new {
            self.new_layer(k, e);
        }
    }
    /// The things a layer can change. Gives back the chosen one.
    fn effect_menu(ui: &mut Ui, l: &Layer) -> Option<&'static str> {
        let mut to = None;
        ui.set_min_width(150.0);
        let mut one = |ui: &mut Ui, w: &'static str, n: &str| {
            if ui.selectable_label(l.effect == w, n).clicked() {
                to = Some(w);
                ui.close();
            }
        };
        if let Kind::Shader(_) = l.kind {
            one(ui, "fullShade", effect_name("fullShade"));
            return to;
        }
        if let Kind::Output(_) = l.kind {
            for (g, n) in OUTPUT_GROUPS.iter().enumerate() {
                ui.menu_button(*n, |ui| OUTPUTS.iter().filter(|o| o.2 as usize == g).for_each(|o| one(ui, o.0, o.1)));
            }
            return to;
        }
        if matches!(l.kind, Kind::Material { .. }) {
            one(ui, "", "(all)");
        }
        for (g, n) in EFFECT_GROUPS.iter().enumerate() {
            if g == 2 && matches!(l.kind, Kind::Material { .. }) {
                continue;
            }
            ui.menu_button(*n, |ui| EFFECTS.iter().filter(|e| e.4 as usize == g).for_each(|e| one(ui, e.0, e.1)));
        }
        to
    }

    // ------------------------------------------------------------ the table
    fn kept(&self, l: &Layer) -> bool {
        let Kind::Group { by, item } = &l.kind else { return true };
        if self.tree.filter == 0 {
            return true;
        }
        let polys = self.tree.filter == 2;
        let ids: Vec<u32> = if polys { self.active().into_iter().collect() } else { self.scene.sel.clone() };
        if item.is_some_and(|i| !ids.contains(&i)) {
            return false;
        }
        ids.iter().filter_map(|i| self.scene.shape(*i)).any(|(m, _)| {
            let flags = m.poly_flags(&m.sel_p);
            let bits: u32 = if let By::Set(n) = by { m.sets.iter().filter(|s| s.mode == 2 && s.name == *n).map(|s| 1 << s.bit).sum() } else { 0 };
            m.polys.iter().zip(flags).filter(|(_, f)| *f || !polys).any(|(q, _)| match by {
                By::All => true,
                By::Material(k) => q.mat == *k,
                By::Part(k) => q.part == *k,
                By::Set(_) => q.tag & bits != 0,
            })
        })
    }
    fn rows(&self) -> Vec<(Row, u32)> {
        let s = &self.scene;
        let open = |i: u32| self.tree.open.contains(&i);
        let mut out = vec![];
        let want = self.tree.find.as_ref().map(|f| f.trim().to_lowercase()).filter(|f| !f.is_empty());
        if self.tree.view > 0 || want.is_some() {
            // A flat list, the uppermost layer first.
            let fits = |l: &&Layer| match self.tree.view {
                1 => matches!(l.kind, Kind::Material { .. }) || matches!(&l.kind, Kind::Group { by, .. } if *by != By::All),
                2 => matches!(l.kind, Kind::Image { .. } | Kind::Constant { .. } | Kind::Gradient { .. } | Kind::Pattern(_)),
                3 => matches!(l.kind, Kind::Output(_)),
                _ => true,
            };
            let named = |l: &&Layer| want.as_ref().is_none_or(|w| s.layer_name(l).to_lowercase().contains(w));
            return s.layers.iter().rev().filter(fits).filter(named).filter(|l| self.kept(l)).map(|l| (Row::Layer(l.id), 0)).collect();
        }
        fn walk(a: &App, up: u32, deep: u32, out: &mut Vec<(Row, u32)>) {
            for l in a.scene.kids(up).rev().filter(|l| a.kept(l)) {
                out.push((Row::Layer(l.id), deep));
                if deep < 24 && a.tree.open.contains(&l.id) {
                    walk(a, l.id, deep + 1, out);
                }
            }
        }
        out.push((Row::Render, 0));
        if open(RENDER) {
            walk(self, RENDER, 1, &mut out);
        }
        out.push((Row::Library, 0));
        if open(LIBRARY) {
            walk(self, LIBRARY, 1, &mut out);
        }
        out.push((Row::Nodes, 0));
        out.push((Row::Lights, 0));
        if open(LIGHTS) {
            for i in s.items.iter().filter(|i| matches!(i.what, What::Light(_))) {
                out.push((Row::Light(i.id), 1));
                if open(LAMP + i.id) {
                    out.push((Row::Glow(i.id), 2));
                }
            }
        }
        out.push((Row::Places, 0));
        if open(PLACES) {
            out.push((Row::Place, 1));
            if open(ENV) {
                walk(self, ENV, 2, &mut out);
            }
        }
        out.extend([(Row::Bake, 0), (Row::Fx, 0)]);
        out
    }

    pub fn shader_tree(&mut self, ui: &mut Ui) {
        // ---- two lines of buttons above the table
        let all = ui.available_width();
        let left = ((all - 42.0) * 0.47).floor();
        let right = all - 42.0 - left - 28.0;
        let drop = |ui: &mut Ui, w: f32, id: &str, t: &str| group(ui, 17.0, &[Cell { w, drop: true, ..cell(id, Art::No, t) }]).remove(0);
        ui.horizontal(|ui| {
            ui.add_sized([34.0, 17.0], egui::Label::new("View"));
            let r = drop(ui, left, "View of the Tree", VIEWS[self.tree.view]);
            Popup::menu(&r).show(|ui| VIEWS.iter().enumerate().for_each(|(i, n)| { ui.selectable_value(&mut self.tree.view, i, *n); }));
            let r = group(ui, 17.0, &[Cell { w: right, ..cell("Assign Material", Art::No, "Assign Material") }]).remove(0);
            if r.on_hover_text("Give the selected polygons a material (M)").clicked() {
                self.run(Cmd::Material);
            }
            let on = self.tree.find.is_some();
            let r = group(ui, 17.0, &[Cell { w: 20.0, ..cell("Find Layers", Art::Line("funnel", TEXT), "").on(on) }]).remove(0);
            if r.on_hover_text("Show only layers whose name contains some letters").clicked() {
                self.tree.find = if on { None } else { Some(String::new()) };
            }
        });
        ui.horizontal(|ui| {
            ui.add_sized([34.0, 17.0], egui::Label::new("Filter"));
            let r = drop(ui, left, "Filter Groups", FILTERS[self.tree.filter]);
            Popup::menu(&r).show(|ui| FILTERS.iter().enumerate().for_each(|(i, n)| { ui.selectable_value(&mut self.tree.filter, i, *n); }));
            let r = drop(ui, right, "Add Layer", "Add Layer");
            Popup::menu(&r).show(|ui| self.add_menu(ui));
            let r = group(ui, 17.0, &[Cell { w: 20.0, ..cell("Unfold the Tree", Art::Line("branch", TEXT), "") }]).remove(0);
            if r.on_hover_text("Open or close all groups").clicked() {
                let l: Vec<u32> = self.scene.layers.iter().filter(|l| matches!(l.kind, Kind::Group { .. })).map(|l| l.id).collect();
                if l.iter().any(|i| !self.tree.open.contains(i)) {
                    self.tree.open.extend(l);
                } else {
                    self.tree.open.retain(|i| !l.contains(i));
                }
            }
        });
        if let Some(f) = &mut self.tree.find {
            let w = ui.available_width();
            field(ui, w, |ui| ui.add_sized([w, 19.0], egui::TextEdit::singleline(f).hint_text("Part of a name")));
        }

        // ---- the table
        let all = ui.available_rect_before_wrap();
        self.tree.over = ui.rect_contains_pointer(all);
        let p = ui.painter_at(all);
        p.rect_filled(all, 0.0, hex(0x9098a0));
        for i in 0..(all.height() / HIGH) as usize + 1 {
            if i % 2 == 0 {
                p.rect_filled(Rect::from_min_size(all.min + vec2(0.0, i as f32 * HIGH), vec2(all.width(), HIGH)), 0.0, hex(0x949ca4));
            }
        }
        let head = Rect::from_min_size(all.min, vec2(all.width(), HIGH));
        p.rect_filled(head, 0.0, hex(0x64707c));
        let mid = head.center().y;
        // Places of the columns: eye, blending, opacity, effect.
        let ce = all.right() - (all.width() * 0.28).clamp(96.0, 143.0);
        let (cb, co) = (ce - 62.0, ce - 44.0);
        glyph(&p, Pos2::new(all.left() + 12.0, mid), "eye", Color32::BLACK, 0.85);
        for (x, t) in [(all.left() + 39.0, "Name"), (cb + 5.0, "B"), (co + 5.0, "%"), (ce + 4.0, "Effect")] {
            p.text(Pos2::new(x, mid), Align2::LEFT_CENTER, t, font(11.5), hex(0xc4ccd4));
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.advance_cursor_after_rect(head);
        let rows = self.rows();
        let mut after: Option<Box<dyn FnOnce(&mut App)>> = None;
        egui::ScrollArea::vertical().auto_shrink([false; 2]).id_salt("shading").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (n, (row, deep)) in rows.iter().enumerate() {
                let next = rows.get(n + 1).map(|r| r.1).unwrap_or(0);
                // Lines go on where a later row of the same depth follows before a shallower one.
                let goes = |d: u32| rows[n + 1..].iter().map(|r| r.1).find(|x| *x <= d) == Some(d);
                let trail: Vec<bool> = (1..=*deep).map(goes).collect();
                if let Some(f) = self.tree_row(ui, *row, *deep, &trail, next > *deep, [cb, co, ce]) {
                    after = Some(f);
                }
            }
            let r = ui.available_rect_before_wrap();
            if r.height() > 0.0 && ui.allocate_rect(r, Sense::click()).clicked() {
                after = Some(Box::new(|a| {
                    a.picked.clear();
                    a.focus = Focus::Items;
                }));
            }
        });
        for x in [all.left() + 25.0, cb, co, ce] {
            p.vline(x, all.y_range(), Stroke::new(1.0, hex(0x707c88)));
        }
        p.rect_stroke(all, 0.0, Stroke::new(1.0, RIM), StrokeKind::Inside);
        if let Some(f) = after {
            f(self);
        }
    }

    /// Draws one row and tells what to do when something in it was used.
    fn tree_row(&mut self, ui: &mut Ui, row: Row, deep: u32, trail: &[bool], opened: bool, col: [f32; 3]) -> Option<Box<dyn FnOnce(&mut App)>> {
        let mut act: Option<Box<dyn FnOnce(&mut App)>> = None;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), HIGH), Sense::hover());
        if !ui.is_rect_visible(r) {
            return None;
        }
        let base = ui.scope_id().with(("shader", format!("{row:?}")));
        let layer = if let Row::Layer(i) = row { self.scene.layer(i).cloned() } else { None };
        let grip = Rect::from_min_max(r.min, Pos2::new(col[0], r.bottom()));
        let resp = ui.interact(grip, base, Sense::click_and_drag());
        let over = ui.rect_contains_pointer(r);
        let on = match row {
            Row::Layer(i) => self.focus == Focus::Layer && self.picked.contains(&i) || self.focus == Focus::Env && layer.as_ref().is_some_and(|l| l.kind == Kind::Env),
            Row::Render => self.focus == Focus::Render,
            Row::Light(i) | Row::Glow(i) => self.focus == Focus::Items && self.scene.sel.last() == Some(&i) && matches!(row, Row::Light(_)),
            _ => false,
        };
        let p = ui.painter_at(r);
        if on {
            p.rect_filled(r, 0.0, hex(0x505860));
        } else if over {
            p.rect_filled(r, 0.0, hex(0xa0a8b0));
        }
        let mid = r.center().y;
        let ink = if on { ACCENT } else { Color32::BLACK };
        let faint = hex(0x4a5662);
        let x = |k: f32| r.left() + 33.0 + 12.0 * k;
        // ---- lines of the tree
        for (k, more) in trail.iter().enumerate() {
            let last = k + 1 == trail.len();
            if *more || last {
                p.extend(Shape::dotted_line(&[Pos2::new(x(k as f32), r.top()), Pos2::new(x(k as f32), if *more { r.bottom() } else { mid })], faint, 2.0, 0.5));
            }
        }
        let d = deep as f32;
        if deep > 0 {
            p.extend(Shape::dotted_line(&[Pos2::new(x(d - 1.0), mid), Pos2::new(x(d - 1.0) + 7.0, mid)], faint, 2.0, 0.5));
        }
        // ---- folding
        let (fold, holds) = match row {
            Row::Render => (Some(RENDER), true),
            Row::Library => (Some(LIBRARY), self.scene.kids(LIBRARY).next().is_some()),
            Row::Lights => (Some(LIGHTS), true),
            Row::Light(i) => (Some(LAMP + i), true),
            Row::Places => (Some(PLACES), true),
            Row::Place => (Some(ENV), true),
            Row::Layer(i) if matches!(layer.as_ref().map(|l| &l.kind), Some(Kind::Group { .. })) => (Some(i), self.scene.kids(i).next().is_some()),
            _ => (None, false),
        };
        if let Some(f) = fold.filter(|_| holds) {
            let c = Pos2::new(x(d), mid);
            glyph(&p, c, if opened { "down" } else { "next" }, faint, 0.85);
            let t = ui.interact(Rect::from_center_size(c, vec2(12.0, HIGH)), base.with("fold"), Sense::click());
            t.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Unfold {}", self.row_name(row))));
            if t.clicked() {
                act = Some(Box::new(move |a| {
                    if !a.tree.open.remove(&f) {
                        a.tree.open.insert(f);
                    }
                }));
            }
        } else if deep > 0 {
            p.rect_filled(Rect::from_center_size(Pos2::new(x(d - 1.0) + 8.5, mid), vec2(3.0, 3.0)), 0.0, faint);
        }
        // ---- what can take new layers
        let takes = matches!(row, Row::Render | Row::Place) || matches!(layer.as_ref().map(|l| &l.kind), Some(Kind::Group { .. }));
        if takes {
            let c = Pos2::new(x(d) + 9.5, mid);
            p.text(c, Align2::CENTER_CENTER, "+", font(11.5), if on { hex(0xd0d0d0) } else { hex(0x303840) });
            let t = ui.interact(Rect::from_center_size(c, vec2(9.0, HIGH)), base.with("plus"), Sense::click());
            Popup::menu(&t.on_hover_text("Add a layer in here")).show(|ui| {
                match row {
                    Row::Layer(i) => (self.picked, self.focus) = (vec![i], Focus::Layer),
                    Row::Place => self.focus = Focus::Env,
                    _ => self.picked.clear(),
                }
                self.add_menu(ui)
            });
        }
        // ---- picture and name
        let c = Pos2::new(x(d) + 22.0, mid);
        let mut left = c.x + 12.0;
        match row {
            Row::Render => ball(&p, c, [0x28287c, 0x6060cc, 0xe0e0ff]),
            Row::Library | Row::Nodes => folder(&p, c, hex(0xe8e8e8)),
            Row::Lights | Row::Places | Row::Bake => left = x(d) + 18.0,
            Row::Light(_) => {
                p.circle_filled(c, 4.6, hex(0xf6efa0));
                p.circle_stroke(c, 4.6, Stroke::new(1.0, hex(0x606030)));
            }
            Row::Glow(_) => ball(&p, c, [0x7c6c1c, 0xdcc85c, 0xfffce0]),
            Row::Place => ball(&p, c, [0x28486c, 0x6ca0d0, 0xe4f4ff]),
            Row::Fx => {
                let q = Rect::from_min_max(c + vec2(-6.0, -1.5), c + vec2(6.0, 5.5));
                p.rect_filled(q, 1.0, hex(0x202428));
                p.add(Shape::convex_polygon(vec![c + vec2(-6.0, -2.5), c + vec2(5.0, -6.0), c + vec2(5.6, -3.6), c + vec2(-5.4, -0.4)], hex(0x202428), Stroke::NONE));
                for i in 0..3 {
                    p.line_segment([c + vec2(-4.0 + i as f32 * 3.6, 1.8), c + vec2(-2.6 + i as f32 * 3.6, -1.0)], Stroke::new(1.2, hex(0xe8e8e8)));
                }
            }
            Row::Layer(_) => {
                if let Some(l) = &layer {
                    mark(&p, c, &self.scene, l);
                }
            }
        }
        let name = self.row_name(row);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Layer {name}")));
        let id = layer.as_ref().map(|l| l.id);
        if let Some((_, t)) = self.tree.rename.as_mut().filter(|n| Some(n.0) == id) {
            let e = ui.put(Rect::from_min_max(Pos2::new(left - 3.0, r.top()), Pos2::new(col[0], r.bottom())), egui::TextEdit::singleline(t).text_color(Color32::BLACK));
            e.request_focus();
            if e.lost_focus() || ui.input(|i| i.key_pressed(K::Enter)) {
                return Some(Box::new(|a| {
                    if let Some((id, t)) = a.tree.rename.take() {
                        a.name_layer(id, &t);
                    }
                }));
            }
            return act;
        }
        let shown = layer.as_ref().is_none_or(|l| l.on);
        let text = if shown || on { ink } else { hex(0x66707a) };
        let own = matches!(row, Row::Layer(i) if self.focus == Focus::Layer && self.picked.last() == Some(&i));
        ui.painter_at(grip.with_max_x(col[0] - if over { 17.0 } else { 2.0 })).text(Pos2::new(left, mid), Align2::LEFT_CENTER, &name, if own { bold(11.5) } else { font(11.5) }, text);

        // ---- things that are no layers
        let Some(l) = layer else {
            if let Row::Glow(_) = row {
                p.text(Pos2::new(ce(col) - 4.0, mid), Align2::RIGHT_CENTER, "100", font(11.5), ink);
                p.text(Pos2::new(ce(col) + 4.0, mid), Align2::LEFT_CENTER, "(all)", font(11.5), ink);
            }
            if let Row::Light(i) = row {
                let eye = ui.interact(Rect::from_min_size(r.min, vec2(24.0, HIGH)), base.with("eye"), Sense::click());
                glyph(&p, Pos2::new(r.left() + 12.0, mid), "eye", if self.scene.get(i).is_some_and(|i| i.visible) { ink } else { ink.gamma_multiply(0.2) }, 0.85);
                if eye.clicked() {
                    return Some(Box::new(move |a| {
                        a.remember("Visibility");
                        if let Some(i) = a.scene.get_mut(i) {
                            i.visible = !i.visible;
                        }
                    }));
                }
            }
            // Layers dropped on a branch go on top of it.
            if let Some(u) = match row { Row::Render => Some(RENDER), Row::Library => Some(LIBRARY), Row::Place => Some(ENV), _ => None }
                && let Some(c) = resp.dnd_release_payload::<Carry>()
            {
                return Some(Box::new(move |a| a.put_layers(c.0, u, None)));
            }
            if resp.clicked() {
                return Some(Box::new(move |a| {
                    a.low = LowTab::Properties;
                    match row {
                        Row::Render => a.focus = Focus::Render,
                        Row::Place | Row::Places => a.focus = Focus::Env,
                        Row::Light(i) | Row::Glow(i) => a.select_items(vec![i]),
                        _ => {}
                    }
                }));
            }
            return act;
        };

        // ---- the columns of a layer
        let id = l.id;
        let fixed = l.kind == Kind::Env;
        let eye = ui.interact(Rect::from_min_size(r.min, vec2(24.0, HIGH)), base.with("eye"), Sense::click());
        eye.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Show {name}")));
        glyph(&p, Pos2::new(r.left() + 12.0, mid), "eye", if l.on { ink } else { ink.gamma_multiply(0.2) }, 0.85);
        if eye.on_hover_text("Use this layer or leave it out").clicked() && !fixed {
            // The eye works on everything chosen when it belongs to that.
            return Some(Box::new(move |a| {
                a.remember("Enable Layer");
                let to = !a.scene.layer(id).is_some_and(|l| l.on);
                let many = a.chosen();
                let many = if many.contains(&id) { many } else { vec![id] };
                a.scene.layers.iter_mut().filter(|l| many.contains(&l.id)).for_each(|l| l.on = to);
            }));
        }
        let cell = |ui: &mut Ui, a: f32, b: f32, what: &str| {
            let t = ui.interact(Rect::from_min_max(Pos2::new(a, r.top()), Pos2::new(b, r.bottom())), base.with(what), Sense::click());
            t.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{what} {name}")));
            t
        };
        p.text(Pos2::new(col[0] + 9.0, mid), Align2::CENTER_CENTER, SHORT[l.blend.min(14) as usize], font(9.5), ink);
        p.text(Pos2::new(col[2] - 5.0, mid), Align2::RIGHT_CENTER, format!("{:.0}", l.opacity * 100.0), font(11.5), ink);
        ui.painter_at(Rect::from_min_max(Pos2::new(col[2], r.top()), r.max - vec2(16.0, 0.0))).text(Pos2::new(col[2] + 4.0, mid), Align2::LEFT_CENTER, effect_name(&l.effect), font(11.5), ink);
        if !fixed && !matches!(l.kind, Kind::Output(_) | Kind::Shader(_)) {
            Popup::menu(&cell(ui, col[0], col[1], "Blend").on_hover_text(format!("Blend Mode: {}", BLENDS[l.blend.min(14) as usize]))).show(|ui| {
                for (i, n) in BLENDS.iter().enumerate() {
                    if ui.selectable_label(l.blend as usize == i, *n).clicked() {
                        act = Some(Box::new(move |a| {
                            a.remember("Blend Mode");
                            a.scene.layer_mut(id).unwrap().blend = i as u8;
                        }));
                        ui.close();
                    }
                }
            });
        }
        if !fixed && !matches!(l.kind, Kind::Output(_)) {
            let t = cell(ui, col[1], col[2], "Opacity");
            Popup::menu(&t).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                ui.set_width(210.0);
                let mut v = l.opacity;
                if num_row(ui, "Opacity", &mut v, Unit::Pct, 0.0, 1.0) {
                    self.remember_once("Opacity");
                    self.scene.layer_mut(id).unwrap().opacity = v;
                }
            });
        }
        if !fixed && l.effect != "envColor" && !matches!(l.kind, Kind::Group { .. }) {
            glyph(&p, Pos2::new(r.right() - 9.0, mid), "down", ink, 0.85);
            Popup::menu(&cell(ui, col[2], r.right(), "Effect")).show(|ui| {
                if let Some(e) = App::effect_menu(ui, &l) {
                    act = Some(Box::new(move |a| {
                        a.remember("Set Effect");
                        a.scene.layer_mut(id).unwrap().effect = e.into();
                    }));
                }
            });
        }
        // ---- a round button that takes the layer away
        if over && !fixed {
            let c = Pos2::new(col[0] - 9.0, mid);
            let t = ui.interact(Rect::from_center_size(c, vec2(14.0, 14.0)), base.with("gone"), Sense::click());
            t.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Delete {name}")));
            p.circle_filled(c, 5.6, if t.hovered() { hex(0x802020) } else { Color32::BLACK });
            for k in [1.0, -1.0] {
                p.line_segment([c + vec2(-2.4, -2.4 * k), c + vec2(2.4, 2.4 * k)], Stroke::new(1.6, Color32::WHITE));
            }
            if t.on_hover_text("Delete this layer").clicked() {
                return Some(Box::new(move |a| {
                    a.remember("Delete Layer");
                    a.scene.remove_layers(&[id]);
                    a.check_picked();
                }));
            }
        }
        // ---- moving, choosing, right button
        resp.dnd_set_drag_payload(Carry(id));
        let at = ui.input(|i| i.pointer.interact_pos()).map(|q| (q.y - r.top()) / HIGH).unwrap_or(0.5);
        let group = matches!(l.kind, Kind::Group { .. });
        let place = if group && (0.25..0.75).contains(&at) { None } else { Some(at < 0.5) };
        if resp.dnd_hover_payload::<Carry>().is_some_and(|c| c.0 != id) {
            match place {
                None => { p.rect_stroke(r, 0.0, Stroke::new(1.5, ACCENT), StrokeKind::Inside); }
                Some(above) => { p.hline(r.x_range(), if above { r.top() + 1.0 } else { r.bottom() - 1.0 }, Stroke::new(2.0, ACCENT)); }
            }
        }
        if let Some(c) = resp.dnd_release_payload::<Carry>() {
            let up = if place.is_none() { id } else { l.up };
            return Some(Box::new(move |a| a.put_layers(c.0, up, place.map(|above| (id, above)))));
        }
        if resp.double_clicked() && !fixed {
            self.tree.rename = Some((id, name.clone()));
        } else if resp.clicked() {
            let m = ui.input(|i| i.modifiers);
            let order: Vec<u32> = self.rows().iter().filter_map(|r| if let Row::Layer(i) = r.0 { Some(i) } else { None }).collect();
            act = Some(Box::new(move |a| {
                let had = a.chosen();
                a.low = LowTab::Properties;
                if fixed {
                    a.focus = Focus::Env;
                    return;
                }
                a.focus = Focus::Layer;
                let spot = |i: u32| order.iter().position(|o| *o == i);
                a.picked = match had.last().and_then(|h| spot(*h)).zip(spot(id)) {
                    _ if m.command && had.contains(&id) && had.len() > 1 => had.into_iter().filter(|i| *i != id).collect(),
                    _ if m.command => had.into_iter().filter(|i| *i != id).chain([id]).collect(),
                    Some((f, t)) if m.shift => {
                        // Everything between the last one and this one.
                        let new: Vec<u32> = order[f.min(t)..=f.max(t)].iter().copied().filter(|i| *i != id).collect();
                        had.into_iter().filter(|i| *i != id && !new.contains(i)).chain(new.iter().copied()).chain([id]).collect()
                    }
                    _ => vec![id],
                };
            }));
        }
        resp.context_menu(|ui| {
            ui.set_min_width(130.0);
            if !self.picked.contains(&id) || self.focus != Focus::Layer {
                (self.picked, self.focus) = (vec![id], Focus::Layer);
            }
            let mut b = |ui: &mut Ui, n: &str, key: &str, f: Box<dyn FnOnce(&mut App)>| {
                if ui.add(egui::Button::new(n).shortcut_text(crate::ui::key_names(key))).clicked() {
                    act = Some(f);
                    ui.close();
                }
            };
            if fixed {
                ui.colored_label(FAINT, "The surroundings always have this layer");
                return;
            }
            let t = name.clone();
            b(ui, "Rename", "Enter", Box::new(move |a| a.tree.rename = Some((id, t))));
            if group {
                b(ui, "Select Polygons", "", Box::new(move |a| a.polys_of(id)));
            }
            b(ui, "Duplicate", "Ctrl+D", Box::new(|a| a.copy_layers()));
            b(ui, "Group Layers", "Ctrl+G", Box::new(|a| a.group_layers()));
            if !self.scene.layer_under(id, LIBRARY) {
                b(ui, "Move to Library", "", Box::new(move |a| a.put_layers(id, LIBRARY, None)));
            }
            b(ui, "Delete", "Del", Box::new(|a| a.delete_layers()));
        });
        act
    }
    fn row_name(&self, row: Row) -> String {
        let item = |i: u32| self.scene.get(i).map(|i| i.name.clone()).unwrap_or_default();
        match row {
            Row::Render => "Render".into(),
            Row::Library => "Library".into(),
            Row::Nodes => "Nodes".into(),
            Row::Lights => "Lights".into(),
            Row::Light(i) => item(i),
            Row::Glow(_) => "Light Material".into(),
            Row::Places => "Environments".into(),
            Row::Place => "Environment".into(),
            Row::Bake => "Bake Items".into(),
            Row::Fx => "FX".into(),
            Row::Layer(i) => self.scene.layer(i).map(|l| self.scene.layer_name(l)).unwrap_or_default(),
        }
    }
    /// Drops layers in a new place, with all other chosen ones when the carried one is chosen too.
    fn put_layers(&mut self, id: u32, up: u32, near: Option<(u32, bool)>) {
        let l = self.tops();
        let l = if l.contains(&id) { l } else { vec![id] };
        let fits = |i: &u32| {
            self.scene.layer(*i).is_some_and(|x| match x.kind {
                Kind::Env => false,
                // Outputs and shaders mean nothing in the surroundings, and outputs only count at the top.
                Kind::Output(_) => up == RENDER || up == LIBRARY,
                Kind::Shader(_) | Kind::Group { .. } | Kind::Material { .. } | Kind::Fur(_) => up != ENV,
                _ => true,
            })
        };
        if !l.iter().all(fits) {
            return self.warn("This layer does not work there");
        }
        let old = self.state();
        if self.scene.move_layers(&l, up, near) {
            let env = self.scene.layer_under(up, ENV);
            for i in &l {
                let t = self.scene.layer_mut(*i).unwrap();
                if env {
                    t.effect = "envColor".into();
                } else if t.effect == "envColor" {
                    t.effect = "diffColor".into();
                }
            }
            self.hist.push("Move Layer", old);
            self.dirty = true;
            self.log.push("Move Layer".into());
            self.tree.open.insert(up);
        }
    }
}
fn ce(col: [f32; 3]) -> f32 {
    col[2]
}
/// Colours are shown for the eye, measurements as they are.
fn gamma_of(output: &str) -> f32 {
    let plain = ["shade.alpha", "depth", "shadow", "occl.ambient", "shade.normal", "mat.diffAmt", "mat.specAmt", "mat.rough", "mat.reflAmt", "mat.tranAmt"];
    if plain.contains(&output) || output.starts_with("geo.") { 1.0 } else { 2.2 }
}

/// The settings of one layer. Tells the name of the change, if there was one.
pub fn form(ui: &mut Ui, was: &Scene, s: &mut Scene, id: u32, tab: &str) -> Option<&'static str> {
    was.layer(id)?;
    let big = 1e6;
    let mut any = false;
    let mats: Vec<String> = was.materials.iter().map(|m| m.name.clone()).collect();
    let env = was.layer_under(id, ENV);
    let i = s.layers.iter().position(|l| l.id == id)?;
    let l = &mut s.layers[i];
    let output = matches!(l.kind, Kind::Output(_));
    let texture = matches!(l.kind, Kind::Image { .. } | Kind::Constant { .. } | Kind::Gradient { .. } | Kind::Pattern(_));
    let shader = matches!(l.kind, Kind::Shader(_));
    if output {
        any |= tick(ui, "Enable", &mut l.on);
    } else if !tab.starts_with("Material") || tab == "Material Trans" {
        if section(ui, "Layer") {
            any |= tick(ui, "Enable", &mut l.on);
            if matches!(l.kind, Kind::Material { .. }) || shader {
                dead(ui, &["?Invert"]);
            } else {
                any |= tick(ui, "Invert", &mut l.invert);
            }
            dead(ui, &["*GL Display", "*Render", "?Ignore Scale Group"]);
            if shader {
                dead(ui, &["^Blend Mode=Normal"]);
            } else {
                let mut b = l.blend as usize;
                any |= choose(ui, "Blend Mode", &mut b, &BLENDS);
                l.blend = b as u8;
            }
            any |= num_row(ui, "Opacity", &mut l.opacity, Unit::Pct, 0.0, 1.0);
        }
    }
    if texture && !env {
        let names: Vec<&str> = EFFECTS.iter().map(|e| e.1).collect();
        let old = EFFECTS.iter().position(|e| e.0 == l.effect);
        let mut e = old.unwrap_or(usize::MAX);
        if choose(ui, "Effect", &mut e, &names) {
            l.effect = EFFECTS[e].0.into();
            any = true;
        }
        if old.is_none() {
            note(ui, &format!("{} has no influence here yet.", effect_name(&l.effect)));
        }
    }
    match &mut l.kind {
        Kind::Group { by, item } => {
            heading(ui, "Polygon Tags");
            let mut t = match by { By::All => 0, By::Material(_) => 1, By::Set(_) => 2, By::Part(_) => 3 };
            if choose(ui, "Polygon Tag Type", &mut t, &["(all)", "Material", "Selection Set", "Part"]) {
                *by = match t { 1 => By::Material(0), 2 => By::Set(String::new()), 3 => By::Part(0), _ => By::All };
                any = true;
            }
            match by {
                By::Material(k) => {
                    let mut n = *k as usize;
                    any |= choose(ui, "Polygon Tag", &mut n, &mats);
                    *k = n as u16;
                    if n > 0
                        && let Some(m) = s.materials.get_mut(n)
                    {
                        any |= row(ui, "Tag Name", |ui, w| field(ui, w, |ui| ui.add_sized([w, 19.0], egui::TextEdit::singleline(&mut m.name)))).changed();
                    }
                }
                By::Set(n) => {
                    let mut l: Vec<String> = was.items.iter().filter_map(|i| i.mesh()).flat_map(|m| m.sets.iter().filter(|s| s.mode == 2).map(|s| s.name.clone())).collect();
                    l.sort();
                    l.dedup();
                    if l.is_empty() {
                        note(ui, "No stored selections of polygons yet.");
                    } else {
                        let mut k = l.iter().position(|x| x == n).unwrap_or(usize::MAX);
                        if choose(ui, "Polygon Tag", &mut k, &l) {
                            *n = l[k].clone();
                            any = true;
                        }
                    }
                }
                By::Part(k) => {
                    any |= row(ui, "Polygon Tag", |ui, w| field(ui, w, |ui| ui.add_sized([w, 19.0], egui::DragValue::new(k)))).changed();
                }
                By::All => {}
            }
            let l: Vec<(Option<u32>, &str)> = [(None, "(all)")].into_iter().chain(was.items.iter().filter(|i| was.shape(i.id).is_some()).map(|i| (Some(i.id), i.name.as_str()))).collect();
            let mut k = l.iter().position(|x| x.0 == *item).unwrap_or(0);
            if choose(ui, "Item", &mut k, &l.iter().map(|x| x.1).collect::<Vec<_>>()) {
                *item = l[k].0;
                any = true;
            }
        }
        Kind::Material { of, own } => {
            let m = match of {
                Some(k) => s.materials.get_mut(*k as usize)?,
                None => own,
            };
            any |= material(ui, m, tab);
        }
        Kind::Shader(x) => {
            heading(ui, "Shading");
            any |= num_row(ui, "Lighting: Direct", &mut x.direct, Unit::Pct, 0.0, 100.0);
            any |= num_row(ui, "Lighting: Indirect", &mut x.indirect, Unit::Pct, 0.0, 100.0);
            any |= num_row(ui, "Indirect Saturation", &mut x.saturation, Unit::Pct, 0.0, 4.0);
            heading(ui, "Visibility");
            for (n, f) in ["Cast Shadows", "Receive Shadows", "Visible to Camera", "Visible to Indirect Rays", "Visible to Reflection Rays", "Visible to Refraction Rays"].iter().zip(&mut x.flags) {
                any |= tick(ui, n, f);
            }
            heading(ui, "Alpha");
            let mut a = x.alpha as usize;
            any |= choose(ui, "Alpha Type", &mut a, &["Opacity", "Constant", "Shadow Catcher"]);
            x.alpha = a as u8;
            if a == 1 {
                any |= num_row(ui, "Alpha Value", &mut x.alpha_val, Unit::Pct, 0.0, 1.0);
            }
            heading(ui, "Fog");
            let mut f = x.fog as usize;
            any |= choose(ui, "Fog Type", &mut f, &["None", "Linear", "Exponential"]);
            x.fog = f as u8;
            if f > 0 {
                any |= num_row(ui, "Start Distance", &mut x.fog_start, Unit::Dist, 0.0, big);
                if f == 1 {
                    any |= num_row(ui, "End Distance", &mut x.fog_end, Unit::Dist, 0.0, big);
                } else {
                    any |= num_row(ui, "Density", &mut x.fog_density, Unit::Pct, 0.0, 100.0);
                }
                any |= tick(ui, "Use Environment Color", &mut x.fog_env);
                if !x.fog_env {
                    any |= color_row(ui, "Fog Color", &mut x.fog_col);
                }
            }
        }
        Kind::Output(o) => {
            heading(ui, "Output");
            let names: Vec<&str> = OUTPUTS.iter().map(|o| o.1).collect();
            let mut e = OUTPUTS.iter().position(|e| e.0 == l.effect).unwrap_or(usize::MAX);
            if choose(ui, "Effect", &mut e, &names) {
                l.effect = OUTPUTS[e].0.into();
                o.gamma = gamma_of(OUTPUTS[e].0);
                any = true;
            }
            any |= num_row(ui, "Output Gamma", &mut o.gamma, Unit::Num, 0.1, 10.0);
            any |= num_row(ui, "Exposure Black Level", &mut o.black, Unit::Num, 0.0, 1000.0);
            any |= num_row(ui, "Exposure White Level", &mut o.white, Unit::Num, 0.001, 1000.0);
            any |= num_row(ui, "Saturation", &mut o.saturation, Unit::Pct, 0.0, 4.0);
            if l.effect == "depth" {
                any |= num_row(ui, "Maximum Depth", &mut o.depth, Unit::Dist, 0.001, big);
            }
            note(ui, "Choose the output to look at in the Render window.");
        }
        Kind::Env => {}
        Kind::Fur(f) => any |= crate::wool::fur_form(ui, f, was),
        Kind::Image { pic, low, high, alpha } => {
            heading(ui, "Image Map");
            let names: Vec<&str> = ["(none)"].into_iter().chain(was.images.iter().map(|i| i.name.as_str())).collect();
            let mut k = pic.map(|p| p + 1).unwrap_or(0);
            if choose(ui, "Image", &mut k, &names) {
                *pic = k.checked_sub(1);
                any = true;
            }
            any |= num_row(ui, "Low Value", low, Unit::Pct, -big, big);
            any |= num_row(ui, "High Value", high, Unit::Pct, -big, big);
            let mut a = *alpha as usize;
            any |= choose(ui, "Alpha Channel", &mut a, &["Use", "Ignore", "Only"]);
            *alpha = a as u8;
        }
        Kind::Constant { value, color } => {
            heading(ui, "Constant");
            any |= num_row(ui, "Value", value, Unit::Pct, -big, big);
            any |= color_row(ui, "Color", color);
        }
        Kind::Gradient { input, keys } => {
            heading(ui, "Gradient");
            let mut k = *input as usize;
            let names = INPUTS.map(|i| i.0);
            if choose(ui, "Input Parameter", &mut k, &names) {
                // The keys keep their relative places when the span changes.
                let span = |k: usize| match k { 0 => 90.0, 2 => 10.0, _ => 1.0 };
                keys.iter_mut().for_each(|x| x.at *= span(k) / span(*input as usize));
                *input = k as u8;
                any = true;
            }
            let (mut gone, mut more) = (None, None);
            for (n, k) in keys.iter_mut().enumerate() {
                let unit = match input { 0 => Unit::Angle, 2 | 5 => Unit::Dist, _ => Unit::Pct };
                any |= num_row(ui, &format!("Key {} Position", n + 1), &mut k.at, unit, -big, big);
                any |= color_row(ui, "Color", &mut k.color);
                any |= num_row(ui, "Value", &mut k.value, Unit::Pct, -big, big);
                row(ui, "", |ui, _| {
                    ui.push_id(n, |ui| {
                        if ui.button("Add Key").clicked() {
                            more = Some(n);
                        }
                        if ui.button("Remove").clicked() {
                            gone = Some(n);
                        }
                    });
                });
            }
            if let Some(n) = gone.filter(|_| keys.len() > 1) {
                keys.remove(n);
                any = true;
            }
            if let Some(n) = more {
                let at = keys.get(n + 1).map(|k| (k.at + keys[n].at) * 0.5).unwrap_or(keys[n].at + if *input == 0 { 10.0 } else { 0.1 });
                let (v, c) = ramp(keys, at);
                keys.insert(n + 1, Key { at, color: c.to_array(), value: v });
                any = true;
            } else if any {
                keys.sort_by(|a, b| a.at.total_cmp(&b.at));
            }
        }
        Kind::Pattern(p) => {
            let w = p.pat.words();
            heading(ui, w.name);
            for i in 0..2 {
                let n = |t: &str| if w.sides[0] == "1" { format!("{t} {}", w.sides[i]) } else { format!("{} {t}", w.sides[i]) };
                any |= num_row(ui, &n("Value"), &mut p.val[i], Unit::Pct, -big, big);
                any |= color_row(ui, &n("Color"), &mut p.col[i]);
                any |= num_row(ui, &n("Alpha"), &mut p.alpha[i], Unit::Pct, 0.0, 1.0);
            }
            any |= num_row(ui, "Bias", &mut p.bias, Unit::Pct, 0.0, 1.0);
            any |= num_row(ui, "Gain", &mut p.gain, Unit::Pct, 0.0, 1.0);
            if !w.forms.is_empty() {
                let mut k = p.form as usize;
                any |= choose(ui, "Type", &mut k, w.forms);
                p.form = k as u8;
            }
            for ((n, start, a, b), v) in w.more.iter().zip(&mut p.more) {
                let unit = if n.contains("Scale") || *n == "Wavelength" { Unit::Dist } else if *n == "Sources" || n.starts_with("Freq") { Unit::Num } else { Unit::Pct };
                any |= num_row(ui, n, v, unit, *a, *b);
                if matches!(*n, "Sources" | "Frequencies") {
                    *v = v.round();
                }
                if !v.is_finite() {
                    *v = *start;
                }
            }
        }
    }
    if texture && !matches!(s.layers[i].kind, Kind::Constant { .. } | Kind::Gradient { input: 0..=4 | 6.., .. }) {
        heading(ui, "Texture Locator");
        let place: &mut Place = &mut s.layers[i].place;
        let mut k = place.proj as usize;
        if env {
            note(ui, "Lies around the scene like a sphere.");
        } else {
            any |= choose(ui, "Projection Type", &mut k, &PROJECTIONS);
            place.proj = k as u8;
        }
        if k != 5 {
            if (1..4).contains(&k) {
                let mut a = place.axis as usize;
                any |= choose(ui, "Projection Axis", &mut a, &["X", "Y", "Z"]);
                place.axis = a as u8;
            }
            if !env {
                for a in 0..3 {
                    any |= num_row(ui, &format!("Position {}", letter(a)), &mut place.pos[a], Unit::Dist, -big, big);
                }
            }
            for a in 0..3 {
                any |= num_row(ui, &format!("Rotation {}", letter(a)), &mut place.rot[a], Unit::Angle, -big, big);
            }
            for a in 0..3 {
                any |= num_row(ui, &format!("Size {}", letter(a)), &mut place.size[a], Unit::Dist, 1e-4, big);
            }
            if !env {
                any |= tick(ui, "World Coordinates", &mut place.world);
            }
        }
        if k != 0 {
            for (a, n) in ["Horizontal", "Vertical"].iter().enumerate() {
                any |= num_row(ui, &format!("{n} Wrap"), &mut place.wrap[a], Unit::Num, -big, big);
                let mut t = place.tile[a] as usize;
                any |= choose(ui, &format!("{n} Repeat"), &mut t, &TILES);
                place.tile[a] = t as u8;
            }
            any |= num_row(ui, "UV Rotation", &mut place.turn, Unit::Angle, -big, big);
        }
    }
    any.then_some("Layer Settings")
}

fn material(ui: &mut Ui, m: &mut Material, tab: &str) -> bool {
    let mut any = false;
    let p = |ui: &mut Ui, n: &str, v: &mut f32| num_row(ui, n, v, Unit::Pct, 0.0, 1.0);
    match tab {
        "Material Ref" => {
            if section(ui, "Diffuse and Specular") {
                dead(ui, &["^Shading Model=Traditional"]);
                any |= p(ui, "Diffuse Amount", &mut m.diff_amt);
                any |= color_row(ui, "Diffuse Color", &mut m.diff_col);
                any |= p(ui, "Diffuse Roughness", &mut m.diff_rough);
                dead(ui, &["?GL Override", "-", "?Use Refractive Index"]);
                any |= p(ui, "Specular Amount", &mut m.spec_amt);
                any |= p(ui, "Fresnel", &mut m.spec_fres);
                any |= color_row(ui, "Specular Color", &mut m.spec_col);
                groove(ui);
                any |= p(ui, "Roughness", &mut m.rough);
                dead(ui, &["Anisotropy=0.0 %", "^Anisotropy Map=...", "-", "^Reflection Type=Full Scene"]);
                any |= p(ui, "Reflection Amount", &mut m.refl_amt);
                any |= p(ui, "Reflection Fresnel", &mut m.fresnel);
                any |= color_row(ui, "Reflection Color", &mut m.refl_col);
                any |= tick(ui, "Blurry Reflection", &mut m.blurry);
                groove(ui);
                any |= p(ui, "Clearcoat Amount", &mut m.coat);
                dead(ui, &["Clearcoat Roughness=0.0 %", "Clearcoat Bump=100.0 %"]);
            }
            if section(ui, "Surface Normal") {
                any |= num_row(ui, "Bump Amplitude", &mut m.bump, Unit::Dist, -1000.0, 1000.0);
                dead(ui, &["Displacement Distance=20 mm", "-", "Smoothing=100.0 %"]);
                any |= num_row(ui, "Smoothing Angle", &mut m.smooth, Unit::Angle, 0.0, 180.0);
                dead(ui, &["?Double Sided", "^Normal Method=Default", "-", "^Area Weighting=None"]);
            }
        }
        "Material Trans" => {
            if section(ui, "Transparency") {
                any |= p(ui, "Transparent Amount", &mut m.tran_amt);
                ui.add_enabled_ui(m.tran_amt > 0.0, |ui| {
                    any |= color_row(ui, "Transparent Color", &mut m.tran_col);
                    dead(ui, &["Absorption Distance=0 m"]);
                    any |= num_row(ui, "Refractive Index", &mut m.ior, Unit::Num, 1.0, 4.0);
                    dead(ui, &["Dispersion=0.0"]);
                    any |= p(ui, "Refraction Roughness", &mut m.tran_rough);
                });
                groove(ui);
                any |= p(ui, "Dissolve Amount", &mut m.dissolve);
            }
            if section(ui, "Subsurface Scattering") {
                dead(ui, &["Subsurface Amount=0.0 %", "Subsurface Color=0.91   0.91   0.91", "Scattering Distance=5 mm", "Maximum Depth=1 m", "Front Weighting=50.0 %", "?Same Surface Only"]);
            }
            if section(ui, "Luminosity") {
                any |= num_row(ui, "Luminous Intensity", &mut m.lum, Unit::Glow, 0.0, 1e6);
                any |= color_row(ui, "Luminous Color", &mut m.lum_col);
            }
        }
        _ => {
            if section(ui, "Ray Tracing") {
                dead(ui, &["Importance=100.0 %", "Exit Color=0.0   0.0   0.0", "?Use Vertex Irradiance Map", "LPE Label="]);
            }
            if section(ui, "Clipping") {
                dead(ui, &["*Enable Surface Clipping", "?Matte Clipping", "Matte Color=0.0   0.0   0.0", "Clip Value=100.0 %", "?Use Boolean Material", "-", "?Boolean Subtract"]);
            }
            if section(ui, "Volumetrics") {
                dead(ui, &["Scattering Amount=100.0 %", "Scattering Color=1.0   1.0   1.0", "Absorption Amount=100.0 %", "Absorption Color=1.0   1.0   1.0", "Luminosity Amount=0.0 %", "Luminosity Color=1.0   1.0   1.0", "Density=100.0 %", "Red Shift=0.0 %"]);
            }
        }
    }
    any
}
