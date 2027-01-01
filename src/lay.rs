//! What stands where in the window for each of the layouts, and the parts that only some of them
//! have: the preview with its small buttons, lists of maps, tools and counts, and the schematic.
use crate::app::*;
use crate::cmds::Ext;
use crate::deck::{FULL, LOW, combo, knob, knobs};
use crate::desk::{DARK, FAINT, LIGHT, bold, font, glyph, rim, tabs};
use crate::mesh::{E, Mode, ek};
use crate::render::Job;
use crate::scene::*;
use crate::shelf::{Live, Shelf};
use crate::tools::*;
use crate::ui::*;
use crate::view::{Look, View};
use eframe::egui::{self, Align2, Color32, CornerRadius, Popup, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, vec2};
use std::collections::HashMap;
use std::sync::atomic::Ordering::Relaxed;

/// The head of a table.
const HEAD: Color32 = hex(0x5f6c7a);
const SEAM: Color32 = hex(0x6c7680);

/// What the parts of the window that only some layouts have remember.
#[derive(Default)]
pub struct Parts {
    /// The chosen tab: above and below in the middle column, at the right, and below the preview.
    tab: [usize; 5],
    /// The preview keeps its picture while the scene changes.
    lock: bool,
    /// Which render output the preview shows; none is the finished colour.
    effect: Option<usize>,
    /// The right halves of the switches "Pipeline | Presets" and "Statistics | Info".
    half: [bool; 2],
    /// The upright tab of the Properties panel.
    pub prop: &'static str,
    open: std::collections::HashSet<&'static str>,
    /// Items on the schematic and where they lie.
    nodes: HashMap<u32, egui::Vec2>,
    shift: egui::Vec2,
}

fn fill(c: Color32, x: i8, y: i8) -> egui::Frame {
    egui::Frame::new().fill(c).inner_margin(egui::Margin::symmetric(x, y))
}
/// A dark pill with a word, as they float above a picture.
fn pill(ui: &mut Ui, r: Rect, text: &str, name: &str) -> Response {
    let resp = ui.interact(r, ui.scope_id().with(("pill", name)), Sense::click());
    let p = ui.painter().clone();
    p.rect(r, 7.0, if resp.hovered() { hex(0x3c3c3c) } else { Color32::from_black_alpha(190) }, Stroke::new(1.0, hex(0x3a3a3a)), StrokeKind::Inside);
    let mut t = text.to_string();
    while t.chars().count() > 4 && p.layout_no_wrap(t.clone(), font(11.0), TEXT).size().x > r.width() - 8.0 {
        t = format!("{}...", t.trim_end_matches("...").chars().take(t.trim_end_matches("...").chars().count() - 1).collect::<String>());
    }
    p.text(r.center(), Align2::CENTER_CENTER, t, font(11.0), hex(0xc4c4c4));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    resp
}
/// Two halves of one button; true for the right one.
fn halves(ui: &mut Ui, l: [&str; 2], right: &mut bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(r, 4.0, BUTTON);
    for (i, n) in l.into_iter().enumerate() {
        let b = Rect::from_min_size(r.min + vec2(r.width() * 0.5 * i as f32, 0.0), vec2(r.width() * 0.5, r.height()));
        let resp = ui.interact(b, ui.scope_id().with(("half", n)), Sense::click());
        let on = *right == (i == 1);
        if on {
            p.rect_filled(b, 4.0, hex(0xf49c1c));
        }
        p.text(b.left_center() + vec2(5.0, 0.0), Align2::LEFT_CENTER, n, font(11.5), if on { Color32::BLACK } else { hex(0xd0d0d0) });
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, n));
        if resp.clicked() {
            *right = i == 1;
        }
    }
    p.rect_stroke(r, 4.0, Stroke::new(1.0, hex(0x303030)), StrokeKind::Inside);
}
/// A table with a head; `cols` are the names and the places of the columns from the left (below zero: from the right).
fn table(ui: &mut Ui, id: &str, h: f32, cols: &[(&str, f32)], rows: impl FnOnce(&mut Ui)) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h.max(40.0)), Sense::hover());
    let p = ui.painter_at(r.expand(1.0));
    p.rect_filled(r, 4.0, FIELD);
    let head = Rect::from_min_size(r.min, vec2(r.width(), 18.0));
    p.rect_filled(head, CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, HEAD);
    let body = Rect::from_min_max(Pos2::new(r.left() + 1.0, head.bottom()), r.max - vec2(1.0, 1.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(body).id_salt(id), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().id_salt(id).auto_shrink([false; 2]).show(ui, rows);
    });
    for (i, (n, x)) in cols.iter().enumerate() {
        let x = if *x < 0.0 { r.right() + x } else { r.left() + x };
        if i > 0 {
            p.vline(x, r.y_range(), Stroke::new(1.0, SEAM));
        }
        p.text(Pos2::new(x + 7.0, head.center().y), Align2::LEFT_CENTER, n, font(11.5), hex(0xd4dae0));
    }
    p.rect_stroke(r, 4.0, Stroke::new(1.0, hex(0x303030)), StrokeKind::Inside);
}
/// The small triangle that folds a group of a list.
fn triangle(ui: &Ui, c: Pos2, open: bool) {
    let l = if open { [vec2(-4.0, -2.5), vec2(4.0, -2.5), vec2(0.0, 3.5)] } else { [vec2(-3.0, -4.0), vec2(4.0, 0.0), vec2(-3.0, 4.0)] };
    ui.painter().add(Shape::convex_polygon(l.map(|d| c + d).to_vec(), hex(0x484e54), Stroke::NONE));
}

impl App {
    /// Everything below the shelf tabs.
    pub fn page(&mut self, ui: &mut Ui) {
        match self.shelf {
            _ if self.desk.wide => {
                egui::Panel::bottom("info").exact_size(27.0).frame(fill(WINDOW, 0, 0)).show(ui, |ui| self.status(ui));
                egui::CentralPanel::no_frame().show(ui, |ui| self.middle(ui));
            }
            Shelf::Animate => {
                egui::Panel::bottom("info").exact_size(28.0).frame(fill(WINDOW, 0, 0)).show(ui, |ui| self.status(ui));
                egui::Panel::bottom("full time").exact_size(FULL).show_separator_line(false).frame(fill(WINDOW, 0, 0)).show(ui, |ui| self.deck_full(ui));
                if self.desk.deck.side {
                    self.lists_side(ui);
                }
                self.graph_panel(ui);
                egui::CentralPanel::no_frame().show(ui, |ui| self.middle(ui));
            }
            Shelf::Vr => {
                egui::CentralPanel::no_frame().show(ui, |ui| self.middle(ui));
            }
            Shelf::Render => {
                self.bar_panel(ui);
                self.render_page(ui)
            }
            s => {
                self.bar_panel(ui);
                if !s.boxless() {
                    let wide = ui.available_width();
                    egui::Panel::left("tools").resizable(true).default_size((wide * 0.1255).clamp(232.0, 260.0)).size_range(200.0..=420.0).frame(fill(WINDOW, 0, 0)).show(ui, |ui| self.tool_side(ui));
                }
                // Here the time runs below the lists as well.
                let below = matches!(s, Shelf::Setup | Shelf::Scripting);
                if !below {
                    self.lists_side(ui);
                }
                egui::Panel::bottom("info").exact_size(27.0).frame(fill(WINDOW, 0, 0)).show(ui, |ui| self.status(ui));
                if self.has_time() {
                    egui::Panel::bottom("time").exact_size(LOW).show_separator_line(false).frame(fill(WINDOW, 0, 0)).show(ui, |ui| self.deck(ui));
                }
                if below {
                    self.lists_side(ui);
                }
                self.graph_panel(ui);
                match s {
                    Shelf::Setup => {
                        let h = ui.available_height();
                        egui::Panel::bottom("schematic").resizable(true).default_size(h * 0.42).size_range(60.0..=(h - 120.0).max(61.0)).frame(fill(WINDOW, 0, 0)).show(ui, |ui| self.schematic(ui));
                    }
                    Shelf::Paint => {
                        egui::Panel::bottom("brushes").resizable(true).default_size(222.0).size_range(60.0..=420.0).frame(fill(WINDOW, 0, 0)).show(ui, |ui| self.brush_shelf(ui));
                    }
                    Shelf::Scripting => {
                        let w = ui.available_width();
                        egui::Panel::right("script").resizable(true).default_size(w * 0.5).size_range(180.0..=(w - 180.0).max(181.0)).frame(fill(WINDOW, 6, 6)).show(ui, |ui| self.script_view(ui));
                        let h = ui.available_height();
                        egui::Panel::bottom("events").resizable(true).default_size(h * 0.45).size_range(60.0..=(h - 120.0).max(61.0)).frame(fill(WINDOW, 6, 6)).show(ui, |ui| self.event_log(ui));
                    }
                    _ => {}
                }
                egui::CentralPanel::no_frame().show(ui, |ui| self.middle(ui));
            }
        }
    }
    fn bar_panel(&mut self, ui: &mut Ui) {
        if !self.bare() {
            egui::Panel::top("modes").exact_size(32.0).frame(fill(WINDOW, 5, 3)).show(ui, |ui| {
                rim(ui, ui.max_rect().expand2(vec2(5.0, 3.0)));
                self.tool_bar(ui)
            });
        }
    }
    fn graph_panel(&mut self, ui: &mut Ui) {
        if self.desk.deck.graph {
            let h = ui.available_height();
            egui::Panel::bottom("graph").resizable(true).default_size(190.0).size_range(80.0..=(h - 120.0).max(81.0)).frame(fill(WINDOW, 6, 6)).show(ui, |ui| self.graph(ui));
        }
    }
    fn lists_side(&mut self, ui: &mut Ui) {
        let wide = ui.ctx().content_rect().width();
        egui::Panel::right("lists").resizable(true).default_size((wide * 0.2756).clamp(300.0, 560.0)).size_range(240.0..=760.0).frame(fill(WINDOW, 0, 0)).show(ui, |ui| self.right_side(ui));
    }
    /// The row of toolboxes, the side tabs and the tools of the open one.
    pub fn tool_side(&mut self, ui: &mut Ui) {
        egui::Panel::top("kits").exact_size(33.0).frame(fill(WINDOW, 5, 4)).show(ui, |ui| {
            rim(ui, ui.max_rect().expand2(vec2(5.0, 4.0)));
            self.kits(ui)
        });
        rim(ui, ui.available_rect_before_wrap());
        // A toolbox with a single tab shows none.
        if self.kit.tabs().len() > 1 {
            egui::Panel::right("strip").resizable(false).show_separator_line(false).exact_size(22.0).frame(fill(WINDOW, 2, 5)).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("strip").auto_shrink([false; 2]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| self.strip(ui));
            });
        }
        egui::CentralPanel::no_frame().frame(fill(Color32::TRANSPARENT, 5, 1)).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false; 2]).id_salt("left").show(ui, |ui| self.toolbox(ui));
        });
    }

    // ------------------------------------------------------------ the Render layout
    fn render_page(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        egui::Panel::right("render right").resizable(true).default_size((w * 0.166).clamp(270.0, 420.0)).size_range(220.0..=520.0).frame(fill(WINDOW, 0, 0)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::Panel::bottom("render line").exact_size(36.0).show_separator_line(false).frame(egui::Frame::NONE).show(ui, |ui| self.command_line(ui));
            egui::Panel::top("passes").exact_size(112.0).show_separator_line(false).frame(fill(WINDOW, 0, 0)).show(ui, |ui| self.passes(ui));
            self.tabbed(ui, 2, &[(Pane::Properties, "Properties"), (Pane::Groups, "Groups")]);
        });
        egui::Panel::right("render lists").resizable(true).default_size((w * 0.183).clamp(260.0, 460.0)).size_range(200.0..=560.0).frame(fill(WINDOW, 0, 0)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let h = ui.available_height();
            egui::Panel::top("render items").resizable(true).default_size(h * 0.47).size_range(80.0..=(h - 80.0).max(81.0)).frame(egui::Frame::NONE).show(ui, |ui| {
                self.tabbed(ui, 0, &[(Pane::Items, "Items"), (Pane::Images, "Images"), (Pane::Maps, "Vertex Map List")])
            });
            self.tabbed(ui, 1, &[(Pane::Shading, "Shading"), (Pane::Channels, "Channels"), (Pane::Stats, "Info & Statistics")]);
        });
        egui::Panel::bottom("time").exact_size(LOW).show_separator_line(false).frame(fill(WINDOW, 0, 0)).show(ui, |ui| self.deck(ui));
        self.graph_panel(ui);
        let h = ui.available_height();
        egui::Panel::bottom("camera part").resizable(true).default_size(h * 0.47).size_range(60.0..=(h - 100.0).max(61.0)).frame(fill(WINDOW, 0, 0)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let names = ["Camera", "UV Texture View", "Preset Browser", "Gradient Editor", "Schematic"];
            let now = self.desk.parts.tab[3];
            let l: Vec<(&str, bool)> = names.iter().enumerate().map(|(i, n)| (*n, i == now)).collect();
            let band = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 24.0));
            let (hit, _, more) = tabs(ui, &l, false);
            Popup::menu(&more).show(|ui| self.window_menu(ui));
            if let Some(t) = hit {
                self.desk.parts.tab[3] = t;
            }
            // This layout has no line for messages of its own.
            if !self.note.0.is_empty() {
                let p = ui.painter_at(Rect::from_min_max(Pos2::new(band.left() + 470.0, band.top()), band.max));
                p.text(band.right_center() - vec2(44.0, 0.0), Align2::RIGHT_CENTER, &self.note.0, font(11.5), if self.note.1 { hex(0xffb060) } else { TEXT });
            }
            match now {
                0 => {
                    let r = ui.available_rect_before_wrap();
                    self.viewport(ui, r, CAMERA);
                    ui.allocate_rect(r, Sense::hover());
                }
                1 => self.flat_view(ui),
                2 => self.preset_browser(ui),
                3 => self.gradient_editor(ui),
                _ => self.schematic(ui),
            }
        });
        egui::CentralPanel::no_frame().show(ui, |ui| self.live_view(ui));
    }
    /// Tabs over one of the lists.
    fn tabbed(&mut self, ui: &mut Ui, slot: usize, l: &[(Pane, &str)]) {
        let now = self.desk.parts.tab[slot].min(l.len() - 1);
        let names: Vec<(&str, bool)> = l.iter().enumerate().map(|(i, n)| (n.1, i == now)).collect();
        let (hit, _, more) = tabs(ui, &names, false);
        Popup::menu(&more).show(|ui| {
            for c in [Cmd::NewMesh, Cmd::NewGroup, Cmd::NewSun, Cmd::NewLamp, Cmd::X(Ext::NewCamera)] {
                if ui.button(c.label()).clicked() {
                    self.as_items(c);
                    ui.close();
                }
            }
        });
        if let Some(t) = hit {
            self.desk.parts.tab[slot] = t;
        }
        egui::Frame::new().inner_margin(egui::Margin { left: 5, right: 5, top: 3, bottom: 5 }).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            self.pane(ui, l[now].0)
        });
    }
    /// Brings a list up in the Render layout, where the lists stand in other places.
    pub fn bring_pane(&mut self, p: Pane) {
        let t = &mut self.desk.parts.tab;
        match p {
            Pane::Items => t[0] = 0,
            Pane::Images => t[0] = 1,
            Pane::Maps => t[0] = 2,
            Pane::Shading => t[1] = 0,
            Pane::Channels => t[1] = 1,
            Pane::Stats | Pane::Lists => t[1] = 2,
            Pane::Properties => t[2] = 0,
            Pane::Groups => t[2] = 1,
        }
        match p {
            Pane::Items => self.right = RightTab::Items,
            Pane::Images => self.right = RightTab::Images,
            Pane::Shading => self.right = RightTab::Shading,
            Pane::Groups => self.right = RightTab::Groups,
            Pane::Channels => self.low = LowTab::Channels,
            Pane::Properties => self.low = LowTab::Properties,
            _ => self.low = LowTab::Lists,
        }
    }
    /// Is the shader tree on screen?
    pub fn tree_shown(&self) -> bool {
        self.desk.deck.open[3] || if self.shelf == Shelf::Render { self.desk.parts.tab[1] == 0 } else { self.right == RightTab::Shading }
    }
    /// The form of one of the lists, for a tab or a window of its own.
    pub fn pane(&mut self, ui: &mut Ui, p: Pane) {
        match p {
            Pane::Items => self.item_list(ui),
            Pane::Shading => self.shader_tree(ui),
            Pane::Groups => self.group_list(ui),
            Pane::Images => self.image_list(ui),
            Pane::Maps => {
                let h = ui.available_height();
                self.map_list(ui, h)
            }
            Pane::Channels => self.channels(ui),
            Pane::Stats => {
                halves(ui, ["Statistics", "Info"], &mut self.desk.parts.half[1]);
                let h = ui.available_height();
                if self.desk.parts.half[1] { self.info(ui, h) } else { self.counts(ui, h) }
            }
            Pane::Lists => self.three_lists(ui),
            Pane::Properties => self.prop_pane(ui),
        }
    }
    /// Pass groups, keys for passes, render region and camera.
    fn passes(&mut self, ui: &mut Ui) {
        let all = ui.max_rect();
        let p = ui.painter().clone();
        let w = all.width();
        let at = |a: f32, b: f32, y: f32| Rect::from_min_max(Pos2::new(all.left() + a, all.top() + y), Pos2::new(all.left() + b, all.top() + y + 19.0));
        let mid = w * 0.355;
        for (k, (name, can)) in [("Pass Groups", false), ("Passes", false)].into_iter().enumerate() {
            let y = 5.0 + 21.0 * k as f32;
            p.text(Pos2::new(all.left() + mid - 5.0, all.top() + y + 9.5), Align2::RIGHT_CENTER, name, font(11.5), hex(0x9a9a9a));
            combo(ui, at(mid, mid + (w - mid) * 0.62, y), name, "(none)", can);
            knobs(ui, at(mid + (w - mid) * 0.62 - 1.0, w - 4.0, y), &[knob(if k == 0 { "New Pass Group" } else { "New Pass" }, "").text("New").can(can)], false);
        }
        let y = 54.0;
        let at2 = |a: f32, b: f32, y: f32| Rect::from_min_max(Pos2::new(all.left() + 4.0 + a * (w - 8.0), all.top() + y), Pos2::new(all.left() + 4.0 + b * (w - 8.0), all.top() + y + 24.0));
        p.hline(all.x_range(), all.top() + y - 5.0, Stroke::new(1.0, DARK));
        p.hline(all.x_range(), all.top() + y - 4.0, Stroke::new(1.0, LIGHT));
        knobs(ui, at2(0.0, 0.27, y), &[knob("Auto Add", "*autoadd").text("Auto Add").can(false)], false);
        knobs(ui, at2(0.285, 0.435, y), &[knob("Add Channels to the Pass", "*setkey").can(false), knob("Take Channels Out of the Pass", "*setkey").can(false)], false);
        let r = knobs(ui, at2(0.45, 1.0, y), &[knob("Apply Changes", "*drop").text("Apply"), knob("Discard Changes", "*ex").text("Discard")], false);
        for (r, n) in r.iter().zip(["Apply Changes", "Discard Changes"]) {
            if r.clicked() {
                self.deck_do(n);
            }
        }
        let y = 87.0;
        p.hline(all.x_range(), all.top() + y - 5.0, Stroke::new(1.0, DARK));
        p.hline(all.x_range(), all.top() + y - 4.0, Stroke::new(1.0, LIGHT));
        let low = |a, b| at2(a, b, y).with_max_y(all.top() + y + 20.0);
        knobs(ui, low(0.0, 0.52), &[knob("Render Region", "").text("Render Region").can(false), knob("Set Region", "").text("Set").can(false)], false);
        let now = self.scene.main_cam().and_then(|c| self.scene.get(c)).map(|c| c.name.clone());
        let r = combo(ui, low(0.535, 1.0), "Render Camera", now.as_deref().unwrap_or("(none)"), now.is_some());
        self.camera_menu(&r);
        ui.allocate_rect(all, Sense::hover());
    }
    fn camera_menu(&mut self, r: &Response) {
        Popup::menu(r).show(|ui| {
            ui.set_min_width(130.0);
            let now = self.scene.main_cam();
            let l: Vec<(u32, String)> = self.scene.items.iter().filter(|i| matches!(i.what, What::Camera(_))).map(|i| (i.id, i.name.clone())).collect();
            for (id, n) in l {
                if ui.selectable_label(now == Some(id), n).clicked() {
                    self.remember("Render Camera");
                    self.scene.cam = Some(id);
                    ui.close();
                }
            }
            if ui.button(Cmd::X(Ext::NewCamera).label()).clicked() {
                self.run(Cmd::X(Ext::NewCamera));
                ui.close();
            }
        });
    }

    // ------------------------------------------------------------ the preview
    pub fn live_view(&mut self, ui: &mut Ui) {
        let all = ui.available_rect_before_wrap();
        ui.allocate_rect(all, Sense::hover());
        if all.width() < 40.0 || all.height() < 40.0 {
            return;
        }
        let p = ui.painter_at(all);
        p.rect_filled(all, 0.0, Color32::BLACK);
        if !self.live_on
            && let Some(l) = &self.live
        {
            l.job.stop();
        }
        let set = self.scene.render.clone();
        let pic = vec2(set.w.max(1) as f32, set.h.max(1) as f32);
        let k = (all.width() / pic.x).min((all.height() - 4.0) / pic.y);
        let (w, h) = ((pic.x * k.min(1.0)).max(16.0) as u32, (pic.y * k.min(1.0)).max(16.0) as u32);
        // A quiet moment is awaited while something is being dragged or a window changes size.
        let key = self.look_key() ^ ((w / 8) as u64) << 40 ^ ((h / 8) as u64) << 52;
        let held = self.desk.parts.lock && self.live.is_some();
        if self.live_on && !held && self.live.as_ref().is_none_or(|l| l.key != key) {
            let mut s = self.scene.clone();
            (s.render.w, s.render.h) = (w, h);
            let ctx = self.ctx.clone();
            let old = self.live.take().and_then(|l| l.tex);
            self.live = Job::start(&s, self.eye(), move || ctx.request_repaint()).ok().map(|job| Live { key, job, tex: old.map(|t| (0, t.1)), secs: None });
        }
        let mut state = ("Paused", String::new(), 0.0, 0);
        let mut outs = vec![];
        if let Some(l) = &mut self.live {
            let s = &l.job.shared;
            let done = s.done.load(Relaxed);
            outs = s.outs.iter().map(|o| o.0.clone()).collect();
            let which = self.desk.parts.effect.filter(|o| *o < s.outs.len()).unwrap_or(l.job.main());
            if done > 0 && l.tex.as_ref().is_none_or(|t| t.0 != done) {
                let img = egui::ColorImage::from_rgba_unmultiplied([s.w, s.h], &l.job.picture(which));
                match &mut l.tex {
                    Some(t) => {
                        t.1.set(img, Default::default());
                        t.0 = done;
                    }
                    None => l.tex = Some((done, ui.ctx().load_texture("live", img, Default::default()))),
                }
            }
            if let Some(t) = &l.tex {
                let r = Rect::from_center_size(Pos2::new(all.center().x, all.center().y - 2.0), pic * k);
                p.image(t.1.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
            if self.live_on {
                let end = done >= s.total;
                state = (if end { "Finished" } else { "Running" }, if end { "Finished".into() } else { format!("{done} / {}", s.total) }, done as f32 / s.total.max(1) as f32, l.took(end));
            }
        }
        if !self.live_on {
            // The large triangle starts it.
            let c = all.center();
            let s = (all.height() * 0.12).clamp(16.0, 46.0);
            let r = ui.interact(all, ui.scope_id().with("start"), Sense::click());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Start Preview"));
            p.add(Shape::convex_polygon(vec![c + vec2(-s * 0.8, -s), c + vec2(s, 0.0), c + vec2(-s * 0.8, s)], if r.hovered() { hex(0xe8e8e8) } else { hex(0xc0c0c0) }, Stroke::new(1.5, hex(0x707070))));
            if r.clicked() {
                self.live_on = true;
            }
        }
        // ---- what it says at the bottom
        let y = all.bottom() - 4.0;
        p.rect_filled(Rect::from_min_max(Pos2::new(all.left(), y), all.max), 0.0, hex(0x282828));
        if state.2 > 0.0 {
            p.rect_filled(Rect::from_min_size(Pos2::new(all.left(), y + 1.0), vec2(all.width() * state.2, 2.0)), 0.0, hex(0xd7801a));
        }
        p.text(Pos2::new(all.left() + 4.0, y - 2.0), Align2::LEFT_BOTTOM, state.1, font(11.0), hex(0x9a9a9a));
        if state.3 > 0 || state.0 == "Finished" {
            p.text(Pos2::new(all.right() - 4.0, y - 2.0), Align2::RIGHT_BOTTOM, format!("{:02}:{:02}:{:02}", state.3 / 3600, state.3 / 60 % 60, state.3 % 60), font(11.0), hex(0x9a9a9a));
        }
        // ---- the pills
        p.circle_filled(all.left_top() + vec2(9.0, 12.0), 2.6, if self.live_on { hex(0xb07830) } else { hex(0x303030) });
        let at = |x: f32, w: f32, row: f32| Rect::from_min_size(all.min + vec2(x, 3.0 + 20.0 * row), vec2(w, 17.0));
        let r = pill(ui, at(17.0, 50.0, 0.0), "Options", "Preview Options");
        Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_min_width(170.0);
            crate::props::tickbox(ui, &mut self.live_on, "Follow the scene");
            crate::props::tickbox(ui, &mut self.desk.parts.lock, "Keep This Picture");
            ui.separator();
            for c in [Cmd::Render, Cmd::X(Ext::RenderView)] {
                if ui.button(c.label()).clicked() {
                    self.run(c);
                    ui.close();
                }
            }
        });
        let now = self.desk.parts.effect.and_then(|e| outs.get(e)).cloned().unwrap_or(if self.live_on { "Final Color Output".into() } else { "(Shading)".into() });
        let r = pill(ui, at(69.0, 84.0, 0.0), &format!("Effect: {now}"), "Preview Effect");
        Popup::menu(&r).show(|ui| {
            ui.set_min_width(150.0);
            if outs.is_empty() {
                ui.label("Start the preview first");
            }
            for (i, o) in outs.iter().enumerate().rev() {
                if ui.selectable_label(self.desk.parts.effect == Some(i), o).clicked() {
                    self.desk.parts.effect = Some(i);
                    if let Some(t) = self.live.as_mut().and_then(|l| l.tex.as_mut()) {
                        t.0 = 0;
                    }
                    ui.close();
                }
            }
        });
        if pill(ui, at(155.0, 90.0, 0.0), state.0, "Preview State").on_hover_text(if self.live_on { "Click to pause" } else { "Click to start" }).clicked() {
            self.live_on = !self.live_on;
        }
        let r = pill(ui, at(248.0, 18.0, 0.0), "", "Keep Picture");
        glyph(&p, r.rect.center(), if self.desk.parts.lock { "lock" } else { "unlock" }, if self.desk.parts.lock { hex(0xf0a030) } else { hex(0xc4c4c4) }, 0.75);
        if r.on_hover_text("The picture stays as it is while the scene changes").clicked() {
            self.desk.parts.lock = !self.desk.parts.lock;
        }
        pill(ui, at(269.0, 78.0, 0.0), "LUT: sRGB", "Screen Curve").on_hover_text("Pictures are shown with the sRGB curve of usual screens");
        let cam = self.scene.main_cam().is_some();
        let r = pill(ui, at(17.0, 134.0, 1.0), if cam { "(Render Camera)" } else { "(View)" }, "Preview Camera");
        self.camera_menu(&r);
        pill(ui, at(155.0, 90.0, 1.0), "Shading: Full", "Preview Shading").on_hover_text("Everything is worked out as in a finished picture");
        if all.width() > 420.0 {
            let b = Rect::from_center_size(Pos2::new(all.right() - 20.0, all.top() + 12.0), vec2(18.0, 18.0));
            let r = ui.interact(b, ui.scope_id().with("whole"), Sense::click());
            glyph(&p, b.center(), "grow", if r.hovered() { Color32::WHITE } else { hex(0xc8c8c8) }, 0.85);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Full Picture"));
            if r.on_hover_text("Make the finished picture in full size (F9)").clicked() {
                self.run(Cmd::Render);
            }
        }
    }

    // ------------------------------------------------------------ maps, pipeline, counts
    fn fold(&mut self, ui: &mut Ui, n: &mut usize, name: &'static str) -> (Rect, bool) {
        let (r, resp) = list_row(ui, *n, false);
        *n += 1;
        let mut open = self.desk.parts.open.contains(name);
        if resp.clicked() {
            open = !open;
            if open { self.desk.parts.open.insert(name) } else { self.desk.parts.open.remove(name) };
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        (r, open)
    }
    /// The maps of the mesh by their kind.
    fn map_list(&mut self, ui: &mut Ui, h: f32) {
        let m = self.scene.mesh().cloned();
        let mut pick = None;
        let col = ui.available_width() * 0.68;
        table(ui, "maps", h, &[("    Name", 0.0), ("Type", col)], |ui| {
            let mut n = 0;
            for kind in ["Weight Maps", "UV Maps", "Morph Maps", "Particle Maps", "Other Maps"] {
                let (r, open) = self.fold(ui, &mut n, kind);
                let p = ui.painter();
                triangle(ui, r.left_center() + vec2(9.0, 0.0), open);
                p.text(r.left_center() + vec2(24.0, 0.0), Align2::LEFT_CENTER, kind, font(11.5), Color32::BLACK);
                if !open {
                    continue;
                }
                let l: Vec<String> = match (kind, &m) {
                    ("Weight Maps", Some(m)) => crate::wool::plain_maps(m),
                    ("UV Maps", Some(m)) if m.has_uv() => vec!["Texture".into()],
                    _ => vec![],
                };
                for name in l {
                    let on = kind == "Weight Maps" && self.paint.map == name;
                    let (r, resp) = list_row(ui, n, on);
                    n += 1;
                    let p = ui.painter();
                    let c = if on { ACCENT } else { Color32::BLACK };
                    let shown = name.strip_prefix(crate::anim::BONE).and_then(|j| j.parse().ok()).and_then(|j: u32| self.scene.get(j)).map(|i| format!("Joint: {}", i.name)).unwrap_or(name.clone());
                    p.text(r.left_center() + vec2(36.0, 0.0), Align2::LEFT_CENTER, shown, font(11.5), c);
                    p.text(Pos2::new(r.left() + col + 6.0, r.center().y), Align2::LEFT_CENTER, if kind == "UV Maps" { "UV" } else { "Weight" }, font(11.5), c);
                    if resp.on_hover_text("Click to choose this map").clicked() && kind == "Weight Maps" {
                        pick = Some(name);
                    }
                }
            }
        });
        if let Some(n) = pick {
            self.paint.map = n;
        }
    }
    /// The maps, the tools at work, and how many parts there are of each kind.
    fn three_lists(&mut self, ui: &mut Ui) {
        let h = ui.available_height();
        let one = ((h - 64.0) / 3.1).max(70.0);
        self.map_list(ui, one * 1.05);
        ui.add_space(4.0);
        halves(ui, ["Pipeline", "Presets"], &mut self.desk.parts.half[0]);
        if self.desk.parts.half[0] { self.preset_list(ui, one) } else { self.pipeline(ui, one) }
        ui.add_space(4.0);
        halves(ui, ["Statistics", "Info"], &mut self.desk.parts.half[1]);
        let rest = ui.available_height().max(70.0);
        if self.desk.parts.half[1] { self.info(ui, rest) } else { self.counts(ui, rest) }
    }
    /// The active tool and everything that steers it.
    fn pipeline(&mut self, ui: &mut Ui, h: f32) {
        let w = ui.available_width();
        let mut l: Vec<(String, String, u8)> = vec![];
        if let Some(s) = &self.sess {
            l.push((s.kind.label().into(), s.name.unwrap_or("").into(), 0));
        } else if let Some(b) = self.paint.brush {
            l.push((b.label().into(), "".into(), 4));
        }
        if self.act != Act::Auto {
            l.push((format!("Action Center: {}", self.act.label()), "".into(), 1));
        }
        if self.falloff.kind != Fall::None {
            l.push((format!("{} Falloff", self.falloff.kind.label()), "".into(), 2));
        }
        if self.snap {
            l.push(("Snapping".into(), "".into(), 3));
        }
        let mut out = None;
        table(ui, "pipe", h, &[("E", 0.0), ("V", 20.0), ("A", 36.0), ("Tool", 52.0), ("Preset", w * 0.76)], |ui| {
            for (n, (t, preset, k)) in l.iter().enumerate() {
                let (r, resp) = list_row(ui, n, false);
                let p = ui.painter();
                for x in [9.0, 27.0, 43.0] {
                    glyph(p, r.left_center() + vec2(x, 0.0), "tick", Color32::BLACK, 0.7);
                }
                p.text(r.left_center() + vec2(59.0, 0.0), Align2::LEFT_CENTER, t, font(11.5), Color32::BLACK);
                p.text(Pos2::new(r.left() + w * 0.76 + 7.0, r.center().y), Align2::LEFT_CENTER, preset, font(11.5), Color32::BLACK);
                if resp.on_hover_text("Click to switch this off").clicked() {
                    out = Some(*k);
                }
            }
        });
        match out {
            Some(0) => self.run(Cmd::Drop),
            Some(1) => self.act = Act::Auto,
            Some(2) => self.falloff.kind = Fall::None,
            Some(3) => self.snap = false,
            Some(4) => self.paint.brush = None,
            _ => {}
        }
    }
    fn preset_list(&mut self, ui: &mut Ui, h: f32) {
        let mut go = None;
        table(ui, "presets", h, &[("Tool Presets", 0.0)], |ui| {
            for (i, t) in crate::extra::PRESETS.iter().enumerate() {
                let c = Cmd::Preset(i);
                let (r, resp) = list_row(ui, i, self.on(c));
                ui.painter().text(r.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, t.name, font(11.5), if self.on(c) { ACCENT } else { Color32::BLACK });
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t.name));
                if resp.on_hover_text(c.about()).clicked() {
                    go = Some(c);
                }
            }
        });
        if let Some(c) = go {
            self.press(c);
        }
    }
    /// How many parts of each kind there are; plus picks them, minus lets go of them.
    fn counts(&mut self, ui: &mut Ui, h: f32) {
        let m = self.scene.mesh().cloned().unwrap_or_default();
        let w = ui.available_width();
        let mut act: Option<(bool, Mode, Vec<u32>, Vec<E>, Vec<u32>)> = None;
        table(ui, "counts", h, &[(" +", 0.0), (" -", 20.0), ("    Name", 40.0), ("Num", -76.0), ("Sel", -38.0)], |ui| {
            let mut n = 0;
            let line = |ui: &mut Ui, r: Rect, name: &str, deep: bool, count: usize, sel: usize| -> Option<bool> {
                let p = ui.painter();
                let c = Color32::BLACK;
                let mut hit = None;
                for (k, s) in ["+", "-"].into_iter().enumerate() {
                    let b = Rect::from_min_size(r.min + vec2(20.0 * k as f32, 0.0), vec2(20.0, r.height()));
                    p.text(b.center(), Align2::CENTER_CENTER, s, font(12.0), c);
                    let b = ui.interact(b, ui.scope_id().with(("pm", r.top() as i32, k)), Sense::click());
                    b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{s} {name}")));
                    if b.clicked() {
                        hit = Some(k == 0);
                    }
                }
                p.text(r.left_center() + vec2(if deep { 76.0 } else { 64.0 }, 0.0), Align2::LEFT_CENTER, name, font(11.5), c);
                p.text(Pos2::new(w + r.left() - 72.0, r.center().y), Align2::LEFT_CENTER, count, font(11.5), c);
                p.text(Pos2::new(w + r.left() - 34.0, r.center().y), Align2::LEFT_CENTER, if sel > 0 { sel.to_string() } else { "...".into() }, font(11.5), c);
                hit
            };
            // ---- vertices
            let all: Vec<u32> = (0..m.pos.len() as u32).collect();
            let (r, open) = self.fold(ui, &mut n, "Vertices");
            triangle(ui, r.left_center() + vec2(50.0, 0.0), open);
            if let Some(a) = line(ui, r, "Vertices", false, all.len(), m.sel_v.len()) {
                act = Some((a, Mode::Vert, all, vec![], vec![]));
            }
            if open {
                let t = m.topo();
                let used = m.used();
                let sel = m.vert_flags(&m.sel_v);
                let kinds: [(&str, &dyn Fn(usize) -> bool); 4] = [("Without polygon", &|v| !used[v]), ("3 edges", &|v| t.vverts[v].len() == 3), ("4 edges", &|v| t.vverts[v].len() == 4), ("More than 4 edges", &|v| t.vverts[v].len() > 4)];
                for (name, test) in kinds {
                    let l: Vec<u32> = (0..m.pos.len()).filter(|v| test(*v)).map(|v| v as u32).collect();
                    let (r, _) = list_row(ui, n, false);
                    n += 1;
                    if let Some(a) = line(ui, r, name, true, l.len(), l.iter().filter(|v| sel[**v as usize]).count()) {
                        act = Some((a, Mode::Vert, l, vec![], vec![]));
                    }
                }
            }
            // ---- edges
            let mut count: HashMap<E, u32> = HashMap::new();
            for q in &m.polys {
                for i in 0..q.v.len() {
                    *count.entry(ek(q.v[i], q.v[(i + 1) % q.v.len()])).or_default() += 1;
                }
            }
            let mut all: Vec<E> = count.keys().copied().collect();
            all.sort_unstable();
            let (r, open) = self.fold(ui, &mut n, "Edges");
            triangle(ui, r.left_center() + vec2(50.0, 0.0), open);
            if let Some(a) = line(ui, r, "Edges", false, all.len(), m.sel_e.len()) {
                act = Some((a, Mode::Edge, vec![], all.clone(), vec![]));
            }
            if open {
                for (name, test) in [("1 polygon", 1), ("2 polygons", 2), ("3 polygons or more", 3)] {
                    let l: Vec<E> = all.iter().copied().filter(|e| count[e].min(3) == test).collect();
                    let (r, _) = list_row(ui, n, false);
                    n += 1;
                    if let Some(a) = line(ui, r, name, true, l.len(), l.iter().filter(|e| m.sel_e.contains(e)).count()) {
                        act = Some((a, Mode::Edge, vec![], l, vec![]));
                    }
                }
            }
            // ---- polygons
            let all: Vec<u32> = (0..m.polys.len() as u32).collect();
            let (r, open) = self.fold(ui, &mut n, "Polygons");
            triangle(ui, r.left_center() + vec2(50.0, 0.0), open);
            if let Some(a) = line(ui, r, "Polygons", false, all.len(), m.sel_p.len()) {
                act = Some((a, Mode::Poly, vec![], vec![], all));
            }
            if open {
                let sel = m.poly_flags(&m.sel_p);
                let mut kinds: Vec<(String, Vec<u32>)> = vec![];
                let mut add = |n: &str, test: &dyn Fn(usize) -> bool| kinds.push((n.into(), (0..m.polys.len()).filter(|p| test(*p)).map(|p| p as u32).collect()));
                add("3 vertices", &|i| m.polys[i].v.len() == 3);
                add("4 vertices", &|i| m.polys[i].v.len() == 4);
                add("More than 4 vertices", &|i| m.polys[i].v.len() > 4);
                add("Subdivision surface", &|i| m.polys[i].subd);
                for (k, mat) in self.scene.materials.iter().enumerate() {
                    add(&format!("Material: {}", mat.name), &|i| m.polys[i].mat as usize == k);
                }
                for (name, l) in kinds {
                    let (r, _) = list_row(ui, n, false);
                    n += 1;
                    if let Some(a) = line(ui, r, &name, true, l.len(), l.iter().filter(|p| sel[**p as usize]).count()) {
                        act = Some((a, Mode::Poly, vec![], vec![], l));
                    }
                }
            }
            // ---- items
            let all: Vec<u32> = self.scene.items.iter().map(|i| i.id).collect();
            let (r, open) = self.fold(ui, &mut n, "Items");
            triangle(ui, r.left_center() + vec2(50.0, 0.0), open);
            if let Some(a) = line(ui, r, "Items", false, all.len(), self.scene.sel.len()) {
                act = Some((a, Mode::Item, all, vec![], vec![]));
            }
            if open {
                let kinds: [(&str, fn(&What) -> bool); 7] = [
                    ("Mesh", |w| matches!(w, What::Mesh(_))),
                    ("Mesh Instance", |w| matches!(w, What::Instance(_) | What::Replica(..))),
                    ("Camera", |w| matches!(w, What::Camera(_))),
                    ("Light", |w| matches!(w, What::Light(_))),
                    ("Group", |w| matches!(w, What::Group)),
                    ("Joint", |w| matches!(w, What::Joint)),
                    ("Particles", |w| matches!(w, What::Grains(_))),
                ];
                for (name, test) in kinds {
                    let l: Vec<u32> = self.scene.items.iter().filter(|i| test(&i.what)).map(|i| i.id).collect();
                    let (r, _) = list_row(ui, n, false);
                    n += 1;
                    if let Some(a) = line(ui, r, name, true, l.len(), l.iter().filter(|i| self.scene.sel.contains(i)).count()) {
                        act = Some((a, Mode::Item, l, vec![], vec![]));
                    }
                }
            }
        });
        let Some((add, mode, l, e, q)) = act else { return };
        if mode == Mode::Item {
            let mut s = self.scene.sel.clone();
            s.retain(|i| !l.contains(i));
            if add {
                s.extend(l);
            }
            return self.choose(s);
        }
        fn mix<T: Copy + PartialEq + Ord>(to: &mut Vec<T>, l: Vec<T>, add: bool) {
            let gone: std::collections::BTreeSet<T> = l.iter().copied().collect();
            to.retain(|x| !gone.contains(x));
            if add {
                to.extend(l);
            }
        }
        self.edit("Select", |m, _| {
            match mode {
                Mode::Vert => mix(&mut m.sel_v, l, add),
                Mode::Edge => mix(&mut m.sel_e, e, add),
                _ => mix(&mut m.sel_p, q, add),
            }
            Ok(())
        });
        if self.mode != mode {
            self.run(Cmd::Mode(mode));
        }
    }
    /// Places and sizes of what is selected.
    fn info(&mut self, ui: &mut Ui, h: f32) {
        let mut l: Vec<(String, String)> = vec![];
        let three = |v: glam::Vec3| format!("{}, {}, {}", length(v.x), length(v.y), length(v.z));
        if let (Some(m), false) = (self.scene.mesh(), self.item_mode()) {
            let v = m.sel_as_verts(self.mode);
            if self.mode == Mode::Vert && v.len() <= 200 {
                l.extend(v.iter().map(|i| (format!("Vertex {i}"), three(m.pos[*i as usize]))));
            } else if self.mode.comp() == Mode::Poly {
                l.extend(m.sel_p.iter().take(200).map(|p| (format!("Polygon {p}"), format!("{} vertices, {:.4} m\u{b2}", m.polys[*p as usize].v.len(), m.area(*p as usize)))));
            } else {
                l.extend(m.sel_e.iter().take(200).map(|e| (format!("Edge {}-{}", e.0, e.1), length(m.pos[e.0 as usize].distance(m.pos[e.1 as usize])))));
            }
        } else {
            for i in self.scene.sel.iter().filter_map(|i| self.scene.get(*i)) {
                l.push((i.name.clone(), three(i.pos)));
            }
        }
        if l.is_empty() {
            l.push(("Nothing selected".into(), String::new()));
        }
        let col = ui.available_width() * 0.34;
        table(ui, "info", h, &[("    Name", 0.0), ("Value", col)], |ui| {
            for (n, (a, b)) in l.iter().enumerate() {
                let (r, _) = list_row(ui, n, false);
                let p = ui.painter_at(r);
                p.text(r.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, a, font(11.5), Color32::BLACK);
                p.text(Pos2::new(r.left() + col + 7.0, r.center().y), Align2::LEFT_CENTER, b, font(11.5), Color32::BLACK);
            }
        });
    }

    // ------------------------------------------------------------ the tabs below the preview
    /// Ready-made materials and shapes as tiles.
    fn preset_browser(&mut self, ui: &mut Ui) {
        const MATS: [(&str, [f32; 3], f32, f32); 10] = [
            ("Plaster", [0.8, 0.78, 0.74], 0.02, 0.8),
            ("Red Plastic", [0.7, 0.05, 0.04], 0.06, 0.25),
            ("Blue Plastic", [0.05, 0.15, 0.7], 0.06, 0.25),
            ("Green Rubber", [0.05, 0.35, 0.12], 0.03, 0.6),
            ("Dark Rubber", [0.03, 0.03, 0.03], 0.03, 0.6),
            ("Clay", [0.55, 0.3, 0.2], 0.02, 0.7),
            ("Silver", [0.9, 0.9, 0.9], 0.9, 0.15),
            ("Gold", [0.95, 0.65, 0.2], 0.9, 0.2),
            ("Copper", [0.85, 0.42, 0.28], 0.9, 0.25),
            ("White Enamel", [0.9, 0.9, 0.88], 0.08, 0.05),
        ];
        egui::ScrollArea::vertical().id_salt("browser").auto_shrink([false; 2]).show(ui, |ui| {
            ui.add_space(6.0);
            heading(ui, "Materials");
            let mut pick = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                for (k, (n, c, _, _)) in MATS.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(84.0, 84.0), Sense::click());
                    let p = ui.painter();
                    p.rect_filled(r, 4.0, if resp.hovered() { hex(0x6a6a6a) } else { hex(0x3a3a3a) });
                    let col = Color32::from_rgb(crate::render::encode(c[0]), crate::render::encode(c[1]), crate::render::encode(c[2]));
                    let m = r.center() - vec2(0.0, 9.0);
                    for i in 0..8 {
                        let t = i as f32 / 7.0;
                        p.circle_filled(m - vec2(9.0, 9.0) * t, 28.0 * (1.0 - t * 0.86), col.lerp_to_gamma(Color32::WHITE, t * t * 0.7).lerp_to_gamma(Color32::BLACK, (1.0 - t) * 0.45));
                    }
                    p.text(r.center_bottom() - vec2(0.0, 9.0), Align2::CENTER_CENTER, n, font(10.5), TEXT);
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, *n));
                    if resp.on_hover_text("Click to give this material to the selected polygons, or to the whole mesh").clicked() {
                        pick = Some(k);
                    }
                }
            });
            heading(ui, "Shapes");
            ui.horizontal_wrapped(|ui| {
                for k in [Kind::Cube, Kind::Sphere, Kind::Cylinder, Kind::Cone, Kind::Torus, Kind::Capsule] {
                    if chip(ui, k.label(), false, vec2(84.0, 22.0)).on_hover_text("Adds one as an item of its own").clicked() {
                        self.run(Cmd::NewMesh);
                        self.run(Cmd::Unit(k));
                    }
                }
            });
            if let Some(k) = pick {
                let (n, c, spec, rough) = MATS[k];
                let new = !self.scene.materials.iter().any(|m| m.name == n);
                self.set_material(n);
                if let (true, Some(m)) = (new, self.scene.materials.iter_mut().find(|m| m.name == n)) {
                    m.diff_col = c;
                    m.spec_amt = spec;
                    m.rough = rough;
                    if spec > 0.5 {
                        m.spec_col = c;
                        m.diff_amt = 0.1;
                    }
                }
            }
        });
    }
    /// Below the view of the Paint layout: brushes to pick, and how the chosen one looks.
    fn brush_shelf(&mut self, ui: &mut Ui) {
        use crate::paint::Brush;
        use crate::shelf::LeftTab;
        ui.spacing_mut().item_spacing.y = 0.0;
        let w = ui.available_width();
        egui::Panel::right("brush look").resizable(false).exact_size((w * 0.27).clamp(150.0, 320.0)).frame(fill(DARK, 0, 0)).show(ui, |ui| self.brush_look(ui));
        let names = ["Sculpt Tools", "Paint Tools", "Brushes", "Images", "Colors"];
        let now = self.desk.parts.tab[4];
        let l: Vec<(&str, bool)> = names.iter().enumerate().map(|(i, n)| (*n, i == now)).collect();
        let (hit, _, more) = tabs(ui, &l, false);
        Popup::menu(&more).show(|ui| self.window_menu(ui));
        if let Some(t) = hit {
            self.desk.parts.tab[4] = t;
        }
        egui::Frame::new().inner_margin(8).show(ui, |ui| match now {
            0 | 1 => {
                let l: Vec<Brush> = Brush::ALL.into_iter().filter(|b| if now == 1 { b.on_picture() } else { !b.on_picture() && !b.on_weights() }).collect();
                let all = ui.available_rect_before_wrap();
                ui.painter().rect_filled(all, 4.0, FIELD);
                egui::ScrollArea::vertical().id_salt("brush tiles").auto_shrink([false; 2]).show(ui, |ui| {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
                        ui.add_space(1.0);
                        for b in l {
                            let (r, resp) = ui.allocate_exact_size(vec2(92.0, 112.0), Sense::click());
                            let on = self.paint.brush == Some(b);
                            let p = ui.painter();
                            p.rect(r, 4.0, if on { PRESS } else if resp.hovered() { hex(0x868e96) } else { hex(0x7c848c) }, Stroke::new(1.0, hex(0x6a727a)), StrokeKind::Inside);
                            let m = Rect::from_center_size(r.center() - vec2(0.0, 8.0), vec2(72.0, 72.0));
                            p.circle_filled(m.center(), 36.0, hex(0x4c545c));
                            crate::icons::show(p, m, 46.0, &format!("~{}", b.label()));
                            p.text(r.center_bottom() - vec2(0.0, 11.0), Align2::CENTER_CENTER, b.label(), font(11.0), if on { Color32::BLACK } else { Color32::WHITE });
                            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{} Brush", b.label())));
                            if resp.clicked() {
                                self.go_tab(if now == 1 { LeftTab::Paint } else { LeftTab::Sculpt });
                                self.paint.brush = Some(b);
                            }
                        }
                    });
                });
            }
            2 => {
                ui.set_max_width(340.0);
                num_row(ui, "Radius (pixels)", &mut self.paint.size, Unit::Num, 1.0, 1000.0);
                num_row(ui, "Strength", &mut self.paint.strength, Unit::Pct, 0.0, 1.0);
                num_row(ui, "Hardness", &mut self.paint.hard, Unit::Pct, 0.0, 0.98);
            }
            3 => self.image_list(ui),
            _ => {
                ui.set_max_width(340.0);
                color_row(ui, "Color", &mut self.paint.color);
                color_row(ui, "Second Color", &mut self.paint.second);
            }
        });
    }
    /// The chosen tip over a checkerboard, and below it how its strength runs from the middle outwards.
    fn brush_look(&mut self, ui: &mut Ui) {
        let all = ui.available_rect_before_wrap().shrink(6.0);
        let p = ui.painter_at(all.expand(1.0));
        p.rect(all, 0.0, Color32::BLACK, Stroke::new(1.0, hex(0x8a8a8a)), StrokeKind::Outside);
        let top = Rect::from_min_max(all.min, all.max - vec2(0.0, 34.0));
        let (r, c) = (top.height().min(top.width()) * 0.44, top.center());
        let hard = self.paint.hard;
        let at = |d: f32| if d >= 1.0 { 0.0 } else { let t = ((d - hard) / (1.0 - hard).max(0.02)).clamp(0.0, 1.0); 1.0 - t * t * (3.0 - 2.0 * t) };
        let light = if self.left == crate::shelf::LeftTab::Paint { self.paint.color } else { [0.75; 3] };
        let k = (self.paint.strength).clamp(0.05, 1.0);
        let cell = (r / 7.0).max(4.0);
        for i in -8..8 {
            for j in -8..8 {
                let q = Rect::from_min_size(c + vec2(i as f32, j as f32) * cell, vec2(cell, cell));
                let a = at((q.center() - c).length() / r) * k;
                if a > 0.01 {
                    let g = if (i + j) & 1 == 0 { 0.16 } else { 0.05 };
                    let m = light.map(|v| (crate::render::encode(g * (1.0 - a) + v * a)).max((g * 255.0) as u8));
                    p.rect_filled(q, 0.0, Color32::from_rgb(m[0], m[1], m[2]));
                }
            }
        }
        let low = Rect::from_min_max(Pos2::new(all.left(), top.bottom() + 2.0), all.max);
        p.hline(all.x_range(), top.bottom(), Stroke::new(1.0, hex(0x8a8a8a)));
        let n = 48;
        for i in 0..n {
            let a = at(i as f32 / n as f32) * k;
            let x = low.left() + low.width() * i as f32 / n as f32;
            let m = light.map(|v| crate::render::encode(v * a));
            p.rect_filled(Rect::from_min_size(Pos2::new(x, low.top()), vec2(low.width() / n as f32 + 1.0, low.height())), 0.0, Color32::from_rgb(m[0], m[1], m[2]));
        }
        ui.allocate_rect(all, Sense::hover()).on_hover_text("The tip of the brush, and its strength from the middle to the edge");
    }
    /// The settings of the chosen gradient of the shader tree.
    fn gradient_editor(&mut self, ui: &mut Ui) {
        egui::Frame::new().inner_margin(8).show(ui, |ui| {
            let id = self.picked.iter().rev().copied().find(|i| self.scene.layers.iter().any(|l| l.id == *i && matches!(l.kind, crate::shade::Kind::Gradient { .. })));
            let Some(id) = id else {
                return crate::paint::note(ui, "Choose a gradient layer in the shader tree to edit it here");
            };
            let mut s = self.scene.clone();
            let n = egui::ScrollArea::vertical().id_salt("gradient").auto_shrink([false; 2]).show(ui, |ui| crate::tree::form(ui, &self.scene, &mut s, id, "Gradient")).inner;
            if let Some(n) = n {
                self.remember_once(n);
                self.scene = s;
            }
        });
    }
    /// A sheet on which items lie as boxes, with lines for what hangs on what.
    pub fn schematic(&mut self, ui: &mut Ui) {
        let all = ui.available_rect_before_wrap();
        ui.allocate_rect(all, Sense::hover());
        let bar = Rect::from_min_size(all.min, vec2(all.width(), 24.0));
        let r = Rect::from_min_max(Pos2::new(all.left(), bar.bottom()), all.max);
        let p = ui.painter_at(all);
        p.rect_filled(bar, 0.0, WINDOW);
        let mut x = bar.left() + 6.0;
        let mut word = |ui: &mut Ui, n: &str, w: f32| {
            let b = Rect::from_min_size(Pos2::new(x, bar.top() + 2.0), vec2(w, 20.0));
            x += w + 4.0;
            knobs(ui, b, &[knob(n, "").text(n)], false).remove(0).clicked()
        };
        let (add, tidy, off) = (word(ui, "Add Selected", 92.0), word(ui, "Tidy Up", 66.0), word(ui, "Empty", 56.0));
        p.rect_filled(r, 0.0, hex(0x5f6a75));
        let sheet = ui.interact(r, ui.scope_id().with("sheet"), Sense::click_and_drag());
        if sheet.dragged() {
            self.desk.parts.shift += sheet.drag_delta();
        }
        let shift = self.desk.parts.shift;
        for k in 0..((r.width().max(r.height()) / 40.0) as i32 + 2) {
            let (dx, dy) = (shift.x.rem_euclid(40.0) + k as f32 * 40.0, shift.y.rem_euclid(40.0) + k as f32 * 40.0);
            p.vline(r.left() + dx, r.y_range(), Stroke::new(0.5, hex(0x59646f)));
            p.hline(r.x_range(), r.top() + dy, Stroke::new(0.5, hex(0x59646f)));
        }
        let Parts { nodes, shift: slide, .. } = &mut self.desk.parts;
        nodes.retain(|i, _| self.scene.items.iter().any(|t| t.id == *i));
        let drop = sheet.dnd_release_payload::<u32>().map(|i| vec![*i]);
        if off {
            nodes.clear();
        }
        let new = drop.unwrap_or_else(|| if add { self.scene.sel.clone() } else { vec![] });
        for i in new {
            let n = nodes.len() as f32;
            nodes.entry(i).or_insert(vec2(30.0 + (n % 5.0) * 170.0, 24.0 + (n / 5.0).floor() * 60.0) - shift);
        }
        if tidy {
            let deep = |mut i: u32| {
                let mut d = 0;
                while let Some(u) = self.scene.get(i).and_then(|t| t.parent) {
                    d += 1;
                    i = u;
                }
                d
            };
            let mut l: Vec<u32> = nodes.keys().copied().collect();
            l.sort_by_key(|i| (deep(*i), *i));
            let mut used: HashMap<usize, usize> = HashMap::new();
            for i in l {
                let d = deep(i);
                let row = used.entry(d).or_default();
                nodes.insert(i, vec2(30.0 + d as f32 * 180.0, 24.0 + *row as f32 * 44.0));
                *row += 1;
            }
            *slide = egui::Vec2::ZERO;
        }
        if nodes.is_empty() {
            p.text(r.center(), Align2::CENTER_CENTER, "Drag & Drop Items or Channels into the Workspace", font(12.0), hex(0x2c3238));
            return;
        }
        let shift = self.desk.parts.shift;
        let at = |v: egui::Vec2| Rect::from_min_size(r.min + v + shift, vec2(140.0, 26.0));
        let p = ui.painter_at(r);
        let places = self.desk.parts.nodes.clone();
        let wire = |from: u32, to: u32, c: Color32| {
            if let (Some(a), Some(b)) = (places.get(&from), places.get(&to)) {
                let (a, b) = (at(*a).right_center(), at(*b).left_center());
                let d = vec2(((b.x - a.x).abs() * 0.5).clamp(20.0, 90.0), 0.0);
                p.add(egui::epaint::CubicBezierShape::from_points_stroke([a, a + d, b - d, b], false, Color32::TRANSPARENT, Stroke::new(1.8, c)));
            }
        };
        for i in &self.scene.items {
            if let Some(u) = i.parent {
                wire(u, i.id, hex(0xd8dce0));
            }
            i.cons.iter().for_each(|c| wire(c.to, i.id, hex(0xf0a030)));
            if let Some(f) = &i.fuse {
                f.of.iter().for_each(|o| wire(*o, i.id, hex(0x58c088)));
            }
            if let What::Instance(o) | What::Replica(o, _) = &i.what {
                wire(*o, i.id, hex(0x70a8e8));
            }
            if let What::Grains(g) = &i.what {
                g.of.into_iter().chain(g.sim).for_each(|o| wire(o, i.id, hex(0xe07ab0)));
            }
            if let Some(f) = &i.feed {
                wire(f.from, i.id, hex(0xe07ab0));
            }
        }
        let mut pick = None;
        for i in &self.scene.items {
            let Some(v) = places.get(&i.id) else { continue };
            let b = at(*v);
            let resp = ui.interact(b.intersect(r), ui.scope_id().with(("node", i.id)), Sense::click_and_drag());
            if resp.dragged() {
                *self.desk.parts.nodes.get_mut(&i.id).unwrap() += resp.drag_delta();
            }
            if resp.clicked() {
                pick = Some(i.id);
            }
            let on = self.scene.sel.contains(&i.id);
            p.rect(b, 5.0, if on { hex(0xd08828) } else { hex(0x4a4e54) }, Stroke::new(1.0, if resp.hovered() { Color32::WHITE } else { hex(0x282c30) }), StrokeKind::Inside);
            p.text(b.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, &i.name, font(11.5), if on { Color32::BLACK } else { TEXT });
            for q in [b.left_center(), b.right_center()] {
                p.circle(q, 3.2, hex(0xc8ccd0), Stroke::new(1.0, hex(0x282c30)));
            }
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Node {}", i.name)));
        }
        if let Some(i) = pick {
            self.choose(vec![i]);
        }
    }
    /// Distance between the eyes, the only setting of the VR layout.
    pub fn eye_form(&mut self, ui: &mut Ui, all: Rect) {
        let b = Rect::from_min_size(Pos2::new(all.left() + 10.0, all.bottom() - 28.0), vec2(230.0, 20.0));
        ui.painter().rect_filled(b.expand(3.0), 5.0, Color32::from_black_alpha(150));
        ui.scope_builder(egui::UiBuilder::new().max_rect(b), |ui| num_row(ui, "Eye Distance", &mut self.apart, Unit::Dist, 0.0, 1.0));
    }
    /// Messages of scripts beside the list of everything done so far.
    fn event_log(&mut self, ui: &mut Ui) {
        ui.painter().text(ui.cursor().min + vec2(4.0, 8.0), Align2::LEFT_CENTER, "Event Log", bold(11.5), FAINT);
        ui.add_space(18.0);
        self.script_out(ui);
    }
}
/// The view that always looks through the camera in the Render layout.
pub const CAMERA: usize = 4;
pub fn camera_view() -> View {
    View::new(Look::Camera)
}
