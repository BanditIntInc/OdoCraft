//! The Properties panel: the settings of what is chosen, in groups that fold, with upright tabs at
//! the right edge. Names, order and starting values were read off pictures of the original panel.
use crate::app::*;
use crate::deck::{knob, knobs, spin_in};
use crate::desk::{FAINT, font, glyph};
use crate::forms::NOT_YET;
use crate::kits::{dead_field, groove};
use crate::scene::*;
use crate::tools::*;
use crate::ui::*;
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, Layout, Popup, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, vec2};
use glam::Vec3;
use std::cell::Cell;

const LINE: Color32 = hex(0x303030);
thread_local! {
    /// Every field of the panel has a small circle before it; other forms go without.
    static RINGS: Cell<bool> = const { Cell::new(false) };
}
pub fn rings() -> bool {
    RINGS.get()
}

// ---------------------------------------------------------------- the lines of a form

/// The name of a setting at the left. Gives the place for its field.
pub fn line(ui: &mut Ui, label: &str, h: f32, dim: bool) -> (Rect, Response) {
    let (all, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let x = all.left() + (all.width() * 0.47).min(190.0);
    let mut j = egui::text::LayoutJob::simple_singleline(label.into(), font(11.5), if dim || !ui.is_enabled() { hex(0x7c7c7c) } else { TEXT });
    j.wrap = egui::text::TextWrapping::truncate_at_width((x - all.left() - 6.0).max(10.0));
    let g = ui.painter().layout_job(j);
    ui.painter().galley(Pos2::new(x - 4.0 - g.size().x, all.center().y - g.size().y * 0.5), g, TEXT);
    if !label.is_empty() {
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label));
    }
    (Rect::from_min_max(Pos2::new(x, all.top()), all.max), resp)
}
/// The circle before a field: 0 no keys, 1 keys at other frames, 2 a key at this frame.
fn ring(ui: &Ui, r: Rect, state: u8) -> Rect {
    let b = Rect::from_min_max(r.min, Pos2::new(r.left() + 16.0, r.bottom()));
    let p = ui.painter();
    p.rect(b, CornerRadius { nw: 4, sw: 4, ne: 0, se: 0 }, if state == 2 { PRESS } else { hex(0x585858) }, Stroke::new(1.0, LINE), StrokeKind::Inside);
    p.circle_stroke(b.center(), 4.0, Stroke::new(1.3, [hex(0x747474), hex(0xd8d8d8), hex(0x7a4a10)][state as usize]));
    b
}
/// The place beside the circle, when this form has circles.
pub fn after_ring(ui: &mut Ui, r: Rect) -> Rect {
    if !rings() {
        return r;
    }
    let b = ring(ui, r, 0);
    Rect::from_min_max(Pos2::new(b.right() - 1.0, r.top()), r.max)
}
/// An orange box with a tick, and its word.
pub fn tickbox(ui: &mut Ui, v: &mut bool, label: &str) -> Response {
    let g = ui.painter().layout_no_wrap(label.into(), font(11.5), TEXT);
    let w = (g.size().x + 24.0).min(ui.available_width().max(18.0));
    let (r, mut resp) = ui.allocate_exact_size(vec2(w, 18.0), Sense::click());
    if resp.clicked() {
        *v = !*v;
        resp.mark_changed();
    }
    tick_art(ui, r, *v, !ui.is_enabled(), resp.hovered());
    let col = if !ui.is_enabled() { hex(0x7c7c7c) } else if resp.hovered() { Color32::WHITE } else { TEXT };
    ui.painter().with_clip_rect(r.intersect(ui.clip_rect())).text(Pos2::new(r.left() + 22.0, r.center().y), Align2::LEFT_CENTER, label, font(11.5), col);
    let (on, can) = (*v, ui.is_enabled());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, can, on, label));
    resp
}
fn tick_art(ui: &Ui, r: Rect, on: bool, dim: bool, hot: bool) {
    let b = Rect::from_min_size(r.min, vec2(17.0, r.height()));
    let fill = match (on, dim) {
        (true, false) => PRESS,
        (_, false) if hot => HOVER,
        _ => hex(0x585858),
    };
    ui.painter().rect(b, 4.0, fill, Stroke::new(1.0, LINE), StrokeKind::Inside);
    if on {
        let c = b.center();
        let col = if dim { hex(0x848484) } else { Color32::BLACK };
        ui.painter().add(Shape::line(vec![c + vec2(-4.0, 0.0), c + vec2(-1.5, 3.5), c + vec2(4.5, -4.5)], Stroke::new(2.2, col)));
    }
}
/// A list behind a button that fills `r`. True when something else was picked.
pub fn list_in<T: AsRef<str>>(ui: &mut Ui, r: Rect, label: &str, now: &mut usize, l: &[T]) -> bool {
    let can = ui.is_enabled();
    let resp = ui.interact(r, ui.scope_id().with(("list", label)), Sense::click());
    let p = ui.painter_at(r);
    p.rect(r, 4.0, if can && resp.hovered() { HOVER } else { BUTTON }, Stroke::new(1.0, LINE), StrokeKind::Inside);
    let shown = l.get(*now).map(|t| t.as_ref()).unwrap_or("?");
    p.with_clip_rect(Rect::from_min_max(r.min, r.max - vec2(18.0, 0.0)).intersect(ui.clip_rect())).text(r.left_center() + vec2(5.0, 0.0), Align2::LEFT_CENTER, shown, font(11.5), if can { TEXT } else { hex(0x8a8a8a) });
    glyph(&p, Pos2::new(r.right() - 9.0, r.center().y), "down", if can { hex(0xd0d0d0) } else { hex(0x7a7a7a) }, 0.75);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, can, if label.is_empty() { shown } else { label }));
    let old = *now;
    Popup::menu(&resp).width(r.width()).show(|ui| {
        egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
            for (i, t) in l.iter().enumerate() {
                if ui.selectable_label(i == old, t.as_ref()).clicked() {
                    *now = i;
                    ui.close();
                }
            }
        });
    });
    old != *now
}
pub fn list_row<T: AsRef<str>>(ui: &mut Ui, label: &str, now: &mut usize, l: &[T]) -> bool {
    let (r, _) = line(ui, label, 18.0, false);
    let r = after_ring(ui, r);
    list_in(ui, r, label, now, l)
}
/// A whole number.
pub fn int_row(ui: &mut Ui, label: &str, v: &mut u32, lo: u32, hi: u32) -> bool {
    let (r, _) = line(ui, label, 18.0, false);
    let r = after_ring(ui, r);
    let mut f = *v as f32;
    let can = ui.is_enabled();
    let c = spin_in(ui, r, &mut f, Unit::Whole, can, 4.into(), (lo as f32, hi as f32));
    *v = f.round() as u32;
    c
}
/// A bar in the colour itself, with its three numbers on it; a click opens the mixing field.
pub fn color_in(ui: &mut Ui, r: Rect, label: &str, c: &mut [f32; 3]) -> bool {
    use egui::ecolor::Hsva;
    let can = ui.is_enabled();
    let resp = ui.interact(r, ui.scope_id().with(("color", label)), Sense::click());
    let p = ui.painter_at(r);
    let b = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    p.rect(r, 4.0, Color32::from_rgb(b[0], b[1], b[2]).gamma_multiply(if can { 1.0 } else { 0.3 }), Stroke::new(1.0, LINE), StrokeKind::Inside);
    let light = b[0] as u32 * 3 + b[1] as u32 * 6 + b[2] as u32 > 1100;
    for (i, v) in c.iter().enumerate() {
        let t = format!("{:.2}", v);
        let t = t.strip_suffix('0').unwrap_or(&t);
        p.text(Pos2::new(r.left() + r.width() * (0.27 + 0.25 * i as f32), r.center().y), Align2::CENTER_CENTER, t, font(11.0), if light { Color32::BLACK } else { hex(0xe0e0e0) });
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ColorWell, can, label));
    let id = resp.id.with("mix");
    let mut changed = false;
    Popup::menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        // The hue survives while the colour is grey or black.
        let near = |h: &Hsva| h.to_rgb().iter().zip(c.iter()).all(|(a, b)| (a - b).abs() < 2e-3);
        let mut h = ui.data(|d| d.get_temp::<Hsva>(id)).filter(near).unwrap_or(Hsva::from_rgb(*c));
        ui.spacing_mut().slider_width = 190.0;
        if egui::color_picker::color_picker_hsva_2d(ui, &mut h, egui::color_picker::Alpha::Opaque) {
            *c = h.to_rgb();
            changed = true;
        }
        ui.data_mut(|d| d.insert_temp(id, h));
        ui.horizontal(|ui| {
            for v in c.iter_mut() {
                changed |= number(ui, v, Unit::Num, 0.0, 1e4, 60.0).changed();
            }
        });
    });
    changed
}
/// A tick that does nothing yet.
pub fn dead_tick(ui: &mut Ui, label: &str, on: bool) {
    let (r, resp) = line(ui, "", 18.0, true);
    let r = after_ring(ui, r);
    tick_art(ui, r, on, true, false);
    ui.painter().with_clip_rect(r.intersect(ui.clip_rect())).text(Pos2::new(r.left() + 22.0, r.center().y), Align2::LEFT_CENTER, label, font(11.5), hex(0x7c7c7c));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, false, on, label));
    resp.on_hover_text(NOT_YET);
}
/// A button as wide as the fields.
pub fn push(ui: &mut Ui, name: &str, can: bool) -> bool {
    let (r, _) = line(ui, "", 20.0, false);
    knobs(ui, r, &[knob(name, "").text(name).can(can)], false)[0].clicked() && can
}
/// Settings that are shown with the original's first values but do nothing yet: `name=value`, a `^` before
/// the name makes a list, `?` a tick, `*` a set tick, `-` a groove, `!` a button.
pub fn dead(ui: &mut Ui, l: &[&str]) {
    for t in l {
        match t.as_bytes()[0] {
            b'-' => groove(ui),
            b'?' => dead_tick(ui, &t[1..], false),
            b'*' => dead_tick(ui, &t[1..], true),
            b'!' => {
                push(ui, &t[1..], false);
            }
            k => {
                let (n, v) = t.trim_start_matches('^').split_once('=').unwrap_or((t, ""));
                dead_field(ui, n, v, k == b'^');
            }
        }
    }
}
/// Three joined numbers: X, Y and Z of a place, an angle or a size.
fn triple(ui: &mut Ui, name: &str, v: &mut Vec3, unit: Unit, keys: [u8; 3], flip: &mut Option<usize>) -> bool {
    let was = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut any = false;
    for a in 0..3 {
        let label = ["X", "Y", "Z"][a];
        let (r, _) = line(ui, &if a == 0 { format!("{name} X") } else { label.into() }, 18.0, false);
        let b = ring(ui, r, keys[a]);
        let k = ui.interact(b, ui.scope_id().with(("ring", name, a)), Sense::click());
        k.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Key {name} {label}")));
        if k.on_hover_text("Set a key at this frame, or take it away").clicked() {
            *flip = Some(a);
        }
        let c = |i: usize| if a == i { 4 } else { 0 };
        let f = Rect::from_min_max(Pos2::new(b.right() - 1.0, r.top()), r.max);
        any |= spin_in(ui, f, &mut v[a], unit, true, CornerRadius { nw: 0, sw: 0, ne: c(0), se: c(2) }, (-1e6, 1e6));
    }
    ui.spacing_mut().item_spacing.y = was;
    ui.add_space(was);
    any
}
/// Upright tabs at the right edge.
fn strip(ui: &mut Ui, all: Rect, l: &[&'static str], now: usize) -> Option<&'static str> {
    let p = ui.painter().clone();
    let mut y = all.top() + 1.0;
    let mut hit = None;
    for (i, n) in l.iter().enumerate() {
        let on = i == now;
        let g = p.layout_no_wrap(n.to_string(), font(11.0), if on { Color32::BLACK } else { hex(0xb4b4b4) });
        let r = Rect::from_min_size(Pos2::new(all.left(), y), vec2(all.width(), g.size().x + 20.0));
        y = r.bottom();
        let resp = ui.interact(r, ui.scope_id().with(("upright", *n)), Sense::click());
        let c = |a: bool| if a { 5 } else { 0 };
        let round = CornerRadius { nw: 0, sw: 0, ne: c(i == 0), se: c(i + 1 == l.len()) };
        p.rect(r, round, if on { PRESS } else if resp.hovered() { HOVER } else { hex(0x5a5a5a) }, Stroke::new(1.0, hex(0x383838)), StrokeKind::Inside);
        let at = Pos2::new(r.center().x + g.size().y * 0.5, r.top() + 5.0);
        p.add(egui::epaint::TextShape::new(at, g, TEXT).with_angle(std::f32::consts::FRAC_PI_2));
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Tab, true, *n));
        if resp.clicked() {
            hit = Some(*n);
        }
    }
    hit
}
fn head(ui: &mut Ui) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::hover());
    let p = ui.painter();
    let mut x = r.right() - 3.0;
    for (n, tri) in [("All Tabs", true), ("One Tab", true), ("Presets", false)] {
        if tri {
            glyph(p, Pos2::new(x - 4.0, r.center().y), "down", FAINT, 0.6);
            x -= 11.0;
        }
        let g = p.layout_no_wrap(n.into(), font(10.0), FAINT);
        x -= g.size().x;
        p.galley(Pos2::new(x, r.center().y - g.size().y * 0.5), g, FAINT);
        x -= 8.0;
    }
    resp.on_hover_text(NOT_YET);
}

// ---------------------------------------------------------------- the forms

const DRAW: [&str; 12] = ["^Pivot=Default", "^Center=Default", "Size=0.0", "^Add Doc Bounds=...", "Label=", "!Add Draw Options", "-", "!Add Dimensions", "!Add Notes", "!Add Meter", "!Add Level Bars", "-"];
const ASSEMBLY: [&str; 7] = ["^Select=Default", "^Lock=Default", "^Redirect=(none)", "^Pick Walk Up=(none)", "^Down=(none)", "^Left=(none)", "^Right=(none)"];

impl App {
    /// The tabs for what is chosen now.
    fn prop_tabs(&self) -> Vec<&'static str> {
        use crate::shade::Kind as L;
        let first: &[&str] = match self.focus {
            Focus::Items => match self.scene.sel.last().copied().or(self.active()).and_then(|i| self.scene.get(i)).map(|i| &i.what) {
                Some(What::Mesh(_)) => &["Mesh", "Surface", "Curve", "Octane", "Display", "Assembly"],
                Some(What::Camera(_)) => &["Camera View", "Camera Effects", "Display", "Assembly"],
                Some(What::Light(l)) if l.point => &["Point Light", "Display", "Assembly"],
                Some(What::Light(_)) => &["Directional Light", "Display", "Assembly"],
                Some(What::Group) => &["Group Locator", "Display", "Assembly"],
                Some(What::Joint) => &["Joint", "Display", "Assembly"],
                Some(What::Instance(_)) => &["Mesh Instance", "Display", "Assembly"],
                Some(What::Replica(..)) => &["Replicator", "Display", "Assembly"],
                Some(What::Grains(g)) if g.sort.emits() => &["Emitter", "Display", "Assembly"],
                Some(What::Grains(g)) if g.sort.pushes() => &["Force", "Display", "Assembly"],
                Some(What::Grains(g)) if g.sort.changes() => &["Modifier", "Display", "Assembly"],
                Some(What::Grains(_)) => &["Particles", "Display", "Assembly"],
                None => return vec![],
            },
            Focus::Layer => match self.picked.last().and_then(|i| self.scene.layer(*i)).map(|l| &l.kind) {
                Some(L::Material { .. }) => &["Material Ref", "Material Trans", "Material Rays"],
                Some(L::Output(_)) => &["Render Output"],
                Some(_) => &["Texture Layers"],
                None => return vec![],
            },
            Focus::Env => &["Environment"],
            Focus::Render => &["Frame", "Settings", "Global Illumination", "Preview"],
        };
        first.iter().copied().chain(["User Channels", "Tags"]).collect()
    }
    /// The whole panel: settings of a running tool, then those of the item, and the tabs at the edge.
    pub fn prop_pane(&mut self, ui: &mut Ui) {
        let all = ui.available_rect_before_wrap();
        let tabs = self.prop_tabs();
        let now = tabs.iter().position(|t| *t == self.desk.parts.prop).unwrap_or(0);
        let edge = if tabs.is_empty() { 0.0 } else { 20.0 };
        let body = Rect::from_min_max(all.min, all.max - vec2(edge, 0.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            egui::ScrollArea::vertical().auto_shrink([false; 2]).id_salt("props").show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                // The settings of the active tool come first.
                if self.sess.is_some() {
                    self.tool_form(ui);
                    ui.add_space(6.0);
                }
                self.way_form(ui);
                if self.painting() {
                    self.brush_panel(ui);
                    ui.add_space(6.0);
                }
                if let Some(t) = tabs.get(now) {
                    RINGS.set(true);
                    ui.push_id(*t, |ui| self.properties(ui, t));
                    RINGS.set(false);
                } else {
                    ui.label("Nothing selected");
                }
            });
        });
        if let Some(n) = strip(ui, Rect::from_min_max(Pos2::new(all.right() - 18.0, all.top()), all.max - vec2(1.0, 0.0)), &tabs, now) {
            self.desk.parts.prop = n;
        }
    }

    fn properties(&mut self, ui: &mut Ui, tab: &str) {
        match tab {
            "User Channels" => {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
                let r = Rect::from_min_max(Pos2::new(r.right() - r.width() * 0.62, r.top()), r.max);
                knobs(ui, r, &[knob("Add User Channel...", "").text("Add User Channel...").can(false)], false);
                return;
            }
            "Tags" => {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
                let r = Rect::from_min_max(Pos2::new(r.center().x - 76.0, r.top()), Pos2::new(r.center().x + 76.0, r.bottom()));
                knobs(ui, r, &[knob("Add Tags", "").text("Add Tags").can(false), knob("Remove Tags", "").text("Remove Tags").can(false)], false);
                return;
            }
            _ => {}
        }
        head(ui);
        let mut s = self.scene.clone();
        let mut changed: Option<&str> = None;
        match self.focus {
            Focus::Items => {
                let Some(id) = self.scene.sel.last().copied().or(self.active()) else { return };
                let mut flip = None;
                let mut later: Option<String> = None;
                if self.item_form(ui, &mut s, id, tab, &mut flip, &mut later) {
                    if let Some(i) = s.get_mut(id) {
                        i.auto(self.scene.time.now.round(), 0..9, self.ease, self.autokey);
                    }
                    changed = Some("Item Settings");
                }
                if let Some(c) = flip {
                    self.flip_key(&[id], c);
                }
                if let Some(w) = later {
                    self.item_word(id, &w);
                    return;
                }
            }
            Focus::Layer => {
                let Some(id) = self.picked.last().copied() else { return };
                changed = crate::tree::form(ui, &self.scene, &mut s, id, tab);
            }
            Focus::Env => {
                if env_form(ui, &mut s.env) {
                    changed = Some("Environment Settings");
                }
            }
            Focus::Render => {
                if self.render_form(ui, &mut s, tab) {
                    changed = Some("Render Settings");
                }
            }
        }
        if let Some(n) = changed {
            self.remember_once(n);
            // The present meshes stay shared, so nothing is copied here.
            self.scene = s;
            self.scene.follow();
        }
    }
    /// What the small buttons of the panel do.
    fn item_word(&mut self, id: u32, w: &str) {
        match w {
            "way" => self.desk.deck.path = !self.desk.deck.path,
            "view" => {
                self.remember("Sync to View");
                let v = &self.views[self.focus_view.min(3)];
                let (turn, e) = (v.turn(), v.center + v.turn() * Vec3::Z * v.dist);
                let (at, m) = (v.center, glam::Mat4::from_rotation_translation(turn, e));
                self.scene.put(id, m);
                if let Some(Item { what: What::Camera(c), .. }) = self.scene.get_mut(id) {
                    c.focus = e.distance(at).max(0.01);
                }
                self.scene.follow();
            }
            "focus" => {
                // The distance to the nearest surface straight ahead.
                let m = self.scene.world(id);
                let (o, d) = (m.w_axis.truncate(), -m.z_axis.truncate().normalize_or_zero());
                match crate::render::ahead(&self.scene, o, d) {
                    Some(t) => {
                        self.remember("Autofocus");
                        if let Some(Item { what: What::Camera(c), .. }) = self.scene.get_mut(id) {
                            c.focus = t;
                        }
                    }
                    None => self.warn("There is no surface straight ahead of this camera"),
                }
            }
            w if w.starts_with("weight ") => self.paint.map = w[7..].to_string(),
            w if w.starts_with("grain ") => _ = self.kit_do(w),
            w => {
                if let Some(x) = crate::menu::by_name(w) {
                    self.press(x);
                }
            }
        }
    }

    fn item_form(&self, ui: &mut Ui, s: &mut Scene, id: u32, tab: &str, flip: &mut Option<u8>, later: &mut Option<String>) -> bool {
        let now = self.scene.time.now;
        let was = self.scene.get(id).cloned();
        let Some(i) = s.get_mut(id) else { return false };
        let mut any = false;
        if tab == "Display" {
            let mut v = if i.visible { 0 } else { 2 };
            if list_row(ui, "Visible", &mut v, &["Default", "Yes", "No"]) {
                i.visible = v != 2;
                any = true;
            }
            dead(ui, &DRAW);
            if push(ui, if self.desk.deck.path { "Remove Motion Path" } else { "Add Motion Path" }, true) {
                *later = Some("way".into());
            }
            return any;
        }
        if tab == "Assembly" {
            if section(ui, "Selection") {
                dead(ui, &ASSEMBLY);
            }
            if section(ui, "Utility") {
                dead(ui, &["Command=", "-", "Tooltip=", "URL=", "User Tag="]);
            }
            if section(ui, "Drop Action") {
                dead(ui, &["^Assembly=(none)", "^Source=(none)", "^Destination=(none)"]);
            }
            if section(ui, "Drop Script") {
                dead(ui, &["Source=", "Destination=", "-", "Create="]);
            }
            return false;
        }
        if tab == "Camera Effects" {
            return effects(ui, i, later);
        }
        // ---- name and notes
        let (r, _) = line(ui, "Name", 18.0, false);
        any |= text_in(ui, r, "Name", &mut i.name);
        if i.name.trim().is_empty() {
            i.name = was.as_ref().map(|i| i.name.clone()).unwrap_or_default();
            any = false;
        }
        if section_from(ui, "Notes", true) {
            any |= ui.add(egui::TextEdit::multiline(&mut i.notes).desired_rows(3).desired_width(f32::INFINITY).hint_text("Your remarks about this item").text_color(Color32::BLACK)).changed();
        }
        match tab {
            "Octane" => {
                if section(ui, "Octane Mesh Light Pass Mask") {}
                return any;
            }
            "Curve" => {
                if section(ui, "Curve Settings") {
                    dead(ui, &["?Render Curves", "^Curve Radius Unit=Meters", "Curve Radius=0 m", "?Render Curve as Polygons", "Sides=8", "Curve Start=0.0 %", "Curve End=100.0 %", "Curve Refinement Angle=5.0 \u{b0}"]);
                }
                return any;
            }
            "Surface" => {
                let mut l = i.level;
                if section(ui, "Subdivision") {
                    any |= int_row(ui, "Subdivision Level", &mut l, 1, 6);
                    any |= ui.push_id("r", |ui| int_row(ui, "Render Level", &mut l, 1, 6)).inner;
                    dead(ui, &["?Linear UVs", "?Cage"]);
                }
                if section(ui, "Catmull-Clark") {
                    ui.push_id("cc", |ui| {
                        any |= int_row(ui, "Subdivision Level", &mut l, 1, 6);
                        dead(ui, &["Current Level=0"]);
                        any |= ui.push_id("r", |ui| int_row(ui, "Render Level", &mut l, 1, 6)).inner;
                        dead(ui, &["^Boundary Rules=Crease All", "?Multiresolution", "*Cache Normal Vectors", "!Add OpenSubdiv"]);
                    });
                }
                if section(ui, "Spline Patch") {
                    dead(ui, &["Spline Patch Level=16"]);
                }
                i.level = l;
                return any;
            }
            _ => {}
        }
        // ---- place in space
        if section(ui, "Transform") {
            let state = |c: u8| match &was {
                Some(i) if i.has_key(c, now) => 2,
                Some(i) if i.keys.iter().any(|k| k.chan == c) => 1,
                _ => 0,
            };
            for (k, (n, u)) in [("Position", Unit::Dist), ("Rotation", Unit::Angle), ("Scale", Unit::Pct)].into_iter().enumerate() {
                let c = k as u8 * 3;
                let v = [&mut i.pos, &mut i.rot, &mut i.scl].into_iter().nth(k).unwrap();
                let mut f = None;
                any |= triple(ui, n, v, u, [state(c), state(c + 1), state(c + 2)], &mut f);
                if let Some(a) = f {
                    *flip = Some(c + a as u8);
                }
                if k == 1 {
                    dead(ui, &["^Order=ZXY"]);
                }
            }
            let lists: &[(&str, &[&str])] = &[
                ("Reset", &["Reset Position", "Reset Rotation", "Reset Scale", "Reset All"]),
                ("Freeze", &["Freeze Transform"]),
                ("Zero", &["Reset Position", "Reset Rotation", "Reset Scale", "Reset All"]),
                ("Add", &[]),
            ];
            let mesh = i.mesh().is_some();
            let was = ui.spacing().item_spacing.y;
            ui.spacing_mut().item_spacing.y = -1.0;
            for (n, l) in lists.iter().filter(|l| mesh || l.0 != "Freeze") {
                let (r, _) = line(ui, "", 18.0, false);
                let r = Rect::from_min_max(r.min + vec2(15.0, 0.0), r.max);
                let can = !l.is_empty();
                let resp = knobs(ui, r, &[knob(n, "").can(can)], false).remove(0);
                let p = ui.painter();
                p.text(r.left_center() + vec2(5.0, 0.0), Align2::LEFT_CENTER, n, font(11.5), if can { TEXT } else { FAINT });
                glyph(p, Pos2::new(r.right() - 9.0, r.center().y), "down", if can { hex(0xd0d0d0) } else { FAINT }, 0.75);
                if can {
                    Popup::menu(&resp).show(|ui| {
                        for w in *l {
                            let shown = if *n == "Zero" { w.replace("Reset", "Zero") } else if *w == "Freeze Transform" { "Freeze All".into() } else { w.to_string() };
                            if ui.button(shown).clicked() {
                                *later = Some(w.to_string());
                            }
                        }
                    });
                }
            }
            ui.spacing_mut().item_spacing.y = was;
            if let What::Camera(c) = &mut i.what {
                dead(ui, &["!Set Target"]);
                any |= num_row(ui, "Target Distance", &mut c.focus, Unit::Dist, 0.001, 1e6);
            } else if matches!(i.what, What::Light(_)) {
                dead(ui, &["!Set Target"]);
            }
        }
        let name = match &i.what {
            What::Light(l) if l.point => "Point Light",
            _ => tab,
        };
        match &mut i.what {
            What::Mesh(m) => {
                if section(ui, "Mesh") {
                    dead(ui, &["^Render=Default", "Dissolve=0.0 %", "*Enable Command Regions", "^Smoothing=Always Enabled", "^High Res Mesh=(none)", "^Deferred Evaluation=...", "*During Interaction", "*During Playback", "^Stand-In Mesh=(none)"]);
                }
                if section(ui, "Vertex Maps") {
                    let uv = m.polys.iter().any(|p| !p.uv.is_empty());
                    dead(ui, &[if uv { "^UV=Texture" } else { "^UV=(none)" }, "^Morph=(none)", "!Add Morph Influence"]);
                    let l: Vec<String> = ["(none)".to_string()].into_iter().chain(crate::wool::plain_maps(m)).collect();
                    let mut k = l.iter().skip(1).position(|m| *m == self.paint.map).map_or(0, |k| k + 1);
                    if list_row(ui, "Weight", &mut k, &l) && k > 0 {
                        *later = Some(format!("weight {}", l[k]));
                    }
                }
                if let Some(f) = &mut i.fuse
                    && section(ui, "Fusion")
                {
                    any |= num_row(ui, "Edge Radius", &mut f.round, Unit::Dist, 0.0, 1e3);
                    any |= int_row(ui, "Detail", &mut f.detail, 8, 160);
                }
            }
            What::Camera(c) => {
                if section(ui, "Sync") && push(ui, "Sync to View", true) {
                    *later = Some("view".into());
                }
                if section(ui, "Projection") {
                    dead(ui, &["^Projection Type=Perspective"]);
                    any |= num_row(ui, "Focal Length", &mut c.focal, Unit::Dist, 0.001, 10.0);
                    let mut a = (c.film[0] * 0.5 / c.focal).atan().to_degrees() * 2.0;
                    if num_row(ui, "Angle of View", &mut a, Unit::Angle, 0.1, 179.0) {
                        c.focal = c.film[0] * 0.5 / (a.to_radians() * 0.5).tan();
                        any = true;
                    }
                    dead(ui, &["Lens Distortion=0.0"]);
                }
                if section(ui, "Resolution Override") {
                    dead(ui, &["?Override Render Resolution", "Width=1280", "Height=720"]);
                }
                if section(ui, "Film Back") {
                    any |= num_row(ui, "Film Width", &mut c.film[0], Unit::Dist, 0.001, 1.0);
                    any |= num_row(ui, "Film Height", &mut c.film[1], Unit::Dist, 0.001, 1.0);
                }
            }
            What::Light(l) => {
                if section(ui, name) {
                    dead(ui, &["^Render=Default", "Dissolve=0.0 %"]);
                    any |= num_row(ui, if l.point { "Radiant Intensity" } else { "Radiant Exitance" }, &mut l.power, Unit::Glow, 0.0, 1e6);
                    any |= color_row(ui, "Light Color", &mut l.color);
                    dead(ui, &["^Shadow Type=Ray Trace", "Shadow Map Res=1024", "Shadow/Photon Size=2 m", "-"]);
                    any |= if l.point { num_row(ui, "Radius", &mut l.soft, Unit::Dist, 0.0, 100.0) } else { num_row(ui, "Spread Angle", &mut l.soft, Unit::Angle, 0.0, 180.0) };
                    dead(ui, &["Importance=100.0 %"]);
                }
            }
            What::Instance(of) | What::Replica(of, _) => {
                let n = self.scene.get(*of).map(|i| i.name.clone()).unwrap_or("(none)".into());
                let times = if let Some(What::Replica(_, at)) = was.as_ref().map(|i| &i.what) { Some(at.len()) } else { None };
                if section(ui, if times.is_some() { "Replicator" } else { "Mesh Instance" }) {
                    dead(ui, &[&format!("^Source={n}")]);
                    if let Some(k) = times {
                        dead(ui, &[&format!("Copies={k}")]);
                    }
                }
            }
            What::Grains(g) => {
                any |= crate::sand::grain_form(ui, &self.scene, id, g);
                if let Some(w) = crate::sand::more(ui, g.sort) {
                    *later = Some(w.into());
                }
            }
            What::Group | What::Joint => {}
        }
        if let (What::Replica(..), Some(f)) = (&i.what, &mut i.feed) {
            any |= crate::sand::feed_form(ui, &self.scene, f);
            if push(ui, "Freeze", true) {
                *later = Some("grain freeze".into());
            }
        }
        any
    }

    fn render_form(&mut self, ui: &mut Ui, s: &mut Scene, tab: &str) -> bool {
        let mut any = false;
        if tab != "Preview" {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
            let at = |a: f32, b: f32| Rect::from_min_max(Pos2::new(r.right() - a, r.top()), Pos2::new(r.right() - b, r.bottom()));
            knobs(ui, at(134.0, 47.0), &[knob("Apply Preset", "").text("Apply Preset").can(false)], false);
            knobs(ui, at(45.0, 0.0), &[knob("Save Preset", "*disk").can(false), knob("Delete Preset", "*trash").can(false)], false);
        }
        match tab {
            "Frame" => {
                dead(ui, &["^Renderer=Default"]);
                let cams: Vec<(u32, String)> = s.items.iter().filter(|i| matches!(i.what, What::Camera(_))).map(|i| (i.id, i.name.clone())).collect();
                let mut k = cams.iter().position(|c| Some(c.0) == s.main_cam()).unwrap_or(0);
                let names: Vec<&str> = if cams.is_empty() { vec!["(none)"] } else { cams.iter().map(|c| c.1.as_str()).collect() };
                if list_row(ui, "Render Camera", &mut k, &names) {
                    s.cam = cams.get(k).map(|c| c.0);
                    any = true;
                }
                if section(ui, "Sequence") {
                    dead(ui, &["First Frame=1", "Last=150", "Step=1", "^Frame Range=...", "^Output Pattern=.[<pass>.][<output>.]", "-", "Frame Passes=1"]);
                }
                let r = &mut s.render;
                if section(ui, "Frame") {
                    dead(ui, &["^Resolution Unit=Pixels"]);
                    any |= int_row(ui, "Frame Width", &mut r.w, 8, 8192);
                    any |= int_row(ui, "Height", &mut r.h, 8, 8192);
                    dead(ui, &["^QuickCam Resolution=100%", "^Pixel Aspect Ratio=1.0"]);
                }
                if section(ui, "Buckets") {
                    dead(ui, &["Bucket Width=32", "Height=32", "^Order=Hilbert", "?Write Buckets to Disk"]);
                }
                if section(ui, "Region") {
                    dead(ui, &["?Render Region", "Left=0.0 %", "Right=100.0 %", "Top=0.0 %", "Bottom=100.0 %"]);
                }
            }
            "Settings" => {
                dead(ui, &["^Renderer=Default"]);
                if section(ui, "Antialiasing") {
                    any |= int_row(ui, "Antialiasing Samples", &mut s.render.samples, 1, 65536);
                }
                if section(ui, "Geometry") {
                    dead(ui, &["?Adaptive Subdivision", "Subdivision Rate=10.0 pixels", "-", "*Micropoly Displacement", "Displacement Rate=1.0 pixels", "?Displacement as Bump"]);
                }
            }
            "Global Illumination" => {
                if section(ui, "Ambient Light") {
                    dead(ui, &["Ambient Intensity=0.0 W/srm2", "Ambient Color=1.0   1.0   1.0"]);
                }
                if section(ui, "Indirect Illumination") {
                    any |= tick_row(ui, "Enable", &mut s.render.indirect);
                    dead(ui, &["Indirect Samples=64"]);
                    any |= int_row(ui, "Bounces", &mut s.render.bounces, 0, 16);
                    dead(ui, &["Range=0 m", "-", "^Indirect SSS=Indirect Affects SSS", "?Indirect Volumetrics"]);
                }
                if section(ui, "Environment Importance Sampling") {
                    dead(ui, &["?Enable", "Environment Samples=256"]);
                }
                if section(ui, "Irradiance Caching") {
                    dead(ui, &["?Enable", "^Irradiance Usage=First and Second Bounce", "Irradiance Samples=256", "-", "Irradiance Rate=2.5 pixels", "Ratio=6.0", "-", "?Walkthrough Mode"]);
                }
                if section(ui, "Caustics") {
                    dead(ui, &["?Direct Caustics", "Total Photons=100000", "Local Photons=32"]);
                }
            }
            _ => {
                if section(ui, "Progressive Rendering") {
                    dead(ui, &["Convergence Target=97.5 %", "Max Render Time=5.0"]);
                }
            }
        }
        any
    }
}
pub fn tick_row(ui: &mut Ui, label: &str, v: &mut bool) -> bool {
    row(ui, "", |ui, _| tickbox(ui, v, label)).changed()
}
/// One line of text in a light field.
pub fn text_in(ui: &mut Ui, r: Rect, label: &str, t: &mut String) -> bool {
    ui.painter().rect(r, 4.0, FIELD, Stroke::new(1.0, LINE), StrokeKind::Inside);
    let inner = Rect::from_min_max(r.min + vec2(4.0, 1.0), r.max - vec2(4.0, 1.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)), |ui| {
        let e = ui.add(egui::TextEdit::singleline(t).id_salt(label).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).desired_width(inner.width()).text_color(Color32::BLACK));
        e.changed()
    })
    .inner
}
fn effects(ui: &mut Ui, i: &mut Item, later: &mut Option<String>) -> bool {
    let What::Camera(c) = &mut i.what else { return false };
    let mut any = false;
    if section(ui, "Depth of Field") {
        any |= tick_row(ui, "Enable", &mut c.dof);
        ui.add_enabled_ui(c.dof, |ui| any |= num_row(ui, "Focus Distance", &mut c.focus, Unit::Dist, 0.001, 1e6));
        if push(ui, "Autofocus", c.dof) {
            *later = Some("focus".into());
        }
        any |= num_row(ui, "F-Stop", &mut c.fstop, Unit::Num, 0.1, 128.0);
        dead(ui, &["Iris Blades=0", "Iris Rotation=0.0 \u{b0}", "Edge Weighting=50.0 %"]);
    }
    if section(ui, "Motion Blur") {
        dead(ui, &["?Enable", "Blur Length=50.0 %", "Shutter Speed (1/s)=60.0", "Blur Offset=0.0 %"]);
    }
    if section(ui, "Stereoscopic") {
        dead(ui, &["?Enable", "^Stereo Eyes=Both", "^Stereo Composite=(none)", "Interocular Distance=65 mm", "Convergence Distance=2 m"]);
    }
    if section(ui, "Clipping Plane") {
        dead(ui, &["?Enable", "Clipping Distance=4 m"]);
    }
    any
}
fn env_form(ui: &mut Ui, e: &mut Env) -> bool {
    let mut any = false;
    if section(ui, "Environment") {
        any |= num_row(ui, "Intensity", &mut e.power, Unit::Glow, 0.0, 1000.0);
        groove(ui);
        any |= tick_row(ui, "Visible to Camera", &mut e.visible);
        dead(ui, &["*Visible to Indirect Rays", "*Visible to Reflection Rays", "*Visible to Refraction Rays", "LPE Label="]);
    }
    if section(ui, "Environment Material") {
        let mut g = e.gradient as usize;
        any |= list_row(ui, "Environment Type", &mut g, &["Constant", "4 Color Gradient"]);
        e.gradient = g == 1;
        any |= color_row(ui, "Zenith Color", &mut e.zenith);
        if e.gradient {
            any |= color_row(ui, "Sky Color", &mut e.sky);
            any |= color_row(ui, "Ground Color", &mut e.ground);
            any |= color_row(ui, "Nadir Color", &mut e.nadir);
            any |= num_row(ui, "Sky Exponent", &mut e.sky_exp, Unit::Num, 0.1, 64.0);
            any |= num_row(ui, "Ground Exponent", &mut e.ground_exp, Unit::Num, 0.1, 64.0);
        }
    }
    any
}
