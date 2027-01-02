//! The Select tab: its rows, the small windows it opens, and the ways of picking that stay on
//! until they are put away.
use crate::app::*;
use crate::cmds::Ext;
use crate::mesh::*;
use crate::scene::What;
use crate::tools::{Fall, Unit};
use crate::ui::*;
use crate::view::Pick;
use crate::viewport::Op;
use crate::way as pick;
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Popup, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use glam::Vec2;

pub const SHAPES: [&str; 4] = ["Lasso", "Rectangle", "Circle", "Ellipse"];
pub const TAGS: [&str; 3] = ["Material", "Part", "Selection Set"];
pub const FALLS: [&str; 4] = ["Select Falloff - Linear", "Select Falloff - Radial", "Select Falloff - Vertex Map", "Select Falloff - Lasso"];

/// A way of picking that lasts until another tool is taken.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Way {
    Loop,
    Coplanar,
    /// By a falloff: along a line, round, or by a weight map.
    Fall(usize),
}
/// A small window that asks before something is selected.
#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    Sharp { min: f32, max: f32 },
    Flat(f32),
    Line(f32),
    Diagonal { flat: f32, max: f32, mat: bool, part: bool, set: bool },
    Assign { name: String, off: bool },
    Use { k: usize, off: bool },
    Delete { k: usize, all: bool },
    Group { k: usize },
    Relax { times: f32, hold: bool },
    /// A window of `forms`.
    Form { f: crate::forms::Form, p: crate::tools::Params, text: String, col: [f32; 3] },
}
pub struct Picking {
    /// Outline drawn with the mouse, see `SHAPES`.
    pub shape: usize,
    /// What the material mode goes by, see `TAGS`.
    pub tag: usize,
    /// Adding a part also takes the shortest way to it.
    pub path: bool,
    /// The nearest part is taken, however far away the pointer is.
    pub lazy: bool,
    pub way: Option<Way>,
    pub rule: pick::LoopRule,
    pub plane: pick::Plane,
    pub fall: usize,
    /// Least weight, 0 add / 1 set / 2 remove, and all / any / average of the corners.
    pub weight: f32,
    pub mix: usize,
    pub part: usize,
    pub map: usize,
    /// The selection a falloff started from.
    base: (Vec<u32>, Vec<E>, Vec<u32>),
    pub ask: Option<Ask>,
    /// The falloff of the tools, which comes back when selecting by one is over.
    pub kept: Option<crate::tools::Falloff>,
    /// The last of points, edges and polygons that was worked with.
    pub last: Mode,
}
impl Default for Picking {
    fn default() -> Self {
        Picking {
            shape: 0,
            tag: 0,
            path: false,
            lazy: false,
            way: None,
            rule: Default::default(),
            plane: Default::default(),
            fall: 0,
            weight: 0.5,
            mix: 1,
            part: 0,
            map: 0,
            base: Default::default(),
            ask: None,
            kept: None,
            last: Mode::Poly,
        }
    }
}

/// The outline between where the button went down and where the pointer is now.
pub fn outline(shape: usize, a: Vec2, b: Vec2) -> Vec<Vec2> {
    let round = |c: Vec2, r: Vec2| (0..64).map(|i| c + Vec2::from_angle(i as f32 / 64.0 * std::f32::consts::TAU) * r).collect();
    match shape {
        1 => vec![a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)],
        2 => round(a, Vec2::splat(a.distance(b))),
        _ => round((a + b) * 0.5, (b - a).abs() * 0.5),
    }
}

/// One line of a block of words.
struct Line {
    name: String,
    key: String,
    dim: bool,
    on: bool,
    tri: bool,
    pic: bool,
}
const HIGH: f32 = 22.0;
/// Words below each other in one block, the shortcut at the right.
fn block(ui: &mut Ui, l: &[Line], w: f32) -> Vec<egui::Response> {
    let (all, _) = ui.allocate_exact_size(vec2(w, HIGH * l.len() as f32), Sense::hover());
    ui.painter().rect_filled(all, 5.0, BUTTON);
    let n = l.len();
    let out = l
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let r = Rect::from_min_size(all.min + vec2(0.0, i as f32 * HIGH), vec2(w, HIGH));
            let resp = ui.interact(r, ui.scope_id().with(("line", &l.name)), Sense::click());
            let (a, b) = (if i == 0 { 5 } else { 0 }, if i + 1 == n { 5 } else { 0 });
            let lit = l.on || resp.is_pointer_button_down_on();
            let fill = if lit { PRESS } else if resp.hovered() { HOVER } else { BUTTON };
            let p = ui.painter_at(r);
            p.rect_filled(r, CornerRadius { nw: a, ne: a, sw: b, se: b }, fill);
            if i > 0 {
                p.hline(r.x_range(), r.top(), Stroke::new(1.0, hex(0x484848)));
            }
            let ink = if lit { Color32::BLACK } else if l.dim { hex(0x8a8a8a) } else if resp.hovered() { Color32::WHITE } else { hex(0xe0e0e0) };
            let y = r.center().y;
            if l.pic {
                // A pointer over a sheet.
                let c = Rect::from_center_size(Pos2::new(r.left() + 12.0, y), vec2(14.0, 14.0));
                p.rect_filled(c, 1.0, hex(0x305878));
                for k in 0..3 {
                    p.hline(c.x_range().shrink(2.0), c.top() + 3.0 + 4.0 * k as f32, Stroke::new(1.0, hex(0x5c88a8)));
                }
                let q = c.center() + vec2(-3.0, -4.0);
                p.add(egui::Shape::convex_polygon(vec![q, q + vec2(8.0, 6.5), q + vec2(0.0, 10.0)], hex(0xf0f0f0), Stroke::new(0.6, Color32::BLACK)));
            }
            p.text(Pos2::new(r.left() + 22.0, y), Align2::LEFT_CENTER, &l.name, FontId::proportional(11.5), ink);
            p.text(Pos2::new(r.right() - 5.0, y), Align2::RIGHT_CENTER, &l.key, FontId::proportional(11.5), if lit { Color32::BLACK } else { hex(0x8a8a8a) });
            if l.tri {
                crate::desk::corner(&p, r);
            }
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &l.name));
            resp
        })
        .collect();
    ui.painter().rect_stroke(all, 5.0, Stroke::new(1.0, hex(0x303030)), StrokeKind::Inside);
    out
}

/// The blocks of the tab from top to bottom.
pub fn blocks() -> [Vec<Cmd>; 6] {
    use Cmd::X;
    [
        vec![Cmd::SelAll, Cmd::Invert, Cmd::Connected, X(Ext::InvertConnected), Cmd::Grow, Cmd::Shrink, X(Ext::CloseLoop)],
        vec![Cmd::Loop, Cmd::LoopNext, Cmd::LoopPrev, Cmd::Ring, X(Ext::CondLoop), X(Ext::CondTool), X(Ext::FallPick(0))],
        vec![
            X(Ext::More), X(Ext::Less), X(Ext::Convert), Cmd::Boundary, X(Ext::Mirrored), X(Ext::CoplanarTool), X(Ext::CoplanarEdges), X(Ext::Colinear), X(Ext::Between),
        ],
        vec![X(Ext::Diagonal), X(Ext::SharpAsk)],
        vec![X(Ext::Sets), X(Ext::SetAssign), X(Ext::SetGroup), X(Ext::SetUse), X(Ext::SetDelete)],
        vec![X(Ext::Lazy)],
    ]
}

impl App {
    fn line(&self, c: Cmd) -> Line {
        let tri = matches!(c, Cmd::X(Ext::FallPick(_) | Ext::Sets));
        let c = if matches!(c, Cmd::X(Ext::FallPick(_))) { Cmd::X(Ext::FallPick(self.how.fall)) } else { c };
        Line { name: c.label(), key: c.key().replace('+', "-"), dim: !self.usable(c), on: self.on(c), tri, pic: c == Cmd::X(Ext::Sets) }
    }
    /// Whether a selection command has something to work on; nothing for all other commands.
    pub fn pickable(&self, c: Cmd) -> Option<bool> {
        let m = self.scene.mesh();
        let shape = m.is_some_and(|m| !m.pos.is_empty());
        let n = if self.item_mode() { 0 } else { m.map_or(0, |m| m.sel_count(self.mode)) };
        let edges = n > 0 && self.mode == Mode::Edge;
        Some(match c {
            Cmd::Invert | Cmd::Boundary => shape,
            Cmd::SelAll => shape || self.item_mode(),
            Cmd::Connected | Cmd::Grow | Cmd::Shrink | Cmd::Loop => n > 0,
            Cmd::LoopNext | Cmd::LoopPrev | Cmd::Ring => edges,
            Cmd::X(x) => match x {
                Ext::CloseLoop => n > 0,
                Ext::More | Ext::Between | Ext::Shortest => n > 1,
                Ext::CoplanarTool => shape && self.mode.comp() == Mode::Poly && !self.item_mode(),
                Ext::SetUse | Ext::SetDelete => m.is_some_and(|m| !m.sets.is_empty()),
                Ext::SetAssign | Ext::SetGroup | Ext::Sets | Ext::Lazy => true,
                Ext::InvertConnected | Ext::CondLoop | Ext::CondTool | Ext::FallPick(_) | Ext::Less | Ext::Convert | Ext::Mirrored | Ext::CoplanarEdges | Ext::Colinear | Ext::Diagonal | Ext::SharpAsk => shape,
                _ => return None,
            },
            _ => return None,
        })
    }

    pub fn select_tab(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 3.0;
        let mut go = None;
        let wide = ui.available_width();
        let split = |ui: &mut Ui| {
            let (r, _) = ui.allocate_exact_size(vec2(wide, 3.0), Sense::hover());
            ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, hex(0x5a5a5a)));
        };
        for (i, l) in blocks().into_iter().enumerate() {
            match i {
                3 => {
                    // The shortest way, once or with every added part.
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        let c = Cmd::X(Ext::Shortest);
                        if self.words(ui, &[c], (wide * 0.68).round())[0].clicked() {
                            go = Some(c);
                        }
                        let (r, t) = ui.allocate_exact_size(vec2(24.0, HIGH), Sense::click());
                        let p = ui.painter_at(r);
                        p.rect(r, 5.0, if t.hovered() { HOVER } else { BUTTON }, Stroke::new(1.0, hex(0x303030)), StrokeKind::Inside);
                        if self.how.path {
                            let c = r.center();
                            p.line(vec![c + vec2(-5.0, 0.0), c + vec2(-1.5, 4.0), c + vec2(5.0, -4.5)], Stroke::new(2.0, hex(0xf49c1c)));
                        }
                        t.widget_info(|| egui::WidgetInfo::labeled(egui::Role::CheckBox, true, "Shortest Path to Every Added Part"));
                        if t.on_hover_text("With every part added by Shift, take the shortest way to it as well").clicked() {
                            self.how.path = !self.how.path;
                        }
                    });
                }
                4 => {
                    split(ui);
                    let mut tag = self.how.tag;
                    let mut shape = self.how.shape;
                    for (n, l, v) in [("Lasso Style", &SHAPES[..], &mut shape), ("Polygon Tag Type", &TAGS[..], &mut tag)] {
                        ui.horizontal(|ui| {
                            let w = wide * 0.37;
                            ui.allocate_ui_with_layout(vec2(w, HIGH), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.set_min_width(w);
                                ui.add(egui::Label::new(RichText::new(n).size(11.5)).truncate());
                            });
                            let room = ui.available_width();
                            egui::ComboBox::from_id_salt(n).width(room).selected_text(l[*v]).show_ui(ui, |ui| {
                                l.iter().enumerate().for_each(|(i, t)| {
                                    ui.selectable_value(v, i, *t);
                                })
                            });
                        });
                    }
                    (self.how.tag, self.how.shape) = (tag, shape);
                    split(ui);
                }
                0 => {}
                _ => split(ui),
            }
            for (c, r) in l.iter().zip(self.words(ui, &l, wide)) {
                match c {
                    Cmd::X(Ext::Convert) => {
                        Popup::menu(&r).show(|ui| {
                            ui.set_min_width(150.0);
                            for m in [Mode::Vert, Mode::Edge, Mode::Poly] {
                                if ui.button(Cmd::Convert(m).label()).clicked() {
                                    go = Some(Cmd::Convert(m));
                                    ui.close();
                                }
                            }
                        });
                    }
                    Cmd::X(Ext::Sets) => {
                        Popup::menu(&r).show(|ui| {
                            ui.set_min_width(170.0);
                            let l = self.set_names();
                            if l.is_empty() {
                                ui.label("No selection sets yet");
                            }
                            for (k, n) in l.iter().enumerate() {
                                if ui.button(n).clicked() {
                                    self.recall(k);
                                    ui.close();
                                }
                            }
                        });
                    }
                    Cmd::X(Ext::FallPick(_)) => {
                        // Wide enough to be reached beside a scroll bar.
                        let small = Rect::from_min_max(r.rect.right_top() - vec2(44.0, 0.0), r.rect.max);
                        let t = ui.interact(small, r.id.with("more"), Sense::click());
                        t.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "More Falloff Selections"));
                        let now = self.how.fall;
                        let mut list = |ui: &mut Ui| {
                            ui.set_min_width(170.0);
                            for (i, n) in FALLS.iter().enumerate() {
                                if ui.selectable_label(now == i, *n).clicked() {
                                    go = Some(Cmd::X(Ext::FallPick(i)));
                                    ui.close();
                                }
                            }
                        };
                        Popup::menu(&t).show(&mut list);
                        r.context_menu(&mut list);
                        if r.clicked() {
                            go = Some(Cmd::X(Ext::FallPick(now)));
                        }
                    }
                    c if r.clicked() => go = Some(*c),
                    _ => {}
                }
            }
        }
        if let Some(c) = go {
            self.paint.brush = None;
            self.act(c);
        }
    }
    fn words(&self, ui: &mut Ui, l: &[Cmd], w: f32) -> Vec<egui::Response> {
        let lines: Vec<Line> = l.iter().map(|c| self.line(*c)).collect();
        let r = block(ui, &lines, w);
        r.into_iter().zip(l).map(|(r, c)| if c.about().is_empty() { r } else { r.on_hover_text(c.about()) }).collect()
    }
    pub fn set_names(&self) -> Vec<String> {
        self.scene.mesh().map(|m| m.sets.iter().map(|s| format!("{} ({})", s.name, ["Vertices", "Edges", "Polygons"][s.mode.min(2) as usize])).collect()).unwrap_or_default()
    }

    /// The next kind of part; an active tool is only put away.
    pub fn next_mode(&mut self, items: bool) {
        if self.sess.is_some() || self.how.way.is_some() || self.paint.brush.is_some() {
            self.paint.brush = None;
            self.drop_tool();
            return;
        }
        let to = match (items, self.item_mode()) {
            (true, false) => Mode::Item,
            (true, true) => self.how.last,
            _ => match if self.mode.comp() == self.mode && !self.item_mode() { self.mode } else { self.how.last } {
                Mode::Vert => Mode::Edge,
                Mode::Edge => Mode::Poly,
                _ => Mode::Vert,
            },
        };
        self.run(Cmd::Mode(to));
        self.say(Cmd::Mode(to).label());
    }

    pub fn run_pick(&mut self, c: Ext) {
        let name = c.label();
        match c {
            Ext::NextMode => self.next_mode(false),
            Ext::ItemMode => self.next_mode(true),
            Ext::Lazy => {
                self.how.lazy = !self.how.lazy;
                self.say(if self.how.lazy { "Lazy selection: a click takes the nearest part" } else { "Lazy selection off" });
            }
            Ext::CloseLoop => self.edit(&name, pick::close_loop),
            Ext::Shortest => self.edit(&name, |m, mode| pick::route(m, mode, true)),
            Ext::CondLoop | Ext::CondTool => {
                if self.on(Cmd::X(c)) {
                    return self.drop_tool();
                }
                if self.mode != Mode::Edge {
                    self.run(Cmd::Mode(Mode::Edge));
                }
                if c == Ext::CondLoop {
                    let rule = self.how.rule.clone();
                    self.edit(&name, |m, _| {
                        let l = pick::cond_loop(m, *m.sel_e.last().ok_or("Select an edge first")?, &rule);
                        pick::add(&mut m.sel_e, l);
                        Ok(())
                    });
                } else {
                    self.take(Way::Loop, "Click an edge: the loop through it is selected. Shift adds, Ctrl removes");
                }
            }
            Ext::CoplanarTool => {
                if self.on(Cmd::X(c)) {
                    return self.drop_tool();
                }
                if self.mode.comp() != Mode::Poly || self.item_mode() {
                    return self.warn("Switch to Polygons first (3)");
                }
                self.take(Way::Coplanar, "Click a polygon: everything in the same plane is selected. Shift adds, Ctrl removes");
            }
            Ext::FallPick(3) => {
                self.how.fall = 3;
                self.drop_tool();
                if self.item_mode() {
                    self.run(Cmd::Mode(self.how.last));
                }
                self.lasso = true;
                self.say("Draw an outline with the left button");
            }
            Ext::FallPick(k) => {
                let was = self.on(Cmd::X(c));
                self.how.fall = k;
                if was {
                    return self.drop_tool();
                }
                if self.item_mode() {
                    self.run(Cmd::Mode(self.how.last));
                }
                let Some(m) = self.scene.mesh().cloned() else { return self.warn("Add a mesh first") };
                if k == 2 && m.maps.is_empty() {
                    return self.warn("This mesh has no weight map yet; paint one in the Weights tab");
                }
                self.how.base = (m.sel_v.clone(), m.sel_e.clone(), m.sel_p.clone());
                self.remember("Select From Falloff");
                self.take(Way::Fall(k), "Set the weight and the falloff in the Properties");
                if k < 2 {
                    self.how.kept = Some(self.falloff.clone());
                    self.falloff.kind = [Fall::Linear, Fall::Radial][k];
                    self.fall_fit(1);
                }
                self.fall_pick();
            }
            Ext::Sculpt => {
                self.drop_tool();
                if self.item_mode() {
                    self.run(Cmd::Mode(self.how.last));
                }
                self.paint.brush = Some(crate::paint::Brush::Push);
                self.low = LowTab::Properties;
                self.say(c.about());
            }
            Ext::RelaxAsk => self.how.ask = Some(Ask::Relax { times: 20.0, hold: false }),
            Ext::Diagonal => self.how.ask = Some(Ask::Diagonal { flat: 0.2, max: 170.0, mat: true, part: true, set: false }),
            Ext::SharpAsk => self.how.ask = Some(Ask::Sharp { min: 89.55, max: 180.0 }),
            Ext::CoplanarEdges => self.how.ask = Some(Ask::Flat(0.002)),
            Ext::Colinear => self.how.ask = Some(Ask::Line(1e-6)),
            Ext::SetAssign => self.how.ask = Some(Ask::Assign { name: String::new(), off: false }),
            Ext::SetGroup | Ext::SetUse | Ext::SetDelete => {
                if self.set_names().is_empty() {
                    return self.warn("There are no selection sets yet");
                }
                self.how.ask = Some(match c {
                    Ext::SetGroup => Ask::Group { k: 0 },
                    Ext::SetUse => Ask::Use { k: 0, off: false },
                    _ => Ask::Delete { k: 0, all: false },
                });
            }
            // These two open a list in the tab.
            Ext::Convert | Ext::Sets => {
                self.left = crate::shelf::LeftTab::Select;
                self.say("Choose from the list in the Select tab");
            }
            _ => {}
        }
        if self.how.ask.is_some() && self.scene.mesh().is_none() {
            self.how.ask = None;
            self.warn("Add a mesh first");
        }
    }
    fn take(&mut self, w: Way, hint: &str) {
        self.drop_tool();
        self.paint.brush = None;
        self.lasso = false;
        self.how.way = Some(w);
        self.low = LowTab::Properties;
        self.say(crate::ui::key_names(hint));
    }
    /// A click in the view while a way of picking is active.
    pub fn way_click(&mut self, hit: Option<Pick>, op: Op) {
        let (rule, plane) = (self.how.rule.clone(), self.how.plane.clone());
        let (Some(way), Some(hit)) = (self.how.way, hit) else { return };
        fn put<T: PartialEq + Copy + std::hash::Hash + Eq>(l: &mut Vec<T>, new: Vec<T>, op: Op) {
            match op {
                Op::Sub => l.retain(|x| !new.contains(x)),
                Op::Add => pick::add(l, new),
                Op::Set => *l = new,
            }
        }
        // Editing leaves the way of picking in place.
        self.edit(if way == Way::Loop { "Conditional Loop" } else { "Coplanar Polygons" }, |m, _| {
            match hit {
                Pick::Edge(e) => {
                    let new = pick::cond_loop(m, e, &rule);
                    put(&mut m.sel_e, new, op);
                }
                Pick::Poly(p) => {
                    let new = pick::coplanar(m, p, &plane);
                    put(&mut m.sel_p, new, op);
                }
                _ => {}
            }
            Ok(())
        });
    }
    /// The shortest way to a part that was just added.
    pub fn link_up(&mut self) {
        if let (true, Some(id), Some(m)) = (self.how.path, self.active(), self.scene.mesh()) {
            let mut m = (**m).clone();
            if pick::route(&mut m, self.mode, false).is_ok() {
                self.scene.set_mesh(id, m);
            }
        }
    }
    /// Selects what the falloff touches strongly enough.
    pub fn fall_pick(&mut self) {
        let (Some(Way::Fall(k)), Some(id), Some(m)) = (self.how.way, self.active(), self.scene.mesh()) else { return };
        let mut m = (**m).clone();
        let all: Vec<u32> = (0..m.pos.len() as u32).collect();
        let w: Vec<f32> = match m.maps.get(self.how.map.min(m.maps.len().saturating_sub(1))) {
            Some(map) if k == 2 => all.iter().map(|v| map.val.get(*v as usize).copied().unwrap_or(0.0)).collect(),
            _ => self.falloff.weights(&m, &all, &self.last_view),
        };
        let (v, e, p) = self.how.base.clone();
        let (nv, np) = (m.pos.len() as u32, m.polys.len() as u32);
        (m.sel_v, m.sel_e, m.sel_p) = (v.into_iter().filter(|v| *v < nv).collect(), e, p.into_iter().filter(|p| *p < np).collect());
        m.prune_edges();
        pick::by_value(&mut m, self.mode, &w, self.how.weight, self.how.part, self.how.mix);
        self.scene.set_mesh(id, m);
    }
    /// Settings of the way of picking, shown like those of a tool.
    pub fn way_form(&mut self, ui: &mut Ui) {
        let Some(w) = self.how.way else { return };
        let list = |ui: &mut Ui, n: &str, l: &[&str], v: &mut usize| {
            row(ui, n, |ui, w| {
                egui::ComboBox::from_id_salt(n).width(w).selected_text(l[*v]).show_ui(ui, |ui| {
                    l.iter().enumerate().for_each(|(i, t)| {
                        ui.selectable_value(v, i, *t);
                    })
                });
            })
        };
        match w {
            Way::Loop => {
                heading(ui, "Conditional Loop");
                let r = &mut self.how.rule;
                list(ui, "Loop Method", &["Middle", "Angle"], &mut r.method);
                row(ui, "", |ui, _| crate::props::tickbox(ui, &mut r.both, "Loop Both Directions"));
                if !r.both {
                    list(ui, "Start Direction", &["A", "B"], &mut r.start);
                }
                heading(ui, "Stop At");
                row(ui, "", |ui, _| crate::props::tickbox(ui, &mut r.selected, "Stop At Selection"));
                row(ui, "", |ui, _| crate::props::tickbox(ui, &mut r.shared, "Shared Polygon"));
                row(ui, "", |ui, _| crate::props::tickbox(ui, &mut r.sharp, "Sharp Angles"));
                let mut n = r.most as f32;
                num_row(ui, "Max Loop Count", &mut n, Unit::Num, 0.0, 1e6);
                r.most = n.round() as usize;
                ui.label(RichText::new("    0 means no limit").color(hex(0x9a9a9a)).size(11.0));
            }
            Way::Coplanar => {
                heading(ui, "Coplanar Selection");
                let p = &mut self.how.plane;
                num_row(ui, "Angle", &mut p.angle, Unit::Angle, 0.0, 180.0);
                list(ui, "Use Connectivity", &["None", "Polygon", "Selection"], &mut p.connect);
                ui.add_enabled_ui(p.connect == 0, |ui| num_row(ui, "Height Range", &mut p.range, Unit::Dist, 0.0, 1e6));
            }
            Way::Fall(k) => {
                heading(ui, FALLS[k]);
                let was = (self.how.mix, self.how.weight, self.how.part, self.how.map, self.falloff.clone());
                list(ui, "Mix Mode", &["Add", "Set", "Remove"], &mut self.how.mix);
                num_row(ui, "Weight to Select", &mut self.how.weight, Unit::Pct, 0.0, 1.0);
                list(ui, "Weighting Method", &["All", "Any", "Average"], &mut self.how.part);
                if k == 2 {
                    let l: Vec<String> = self.scene.mesh().map(|m| crate::wool::plain_maps(m)).unwrap_or_default();
                    if !l.is_empty() {
                        self.how.map = self.how.map.min(l.len() - 1);
                        list(ui, "Vertex Map", &l.iter().map(|s| s.as_str()).collect::<Vec<_>>(), &mut self.how.map);
                    }
                } else {
                    self.fall_form(ui);
                }
                if was != (self.how.mix, self.how.weight, self.how.part, self.how.map, self.falloff.clone()) {
                    self.remember_once("Select From Falloff");
                    self.fall_pick();
                }
            }
        }
        ui.add_space(6.0);
    }

    /// The window that asks for the settings of a selection.
    pub fn pick_window(&mut self, ctx: &egui::Context) {
        let Some(mut ask) = self.how.ask.take() else { return };
        let names = self.set_names();
        let title = match &ask {
            Ask::Sharp { .. } => "Select Sharp Edges",
            Ask::Flat(_) => "Select Coplanar Edges",
            Ask::Line(_) => "Select Colinear Vertices",
            Ask::Diagonal { .. } => "Select Diagonal Edges",
            Ask::Assign { .. } => "Edit Selection Set",
            Ask::Use { .. } => "Use Selection Set",
            Ask::Delete { .. } => "Delete Selection Set",
            Ask::Group { .. } => "Convert Selection Set",
            Ask::Relax { .. } => "Relax Geometry",
            Ask::Form { f, .. } => f.title(),
        };
        let stored = self.scene.mesh().map(|m| m.sets.clone()).unwrap_or_default();
        let (mut open, mut done) = (true, None);
        egui::Window::new(title).anchor(Align2::CENTER_CENTER, [0.0, -60.0]).collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            let b = crate::forms::framed(ui, if matches!(ask, Ask::Form { .. }) { 340.0 } else { 290.0 }, |ui| {
            let set = |ui: &mut Ui, k: &mut usize| {
                *k = (*k).min(names.len().saturating_sub(1));
                row(ui, "Name", |ui, w| {
                    egui::ComboBox::from_id_salt("set").width(w).selected_text(names.get(*k).map_or("", |n| n)).show_ui(ui, |ui| {
                        names.iter().enumerate().for_each(|(i, n)| {
                            ui.selectable_value(k, i, n);
                        })
                    });
                });
            };
            let two = |ui: &mut Ui, a: &str, b: &str, v: &mut bool| {
                row(ui, "Mode", |ui, _| {
                    ui.selectable_value(v, false, a);
                    ui.selectable_value(v, true, b);
                })
            };
            match &mut ask {
                Ask::Sharp { min, max } => {
                    num_row(ui, "Minimum Angle", min, Unit::Angle, 0.0, 180.0);
                    num_row(ui, "Maximum Angle", max, Unit::Angle, 0.0, 180.0);
                }
                Ask::Flat(f) => {
                    num_row(ui, "Flatness", f, Unit::Pct, 0.0, 1.0);
                }
                Ask::Line(d) => {
                    num_row(ui, "Distance", d, Unit::Dist, 0.0, 1e6);
                }
                Ask::Diagonal { flat, max, mat, part, set } => {
                    num_row(ui, "Flatness", flat, Unit::Pct, 0.0, 1.0);
                    num_row(ui, "Max Angle", max, Unit::Angle, 0.0, 180.0);
                    row(ui, "", |ui, _| crate::props::tickbox(ui, mat, "Keep Material Boundary"));
                    row(ui, "", |ui, _| crate::props::tickbox(ui, part, "Keep Part Boundary"));
                    row(ui, "", |ui, _| crate::props::tickbox(ui, set, "Keep Selection Set Boundary"));
                }
                Ask::Assign { name, off } => {
                    row(ui, "Name", |ui, w| field(ui, w, |ui| ui.add_sized([w, 19.0], egui::TextEdit::singleline(name).hint_text("Name")))).request_focus();
                    two(ui, "Add", "Remove", off);
                    for s in &stored {
                        if ui.add_sized([286.0, 19.0], egui::Button::new(&s.name)).clicked() {
                            *name = s.name.clone();
                            done = Some(true);
                        }
                    }
                }
                Ask::Use { k, off } => {
                    set(ui, k);
                    two(ui, "Select", "Deselect", off);
                }
                Ask::Delete { k, all } => {
                    ui.add_enabled_ui(!*all, |ui| set(ui, k));
                    row(ui, "", |ui, _| crate::props::tickbox(ui, all, "All Sets"));
                }
                Ask::Relax { times, hold } => {
                    num_row(ui, "Iterations", times, Unit::Num, 0.0, 500.0);
                    row(ui, "", |ui, _| crate::props::tickbox(ui, hold, "Constrain"));
                }
                Ask::Form { f, p, text, col } => self.form_ui(ui, *f, p, text, col),
                Ask::Group { k } => {
                    ui.label("Puts every mesh that has this set into a new group.");
                    set(ui, k);
                }
            }
            });
            done = done.or(b);
        });
        match done {
            Some(true) => self.answer(ask),
            None if open => self.how.ask = Some(ask),
            _ => {}
        }
    }
    pub fn answer(&mut self, a: Ask) {
        let mut to = None;
        match a {
            Ask::Sharp { min, max } => {
                to = Some(Mode::Edge);
                self.edit("Select Sharp Edges", |m, _| {
                    pick::sharp_between(m, min.min(max), min.max(max));
                    Ok(())
                });
            }
            Ask::Flat(f) => {
                to = Some(Mode::Edge);
                self.edit("Select Coplanar Edges", |m, mode| {
                    // With polygons selected only the edges between those count.
                    let only = (mode.comp() == Mode::Poly && !m.sel_p.is_empty()).then(|| m.poly_flags(&m.sel_p));
                    pick::coplanar_edges(m, f, only);
                    Ok(())
                });
            }
            Ask::Line(d) => {
                to = Some(Mode::Vert);
                self.edit("Select Colinear Vertices", |m, _| {
                    pick::colinear(m, d);
                    Ok(())
                });
            }
            Ask::Diagonal { flat, max, mat, part, set } => {
                to = Some(Mode::Edge);
                self.edit("Select Diagonal Edges", |m, _| {
                    pick::diagonal(m, flat, max, [mat, part, set]);
                    Ok(())
                });
            }
            Ask::Assign { name, off } => {
                let name = name.trim().to_string();
                self.edit("Assign Selection Set", |m, mode| pick::assign(m, mode, &name, off));
            }
            Ask::Use { k, off } => self.edit("Use Selection Set", |m, _| {
                to = Some(pick::use_set(m, k, off).ok_or("This set is gone")?);
                Ok(())
            }),
            Ask::Delete { k, all } => self.edit("Delete Selection Set", |m, _| {
                let l = if all { 0..m.sets.len() } else { k..(k + 1).min(m.sets.len()) };
                l.rev().for_each(|k| pick::drop_set(m, k));
                Ok(())
            }),
            Ask::Relax { times, hold } => self.edit("Relax Geometry", |m, mode| {
                let v = m.work_verts(mode);
                for (v, q) in crate::more::relax(m, &v, times.round() as usize, false, hold) {
                    m.pos[v as usize] = q;
                }
                Ok(())
            }),
            Ask::Form { f, p, text, col } => self.do_form(f, &p, &text, col),
            Ask::Group { k } => {
                let Some(name) = self.scene.mesh().and_then(|m| m.sets.get(k)).map(|s| s.name.clone()) else { return };
                let l: Vec<u32> = self.scene.items.iter().filter(|i| i.mesh().is_some_and(|m| m.sets.iter().any(|s| s.name == name))).map(|i| i.id).collect();
                self.remember("Create Selection Set Group");
                self.drop_tool();
                let sel = self.scene.sel.clone();
                let g = self.scene.add(&name, What::Group);
                l.into_iter().for_each(|i| self.reparent(i, Some(g)));
                self.scene.sel = sel;
                self.right = RightTab::Groups;
                self.say(format!("Made the group \"{name}\""));
            }
        }
        if let Some(m) = to.filter(|m| *m != self.mode) {
            self.run(Cmd::Mode(m));
        }
    }
}
