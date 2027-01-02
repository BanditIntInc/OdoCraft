//! Window layout: menus, toolbox, forms, lists and the keyboard.
use crate::app::*;
use crate::cmds::Ext;
use crate::mesh::Mode;
use crate::subdiv::How;
use crate::tools::*;
use crate::view::{Look, Style as ViewStyle};
use crate::{io, render};
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Key, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use glam::Vec3;
use std::sync::atomic::Ordering::Relaxed;

pub const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
pub const WINDOW: Color32 = hex(0x484848);
pub const BUTTON: Color32 = hex(0x606060);
pub const HOVER: Color32 = hex(0x6c6c6c);
pub const EDGE: Color32 = hex(0x353535);
pub const PRESS: Color32 = hex(0xf89a2b);
pub const FIELD: Color32 = hex(0x9098a0);
const TREE: Color32 = hex(0x9098a0);
const TREE2: Color32 = hex(0x949ca4);
const ROW_ON: Color32 = hex(0x505860);
pub const ACCENT: Color32 = hex(0xffaa00);
pub const TEXT: Color32 = hex(0xcccccc);

pub fn theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    // The plain font of Windows; it is read from this computer, not shipped along.
    let mut f = egui::FontDefinitions::default();
    let usual = f.families[&egui::FontFamily::Proportional].clone();
    let dir = std::path::Path::new(&std::env::var_os("WINDIR").unwrap_or("C:/Windows".into())).join("Fonts");
    for (name, file, family) in [("plain", "tahoma.ttf", egui::FontFamily::Proportional), ("bold", "tahomabd.ttf", egui::FontFamily::Name("bold".into()))] {
        let mut l = usual.clone();
        if let Ok(d) = std::fs::read(dir.join(file)) {
            f.font_data.insert(name.into(), std::sync::Arc::new(egui::FontData::from_owned(d)));
            l.insert(0, name.into());
        }
        f.families.insert(family, l);
    }
    ctx.set_fonts(f);
    ctx.all_styles_mut(|s| {
        let r = CornerRadius::same(4);
        let v = &mut s.visuals;
        v.panel_fill = WINDOW;
        v.window_fill = WINDOW;
        v.window_stroke = Stroke::new(1.0, Color32::BLACK);
        v.window_corner_radius = CornerRadius::same(5);
        v.menu_corner_radius = CornerRadius::same(2);
        v.extreme_bg_color = FIELD;
        v.text_edit_bg_color = Some(FIELD);
        v.faint_bg_color = hex(0x4e4e4e);
        v.selection.bg_fill = hex(0xd7801a);
        v.selection.stroke = Stroke::new(1.0, Color32::BLACK);
        v.hyperlink_color = ACCENT;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, hex(0x282828));
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        for (w, c, t) in [
            (&mut v.widgets.inactive, BUTTON, hex(0xd8d8d8)),
            (&mut v.widgets.hovered, HOVER, Color32::WHITE),
            (&mut v.widgets.active, PRESS, Color32::BLACK),
            (&mut v.widgets.open, hex(0x545454), Color32::WHITE),
        ] {
            w.bg_fill = c;
            w.weak_bg_fill = c;
            w.bg_stroke = Stroke::new(1.0, EDGE);
            w.fg_stroke = Stroke::new(1.0, t);
            w.corner_radius = r;
            w.expansion = 0.0;
        }
        s.spacing.item_spacing = vec2(4.0, 3.0);
        s.spacing.button_padding = vec2(7.0, 2.0);
        s.spacing.interact_size.y = 20.0;
        s.spacing.menu_margin = egui::Margin::same(4);
        s.interaction.selectable_labels = false;
        for (t, f) in &mut s.text_styles {
            f.size = match t {
                egui::TextStyle::Heading => 14.0,
                egui::TextStyle::Small => 10.0,
                _ => 11.5,
            };
        }
    });
}

// ---------------------------------------------------------------- numbers with units

fn trim(v: f64, digits: usize) -> String {
    let s = format!("{v:.digits$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if s == "-0" { "0".into() } else { s }
}
/// The same with at least one digit after the point, as angles and percentages are written.
fn trim1(v: f64, digits: usize) -> String {
    let t = trim(v, digits);
    if t.contains('.') { t } else { t + ".0" }
}
pub fn length(v: f32) -> String {
    let a = v.abs();
    if a == 0.0 {
        "0 m".into()
    } else if a >= 0.99995 {
        format!("{} m", trim(v as f64, 4))
    } else if a >= 0.000_999_95 {
        format!("{} mm", trim(v as f64 * 1e3, 2))
    } else if a >= 1e-7 {
        format!("{} um", trim(v as f64 * 1e6, 2))
    } else {
        "0 m".into()
    }
}
pub fn parse_length(s: &str) -> Option<f64> {
    let t = s.trim().to_lowercase().replace(',', ".");
    let at = t.find(|c: char| c.is_alphabetic() || c == '"' || c == '\'' || c == 'µ').unwrap_or(t.len());
    let n: f64 = t[..at].trim().parse().ok()?;
    let k = match t[at..].trim() {
        "" | "m" => 1.0,
        "km" => 1e3,
        "cm" => 1e-2,
        "mm" => 1e-3,
        "um" | "µm" => 1e-6,
        "in" | "\"" => 0.0254,
        "ft" | "'" => 0.3048,
        _ => return None,
    };
    Some(n * k)
}

pub fn unit_text(v: f32, unit: Unit) -> String {
    match unit {
        Unit::Dist => length(v),
        Unit::Angle => format!("{:.1} \u{b0}", v),
        Unit::Pct => format!("{:.1} %", v * 100.0),
        Unit::Num => trim(v as f64, 4),
        Unit::Glow => format!("{} W/srm2", trim1(v as f64, 4)),
        Unit::Whole => format!("{}", v.round()),
    }
}
/// A light field with a number that can be dragged or typed, and two small arrows at its end.
pub fn number(ui: &mut Ui, v: &mut f32, unit: Unit, min: f32, max: f32, w: f32) -> egui::Response {
    let (r, _) = ui.allocate_exact_size(vec2(w, 19.0), Sense::hover());
    let can = ui.is_enabled();
    crate::deck::spin_at(ui, r, v, unit, can, 4.into(), (min, max))
}
/// Only the number, filling a place.
pub fn plain_number(ui: &mut Ui, v: &mut f32, unit: Unit, min: f32, max: f32, size: egui::Vec2) -> egui::Response {
    let speed = crate::deck::step_of(*v, unit);
    let d = egui::DragValue::new(v).speed(speed).range(min..=max);
    let d = match unit {
        Unit::Dist => d.custom_formatter(|v, _| length(v as f32)).custom_parser(parse_length),
        Unit::Angle => d.custom_formatter(|v, _| format!("{} °", trim1(v, 4))).custom_parser(|s| s.trim().trim_end_matches(['°', ' ']).replace(',', ".").parse().ok()),
        Unit::Pct => d.custom_formatter(|v, _| format!("{} %", trim1(v * 100.0, 2))).custom_parser(|s| {
            s.trim().trim_end_matches(['%', ' ']).replace(',', ".").parse::<f64>().ok().map(|v| v / 100.0)
        }),
        Unit::Glow => d.custom_formatter(|v, _| format!("{} W/srm2", trim1(v, 4))).custom_parser(|s| s.split(['W', 'w']).next()?.trim().replace(',', ".").parse().ok()),
        Unit::Num => d.custom_formatter(|v, _| trim(v, 4)),
        Unit::Whole => d.max_decimals(0),
    };
    let at = ui.allocate_exact_size(size, Sense::hover()).0;
    field(ui, size.x, |ui| {
        ui.spacing_mut().interact_size = size;
        ui.spacing_mut().button_padding = vec2(6.0, 0.0);
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
        ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::NONE;
        ui.visuals_mut().widgets.active.bg_stroke = Stroke::NONE;
        ui.scope_builder(egui::UiBuilder::new().max_rect(at).layout(Layout::left_to_right(Align::Center).with_main_align(Align::Min)), |ui| ui.add(d)).inner
    })
}
/// Input fields are light with dark text.
pub fn field<R>(ui: &mut Ui, _w: f32, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        for (w, c) in [(&mut v.widgets.inactive, FIELD), (&mut v.widgets.hovered, hex(0xa0a8b0)), (&mut v.widgets.active, hex(0xb4bcc4))] {
            w.bg_fill = c;
            w.weak_bg_fill = c;
            w.fg_stroke.color = Color32::BLACK;
        }
        v.override_text_color = Some(Color32::BLACK);
        f(ui)
    })
    .inner
}
pub fn row<R>(ui: &mut Ui, label: &str, f: impl FnOnce(&mut Ui, f32) -> R) -> R {
    let all = ui.available_rect_before_wrap();
    let tall = ui.scope(|ui| {
        let (r, _) = crate::props::line(ui, label, 19.0, false);
        let r = crate::props::after_ring(ui, r);
        let place = Rect::from_min_max(r.min, Pos2::new(r.right(), r.bottom()));
        let x = ui.scope_builder(egui::UiBuilder::new().max_rect(place).layout(Layout::left_to_right(Align::Center)), |ui| f(ui, place.width()));
        (x.inner, x.response.rect.bottom() - r.bottom())
    });
    // Fields that are higher than one line push the next ones down.
    if tall.inner.1 > 0.5 {
        ui.allocate_space(vec2(all.width(), tall.inner.1));
    }
    tall.inner.0
}
pub fn num_row(ui: &mut Ui, label: &str, v: &mut f32, unit: Unit, min: f32, max: f32) -> bool {
    row(ui, label, |ui, w| number(ui, v, unit, min, max, w)).changed()
}
pub fn color_row(ui: &mut Ui, label: &str, c: &mut [f32; 3]) -> bool {
    let (r, _) = crate::props::line(ui, label, 18.0, false);
    let r = crate::props::after_ring(ui, r);
    crate::props::color_in(ui, r, label, c)
}
pub fn heading(ui: &mut Ui, t: &str) {
    ui.add_space(4.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
    ui.painter().rect_filled(r, 2.0, hex(0x3c3c3c));
    ui.painter().text(r.left_center() + vec2(7.0, 0.0), Align2::LEFT_CENTER, t, FontId::proportional(11.5), hex(0xe0e0e0));
    ui.add_space(2.0);
}

/// A heading with a small triangle that folds its buttons away. True while they are shown.
pub fn section(ui: &mut Ui, t: &str) -> bool {
    section_from(ui, t, false)
}
/// The same; `folded` is how it starts.
pub fn section_from(ui: &mut Ui, t: &str, folded: bool) -> bool {
    if t.is_empty() {
        ui.add_space(3.0);
        return true;
    }
    ui.add_space(1.0);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::click());
    let id = egui::Id::unique(("shut", t));
    let mut shut = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(folded);
    if resp.clicked() {
        shut = !shut;
        ui.data_mut(|d| d.insert_temp(id, shut));
    }
    let p = ui.painter();
    p.rect_filled(r, 4.0, hex(0x3e3e3e));
    let c = r.left_center() + vec2(9.0, 0.0);
    let l = if shut { [vec2(-2.5, -4.0), vec2(3.5, 0.0), vec2(-2.5, 4.0)] } else { [vec2(-4.0, -2.5), vec2(4.0, -2.5), vec2(0.0, 3.5)] };
    p.add(egui::Shape::convex_polygon(l.map(|d| c + d).to_vec(), if resp.hovered() { hex(0xa0a0a0) } else { hex(0x747474) }, Stroke::NONE));
    p.text(r.left_center() + vec2(18.0, 0.0), Align2::LEFT_CENTER, t, FontId::proportional(11.5), TEXT);
    ui.add_space(1.0);
    !shut
}
/// A row of joined buttons of equal width: name, lit, and whether it shows its picture, its word, or both.
/// Gives back the answers in the same order.
pub fn joined(ui: &mut Ui, l: &[(String, bool)], look: Look3, h: f32) -> Vec<egui::Response> {
    joined_in(ui, l, look, h, &Joint { dim: vec![], tri: vec![], ends: (true, true) })
}
/// Which buttons of a row are greyed out or hold more tools, and whether the row ends above and below.
pub struct Joint {
    pub dim: Vec<bool>,
    pub tri: Vec<bool>,
    pub ends: (bool, bool),
}
pub fn joined_in(ui: &mut Ui, l: &[(String, bool)], look: Look3, h: f32, how: &Joint) -> Vec<egui::Response> {
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let n = l.len();
    let w = all.width() / n as f32;
    let id = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    let mut out = vec![];
    let (up, low) = (if how.ends.0 { 5 } else { 0 }, if how.ends.1 { 5 } else { 0 });
    ui.painter().rect_filled(all, CornerRadius { nw: up, ne: up, sw: low, se: low }, BUTTON);
    for (i, (name, on)) in l.iter().enumerate() {
        let r = Rect::from_min_size(all.min + vec2(i as f32 * w, 0.0), vec2(w, h));
        let resp = ui.interact(r, id.with((i, name)), Sense::click());
        let (first, last) = (i == 0, i + 1 == n);
        let round = CornerRadius { nw: if first { up } else { 0 }, sw: if first { low } else { 0 }, ne: if last { up } else { 0 }, se: if last { low } else { 0 } };
        let dim = how.dim.get(i) == Some(&true);
        let lit = *on || resp.is_pointer_button_down_on();
        let fill = if lit { PRESS } else if resp.hovered() { HOVER } else { BUTTON };
        if fill != BUTTON {
            ui.painter().rect_filled(r, round, fill);
        }
        if i > 0 {
            ui.painter().vline(r.left(), r.y_range().shrink(1.0), Stroke::new(1.0, hex(0x4a4a4a)));
        }
        let text = if lit { Color32::BLACK } else if dim { hex(0x8a8a8a) } else if resp.hovered() { Color32::WHITE } else { hex(0xd0d0d0) };
        let word = name.trim_start_matches('~');
        // Pictures without an own drawing fall back to the word.
        let pic = look != Look3::Word && crate::icons::has(name);
        let side = (h - 5.0).min(w - 4.0);
        let mut left = r.left() + 5.0;
        if pic {
            let at = if look == Look3::Both { Rect::from_min_size(r.min + vec2(3.0, 0.0), vec2(side, h)) } else { r };
            let mut p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
            if dim {
                p.multiply_opacity(0.38);
            }
            crate::icons::show(&p, at, side, name);
            left = at.right() + 4.0;
        }
        if !pic || look == Look3::Both {
            let room = r.right() - 3.0 - left;
            let mut size = 11.5;
            let mut g = ui.painter().layout_no_wrap(word.into(), FontId::proportional(size), text);
            while g.size().x > room && size > 8.0 {
                size -= 0.5;
                g = ui.painter().layout_no_wrap(word.into(), FontId::proportional(size), text);
            }
            let x = if pic { left } else { r.center().x - g.size().x * 0.5 };
            ui.painter().with_clip_rect(r.intersect(ui.clip_rect())).galley(Pos2::new(x, r.center().y - g.size().y * 0.5), g, text);
        }
        if how.tri.get(i) == Some(&true) {
            crate::desk::corner(ui.painter(), r);
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, word));
        out.push(resp);
    }
    ui.painter().rect_stroke(all, CornerRadius { nw: up, ne: up, sw: low, se: low }, Stroke::new(1.0, hex(0x303030)), StrokeKind::Inside);
    out
}
#[derive(Clone, Copy, PartialEq)]
pub enum Look3 {
    Picture,
    Word,
    Both,
}
/// Splits a number of buttons into rows of at most five, the shorter rows first.
pub fn rows(n: usize) -> Vec<usize> {
    let r = n.div_ceil(5).max(1);
    (0..r).map(|i| n / r + usize::from(i >= r - n % r)).collect()
}

impl App {
    pub fn on(&self, c: Cmd) -> bool {
        match c {
            Cmd::Tool(k) => self.sess.as_ref().is_some_and(|s| s.kind == k && s.name.is_none()),
            Cmd::Preset(i) => self.sess.as_ref().is_some_and(|s| s.name == Some(crate::extra::PRESETS[i].name)),
            Cmd::X(Ext::Constrain) => self.constrain,
            Cmd::X(Ext::Lazy) => self.how.lazy,
            Cmd::X(Ext::ShowVerts) => self.show_verts,
            Cmd::X(Ext::Sculpt) => self.paint.brush.is_some() && !matches!(self.left, crate::shelf::LeftTab::Sculpt | crate::shelf::LeftTab::Paint | crate::shelf::LeftTab::Weights),
            Cmd::X(Ext::CondTool) => self.how.way == Some(crate::select::Way::Loop),
            Cmd::X(Ext::CoplanarTool) => self.how.way == Some(crate::select::Way::Coplanar),
            Cmd::X(Ext::FallPick(3)) => self.lasso && self.how.fall == 3,
            Cmd::X(Ext::FallPick(k)) => self.how.way == Some(crate::select::Way::Fall(k)),
            Cmd::X(Ext::Checker) => self.checker,
            Cmd::X(Ext::Dims) => self.dims,
            Cmd::X(Ext::Play) => self.playing,
            Cmd::Mode(m) => self.mode == m,
            _ => false,
        }
    }
    /// Runs a command, asking first when unsaved work would be lost.
    pub fn act(&mut self, c: Cmd) {
        if matches!(c, Cmd::New | Cmd::Open | Cmd::Quit) && self.dirty {
            self.ask = Some(c);
        } else {
            self.run(c);
        }
    }

    /// Lays the falloff over the present selection.
    pub fn fall_fit(&mut self, axis: usize) {
        let Some(m) = self.scene.mesh() else { return };
        // Selecting by a falloff changes the selection, so it goes by the whole mesh.
        let v = if matches!(self.how.way, Some(crate::select::Way::Fall(_))) { (0..m.pos.len() as u32).collect() } else { m.work_verts(self.mode) };
        let (a, b) = m.bounds(&v).unwrap_or((Vec3::splat(-0.5), Vec3::splat(0.5)));
        let f = &mut self.falloff;
        let c = (a + b) * 0.5;
        f.axis = axis;
        (f.start, f.end) = (c, c);
        f.start[axis] = b[axis];
        f.end[axis] = a[axis];
        if f.start == f.end {
            f.start[axis] += 0.5;
        }
        f.center = c;
        f.size = ((b - a) * 0.5).max(Vec3::splat(1e-3)) * if f.kind == Fall::Radial { 1.2 } else { 1.0 };
        f.reach = ((b - a).length() * 0.25).max(1e-3);
        f.noise = ((b - a).length() * 0.15).max(1e-3);
    }

    pub fn tool_form(&mut self, ui: &mut Ui) {
        let Some(s) = self.sess.clone() else { return };
        heading(ui, &format!("Tool Properties: {}", s.title()));
        if s.kind == Kind::Text {
            let mut t = s.text.clone();
            let r = row(ui, "Text", |ui, w| field(ui, w, |ui| ui.add_sized([w, 19.0], egui::TextEdit::singleline(&mut t))));
            if r.changed() {
                if s.applied {
                    self.remember_once("Text");
                }
                self.text = t.clone();
                self.sess.as_mut().unwrap().text = t;
                self.refresh();
            }
        }
        if s.kind.is_measure() {
            ui.label(RichText::new(self.measure(&s.pts).unwrap_or("Nothing measured yet".into())).color(ACCENT));
        } else if s.kind.is_pen() && !s.kind.is_sketch() {
            ui.horizontal(|ui| {
                ui.label(format!("{} points", s.pts.len()));
                if ui.add_enabled(!s.pts.is_empty(), egui::Button::new("Remove Last")).clicked() {
                    self.begin();
                    self.sess.as_mut().unwrap().pts.pop();
                    self.refresh();
                }
            });
        }
        let mut change: Option<(&'static str, f32)> = None;
        for a in &s.params.0 {
            // Settings of the other sphere modes would only confuse.
            if s.kind == Kind::Sphere {
                let globe = s.params.u("mode") == 0;
                if matches!(a.key, "sides" | "segs" | "axis") && !globe || a.key == "order" && globe {
                    continue;
                }
            }
            match a.val {
                Val::F(v) => {
                    let mut v = v;
                    if num_row(ui, a.label, &mut v, a.unit, a.min, a.max) {
                        change = Some((a.key, v));
                    }
                }
                Val::I(v) => {
                    let (was, mut v) = (v, v);
                    let mut f = v as f32;
                    num_row(ui, a.label, &mut f, Unit::Whole, a.min, a.max);
                    v = f.round() as _;
                    if f.round() != f32::from(was as i16) {
                        change = Some((a.key, v as f32));
                    }
                }
                Val::B(v) => {
                    let mut v = v;
                    let c = row(ui, "", |ui, _| crate::props::tickbox(ui, &mut v, a.label));
                    if c.changed() {
                        change = Some((a.key, v as u8 as f32));
                    }
                }
                Val::C(v) => {
                    let mut n = v;
                    crate::props::list_row(ui, a.label, &mut n, a.choices);
                    if n != v {
                        change = Some((a.key, n as f32));
                    }
                }
            }
        }
        if let Some((key, v)) = change {
            let name = format!("{} {key}", s.title());
            if !s.applied || self.last_edit.1 != name || self.now - self.last_edit.0 > 0.6 {
                self.begin();
            }
            self.last_edit = (self.now, name);
            if let Some(s) = &mut self.sess {
                s.params.set(key, v);
            }
            self.refresh();
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 8.0) / 3.0;
            if chip(ui, "Apply", false, vec2(w, 22.0)).on_hover_text("Apply once more, on top of the present result").clicked() {
                self.run(Cmd::Apply);
            }
            if chip(ui, "Reset", false, vec2(w, 22.0)).on_hover_text(key_names("Back to the starting values (Ctrl+D)")).clicked() {
                self.run(Cmd::Reset);
            }
            if chip(ui, "Done", false, vec2(w, 22.0)).on_hover_text("Finish and put the tool away (Q)").clicked() {
                self.run(Cmd::Drop);
            }
        });
        ui.add_space(3.0);
        ui.label(RichText::new(key_names(s.kind.hint())).color(hex(0x9a9a9a)).size(11.0));
        if s.kind.is_deform() && self.falloff.kind != Fall::None && s.kind != Kind::SoftDrag {
            self.fall_form(ui);
        }
    }

    pub fn fall_form(&mut self, ui: &mut Ui) {
        let mut f = self.falloff.clone();
        heading(ui, &format!("{} Falloff", f.kind.label()));
        row(ui, "Shape Preset", |ui, w| {
            egui::ComboBox::from_id_salt("shape").width(w).selected_text(SHAPES[f.shape]).show_ui(ui, |ui| {
                SHAPES.iter().enumerate().for_each(|(i, n)| {
                    ui.selectable_value(&mut f.shape, i, *n);
                });
            });
        });
        if f.shape == 4 {
            num_row(ui, "In", &mut f.fin, Unit::Pct, -4.0, 4.0);
            num_row(ui, "Out", &mut f.fout, Unit::Pct, -4.0, 4.0);
        }
        let big = 1e6;
        let three = |ui: &mut Ui, n: &str, v: &mut Vec3| {
            for i in 0..3 {
                num_row(ui, &format!("{n} {}", ["X", "Y", "Z"][i]), &mut v[i], Unit::Dist, -big, big);
            }
        };
        match f.kind {
            Fall::Linear => {
                three(ui, "Start", &mut f.start);
                three(ui, "End", &mut f.end);
                row(ui, "", |ui, _| crate::props::tickbox(ui, &mut f.symmetric, "Symmetric"));
            }
            Fall::Radial | Fall::Cylinder => {
                three(ui, "Center", &mut f.center);
                three(ui, "Size", &mut f.size);
            }
            Fall::Screen => {
                num_row(ui, "Radius (pixels)", &mut f.radius, Unit::Num, 1.0, 4000.0);
            }
            Fall::Noise => {
                num_row(ui, "Scale", &mut f.noise, Unit::Dist, 1e-4, big);
            }
            Fall::Selection => {
                let mut s = f.steps as f32;
                num_row(ui, "Steps", &mut s, Unit::Num, 1.0, 100.0);
                f.steps = s.round() as i32;
            }
            Fall::Soft => {
                num_row(ui, "Radius", &mut f.reach, Unit::Dist, 1e-4, big);
            }
            Fall::None => {}
        }
        let changed = f != self.falloff;
        self.falloff = f;
        if matches!(self.falloff.kind, Fall::Linear | Fall::Radial | Fall::Cylinder) {
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 12.0) / 4.0;
                for (i, n) in ["Auto X", "Auto Y", "Auto Z"].iter().enumerate() {
                    if chip(ui, n, false, vec2(w, 20.0)).on_hover_text("Fit to the selection along this axis").clicked() {
                        self.fall_fit(i);
                        self.refresh();
                    }
                }
                if chip(ui, "Reverse", false, vec2(w, 20.0)).clicked() {
                    let f = &mut self.falloff;
                    std::mem::swap(&mut f.start, &mut f.end);
                    self.refresh();
                }
            });
        }
        if changed {
            self.refresh();
        }
    }

    pub fn drop_tool_if_other(&mut self, l: &[u32]) {
        if let Some(s) = &self.sess
            && l.last() != Some(&s.item)
            && self.mode != Mode::Item
        {
            self.drop_tool();
        }
    }

    fn windows(&mut self, ctx: &egui::Context) {
        // ---- finished picture
        if self.show_render {
            let mut open = true;
            let mut again = false;
            let mut note = None;
            egui::Window::new("Render").open(&mut open).default_pos([340.0, 110.0]).resizable(true).default_size([740.0, 540.0]).show(ctx, |ui| {
                let Some(j) = &self.job else { return };
                let s = &j.shared;
                let done = s.done.load(Relaxed);
                if done > 0 && self.job_tex.as_ref().is_none_or(|t| t.0 != done) {
                    let img = egui::ColorImage::from_rgba_unmultiplied([s.w, s.h], &j.picture(self.out.filter(|o| *o < s.outs.len()).unwrap_or(j.main())));
                    match &mut self.job_tex {
                        Some(t) => {
                            t.1.set(img, Default::default());
                            t.0 = done;
                        }
                        None => self.job_tex = Some((done, ctx.load_texture("render", img, Default::default()))),
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("Render Again").clicked() {
                        again = true;
                    }
                    let run = !s.finished.load(Relaxed);
                    if ui.add_enabled(run, egui::Button::new("Stop")).clicked() {
                        j.stop();
                    }
                    if ui.add_enabled(done > 0, egui::Button::new("Save Image...")).clicked()
                        && let Some(p) = crate::io::FileDialog::new().add_filter("PNG image", &["png"]).set_file_name("Render.png").save_file()
                    {
                        note = Some(match render::save_png(&p, s.w, s.h, &j.picture(self.out.filter(|o| *o < s.outs.len()).unwrap_or(j.main()))) {
                            Ok(()) => (format!("Saved {}", p.file_name().unwrap_or_default().to_string_lossy()), false),
                            Err(e) => (format!("Could not save the picture: {e}"), true),
                        });
                    }
                    ui.add(egui::ProgressBar::new(done as f32 / s.total as f32).desired_width(180.0).fill(hex(0xd7801a)).text(format!("{done} / {}", s.total)));
                    if run {
                        ui.label(format!("{} s", j.began.elapsed().as_secs()));
                    }
                    if s.outs.len() > 1 {
                        let old = self.out.filter(|o| *o < s.outs.len()).unwrap_or(j.main());
                        let mut now = old;
                        egui::ComboBox::from_id_salt("output").width(170.0).selected_text(&s.outs[now].0).show_ui(ui, |ui| {
                            for (i, o) in s.outs.iter().enumerate().rev() {
                                ui.selectable_value(&mut now, i, &o.0);
                            }
                        });
                        if now != old {
                            self.out = Some(now);
                            // Shows the same dots through the other output.
                            if let Some(t) = &mut self.job_tex {
                                t.0 = 0;
                            }
                        }
                    }
                });
                let room = ui.available_size().max(vec2(120.0, 90.0));
                let k = (room.x / s.w as f32).min(room.y / s.h as f32);
                let size = vec2(s.w as f32 * k, s.h as f32 * k);
                match &self.job_tex {
                    Some(t) => {
                        ui.image((t.1.id(), size));
                    }
                    None => {
                        ui.allocate_ui(size, |ui| ui.centered_and_justified(|ui| ui.label("Preparing...")));
                    }
                }
            });
            if let Some(n) = note {
                self.note = n;
            }
            if again {
                self.render();
            }
            if !open {
                self.show_render = false;
                self.job = None;
                self.job_tex = None;
            }
        }
        self.pick_window(ctx);
        // ---- unsaved work
        if let Some(c) = self.ask {
            egui::Window::new("Unsaved Changes").anchor(Align2::CENTER_CENTER, [0.0, -40.0]).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.label("This scene has changes that are not saved yet.");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() && self.save(false) {
                        self.ask = None;
                        self.run(c);
                    }
                    if ui.button("Don't Save").clicked() {
                        self.ask = None;
                        self.dirty = false;
                        self.run(c);
                    }
                    if ui.button("Cancel").clicked() {
                        self.ask = None;
                    }
                });
            });
        }
        // ---- help
        let mut open = self.show_help;
        egui::Window::new("Mouse and Keyboard").open(&mut open).default_pos([360.0, 100.0]).resizable(false).show(ctx, |ui| {
            egui::Grid::new("help").num_columns(2).spacing([24.0, 4.0]).show(ui, |ui| {
                for (a, b) in [
                    ("Alt + left drag", "Turn the view"),
                    ("Alt + Shift + left drag", "Move the view"),
                    ("Mouse wheel, Ctrl + Alt + left drag", "Zoom"),
                    ("A, Shift + A", "Fit everything, fit the selection"),
                    ("1 2 3 4 5", "Vertices, edges, polygons, materials, items"),
                    ("Click or drag", "Select; Shift adds, Ctrl takes away"),
                    ("Double-click", "Select the loop or the connected part"),
                    ("Right drag, middle drag", "Lasso, lasso through the model"),
                    ("W E R Y", "Move, rotate, scale, all three"),
                    ("B, Shift + X, Z", "Bevel, extrude, extend edges"),
                    ("Alt + C, Shift + C", "Loop slice, slice"),
                    ("Tab", "Smooth subdivision surface on or off"),
                    ("Shift + click with a tool", "Start the tool again on the result"),
                    ("X", "Snap to the grid"),
                    ("Space, Shift + Space", "Vertices, edges, polygons in turn; items and back"),
                    ("Alt + A S D Z F W X E", "The point tools work around"),
                    ("Delete, Backspace", "Delete; remove and close the gap"),
                    ("Q, Space or Esc with a tool", "Put the tool away"),
                    ("Ctrl + Z, Ctrl + Shift + Z", "Undo, redo"),
                    ("F9, F10, F8", "Render through the camera, render this view, preview"),
                    ("K", "Set a key for the selected items"),
                    ("[ and ] with a brush", "Smaller or larger brush"),
                    ("Ctrl, Shift with a brush", "The other way round, smooth"),
                    ("Num 0", "One or four views"),
                ] {
                    ui.label(RichText::new(key_names(a)).color(ACCENT));
                    ui.label(key_names(b));
                    ui.end_row();
                }
            });
        });
        self.show_help = open;
        let mut open = self.show_about;
        if open && self.logo.is_none()
            && let Ok(i) = eframe::icon_data::from_png_bytes(crate::LOGO)
        {
            let img = egui::ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba);
            self.logo = Some(ctx.load_texture("logo", img, egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear))));
        }
        egui::Window::new("About OdoCraft").open(&mut open).default_pos([420.0, 200.0]).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.set_width(330.0);
            ui.horizontal(|ui| {
                if let Some(t) = &self.logo {
                    ui.add(egui::Image::new(t).fit_to_exact_size(egui::vec2(96.0, 96.0)));
                    ui.add_space(8.0);
                }
                ui.vertical(|ui| {
                    ui.add_space(26.0);
                    ui.label(RichText::new("OdoCraft").size(22.0).color(ACCENT));
                    ui.label(concat!("Version ", env!("CARGO_PKG_VERSION")));
                });
            });
            ui.add_space(6.0);
            ui.label("A free, open source program for building, painting, animating and picturing 3D models. It carries on a way of working that many people learned to love.");
            ui.add_space(6.0);
            ui.label("Names shown in grey are not built yet, or need something to be selected first.");
        });
        self.show_about = open;
    }

    // ------------------------------------------------------------ keyboard
    pub fn keys(&mut self, input: &mut egui::RawInput) {
        use Kind as K;
        let mut todo = vec![];
        let mut keep = vec![];
        for e in std::mem::take(&mut input.events) {
            if self.tree_key(&e) {
                continue;
            }
            let c = match &e {
                egui::Event::Copy => Some(Cmd::Copy),
                egui::Event::Cut => Some(Cmd::Cut),
                egui::Event::Paste(_) => Some(Cmd::Paste),
                egui::Event::Key { key, pressed: true, modifiers: m, .. } => {
                    let pad = numpad(*key);
                    // Cmd on a Mac, Ctrl elsewhere. On a Mac the Ctrl key is one of its own, so it is no plain key either.
                    let free = !m.command && !m.ctrl;
                    let plain = free && !m.alt;
                    let (s, only) = (m.shift, plain && !m.shift);
                    let bevel = match self.mode.comp() {
                        Mode::Vert => K::VertBevel,
                        Mode::Edge => K::EdgeBevel,
                        _ => K::PolyBevel,
                    };
                    let items = self.item_mode();
                    match key {
                        Key::Num0 if pad => Some(Cmd::Quad),
                        Key::Num1 if pad => Some(Cmd::Look(Look::Top)),
                        Key::Num2 if pad => Some(Cmd::Look(Look::Front)),
                        Key::Num3 if pad => Some(Cmd::Look(Look::Right)),
                        Key::Period if pad => Some(Cmd::Look(Look::Perspective)),
                        Key::Num4 | Key::Num5 | Key::Num7 if pad => {
                            self.views[self.focus_view].style = match key {
                                Key::Num4 => ViewStyle::Shaded,
                                Key::Num5 => ViewStyle::Default,
                                _ => ViewStyle::Wire,
                            };
                            None
                        }
                        // Points that tools work around.
                        Key::A | Key::S | Key::D | Key::Z | Key::F | Key::W | Key::X | Key::E if m.alt && free && !s => {
                            self.menu_do(match key {
                                Key::A => "act Automatic",
                                Key::S => "act Selection",
                                Key::D => "act Selection Center Auto Axis",
                                Key::Z => "act Element",
                                Key::F => "act Screen",
                                Key::W => "act Origin",
                                Key::X => "act Local",
                                _ => "act Pivot",
                            });
                            None
                        }
                        Key::W if m.command => Some(Cmd::New),
                        Key::I if m.command => Some(Cmd::X(Ext::TexLoad)),
                        Key::L if m.command => Some(Cmd::Connect),
                        Key::P if m.command => Some(Cmd::X(Ext::CurveClose)),
                        Key::V if m.alt => Some(Cmd::X(Ext::SpinQuad)),
                        Key::B if m.alt => Some(Cmd::Tool(K::SketchExtrude)),
                        Key::O if s && plain => Some(Cmd::X(Ext::CurveOpen)),
                        Key::D if s && plain => Some(Cmd::X(Ext::Ask(crate::forms::Form::Subdivide))),
                        Key::G if only => Some(Cmd::Tool(K::EdgeSlice)),
                        Key::Tab if s && plain => Some(Cmd::Subd),
                        Key::F10 => Some(Cmd::X(Ext::RenderView)),
                        Key::F8 => {
                            self.preview = !self.preview;
                            None
                        }
                        Key::Num1 | Key::Num2 | Key::Num3 if m.alt => {
                            Some(Cmd::Convert(match key { Key::Num1 => Mode::Vert, Key::Num2 => Mode::Edge, _ => Mode::Poly }))
                        }
                        Key::Num0 if m.alt => Some(Cmd::Quad),
                        Key::Num1 if only => Some(Cmd::Mode(Mode::Vert)),
                        Key::Num2 if only => Some(Cmd::Mode(Mode::Edge)),
                        Key::Num3 if only => Some(Cmd::Mode(Mode::Poly)),
                        Key::Num4 if only => Some(Cmd::Mode(Mode::Mat)),
                        Key::Num5 if only => Some(Cmd::Mode(Mode::Item)),
                        Key::W if only => Some(Cmd::Tool(K::Move)),
                        Key::E if only => Some(Cmd::Tool(K::Rotate)),
                        Key::R if plain => Some(Cmd::Tool(if s { K::UScale } else { K::Scale })),
                        Key::Y if s && plain => Some(Cmd::preset("Flex")),
                        Key::Y if only => Some(Cmd::Tool(K::Transform)),
                        Key::T if only => Some(Cmd::Tool(K::ElementMove)),
                        Key::T if m.command => Some(Cmd::Tool(K::SoftDrag)),
                        Key::E if m.command => Some(Cmd::Tool(K::Bend)),
                        Key::T if s => Some(Cmd::Triple),
                        Key::B if only => Some(Cmd::Tool(bevel)),
                        Key::B if s => Some(Cmd::Tool(K::PolyBevel)),
                        Key::X if only => {
                            self.snap = !self.snap;
                            self.say(if self.snap { "Snapping on" } else { "Snapping off" });
                            None
                        }
                        Key::X if s && plain => Some(Cmd::Tool(K::Extrude)),
                        Key::Z if only => Some(Cmd::Tool(K::EdgeExtend)),
                        Key::Z if m.command => Some(if s { Cmd::Redo } else { Cmd::Undo }),
                        Key::Y if m.command => Some(Cmd::Redo),
                        Key::F if only => Some(if items { Cmd::FitSel } else { Cmd::Flip }),
                        Key::F if s => Some(Cmd::Tool(K::SmoothShift)),
                        Key::S if m.command => Some(if s { Cmd::SaveAs } else { Cmd::Save }),
                        Key::S if only => Some(Cmd::Tool(K::Slide)),
                        Key::C if m.alt => Some(Cmd::Tool(K::LoopSlice)),
                        Key::C if s && plain => Some(Cmd::Tool(K::Slice)),
                        Key::V if only => Some(Cmd::Spin),
                        Key::V if s && plain => Some(Cmd::Tool(K::Mirror)),
                        Key::L if m.alt => Some(Cmd::Ring),
                        Key::L if only => Some(Cmd::Loop),
                        Key::L if s => Some(Cmd::Tool(K::RadialSweep)),
                        Key::D if m.command => Some(if items { Cmd::Duplicate } else { Cmd::Reset }),
                        Key::D if only => Some(Cmd::Subdivide(How::Sds)),
                        Key::Tab if only => Some(Cmd::Subd),
                        Key::P if only => Some(if items { Cmd::Parent } else { Cmd::MakePoly }),
                        Key::P if s && items => Some(Cmd::Unparent),
                        Key::M if only => Some(Cmd::Material),
                        Key::N if m.command => Some(Cmd::New),
                        Key::N if only => Some(Cmd::NewMesh),
                        Key::O if m.command => Some(Cmd::Open),
                        // On a Mac the system takes Cmd+H to hide the program, so this stays with Ctrl there.
                        Key::H if !free => Some(Cmd::HideSwap),
                        Key::H if plain => Some(if s { Cmd::HideRest } else { Cmd::Hide }),
                        Key::U if only => Some(Cmd::Unhide),
                        Key::OpenBracket | Key::CloseBracket if only && self.paint.brush.is_some() => {
                            self.paint.size = (self.paint.size * if *key == Key::OpenBracket { 0.85 } else { 1.18 }).clamp(1.0, 1000.0);
                            None
                        }
                        Key::K if only => Some(Cmd::X(Ext::Key(0))),
                        Key::OpenBracket if only => Some(Cmd::Invert),
                        Key::CloseBracket if only => Some(Cmd::Connected),
                        Key::ArrowUp if s => Some(Cmd::Grow),
                        Key::ArrowDown if s => Some(Cmd::Shrink),
                        Key::ArrowRight if only => Some(Cmd::LoopNext),
                        Key::ArrowLeft if only => Some(Cmd::LoopPrev),
                        Key::A if plain => Some(if s { Cmd::FitSel } else { Cmd::Fit }),
                        Key::Period | Key::Comma if only => {
                            self.views[self.focus_view].dist *= if *key == Key::Period { 0.8 } else { 1.25 };
                            None
                        }
                        Key::Delete => Some(Cmd::Delete),
                        Key::Backspace => Some(if m.command { Cmd::Collapse } else if items { Cmd::Delete } else { Cmd::Remove }),
                        Key::Q | Key::Enter if only => Some(Cmd::Drop),
                        Key::Space if plain => Some(Cmd::X(if s { Ext::ItemMode } else { Ext::NextMode })),
                        Key::OpenBracket | Key::OpenCurlyBracket if s && plain => Some(Cmd::X(Ext::InvertConnected)),
                        Key::CloseBracket | Key::CloseCurlyBracket if s && plain => Some(Cmd::X(Ext::CloseLoop)),
                        Key::ArrowUp if only => Some(Cmd::X(Ext::More)),
                        Key::ArrowDown if only => Some(Cmd::X(Ext::Less)),
                        Key::G if s && plain => Some(Cmd::X(Ext::Between)),
                        Key::A if s && m.alt && free => Some(Cmd::SelAll),
                        Key::Escape => Some(if self.sess.is_some() { Cmd::Drop } else { Cmd::SelNone }),
                        Key::F9 => Some(Cmd::Render),
                        Key::F1 => {
                            self.show_help = true;
                            None
                        }
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some(c) = c {
                todo.push(c);
            }
            // These keys would otherwise walk through the buttons.
            let nav = matches!(&e, egui::Event::Key { key: Key::Tab | Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown | Key::Space | Key::Enter, .. });
            if !nav {
                keep.push(e);
            }
        }
        input.events = keep;
        // Undoing in the middle of a drag would pull the ground away from it.
        if !matches!(self.drag, crate::viewport::Drag::None) {
            return;
        }
        for c in todo {
            if c == Cmd::Copy || c == Cmd::Cut {
                self.ctx.copy_text("OdoCraft mesh".into());
            }
            self.act(c);
        }
    }

    pub fn frame(&mut self, ui: &mut Ui) {
        let t = ui.input(|i| i.time);
        let dt = (t - self.now) as f32;
        self.now = t;
        self.tick(dt);
        self.scene.settle();
        self.tree.over &= self.tree_shown();
        let ctx = ui.ctx().clone();
        let fill = |c: Color32, x: i8, y: i8| egui::Frame::new().fill(c).inner_margin(egui::Margin::symmetric(x, y));
        egui::Panel::top("menu").exact_size(20.0).show_separator_line(false).frame(fill(WINDOW, 3, 0)).show(ui, |ui| self.menus(ui));
        egui::Panel::top("shelves").exact_size(21.0).show_separator_line(false).frame(fill(hex(0x202020), 0, 0)).show(ui, |ui| self.shelf_bar(ui));
        self.page(ui);
        self.palettes(&ctx);
        self.windows(&ctx);
        // Files can be dropped onto the window.
        let drop = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(p) = drop {
            if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
                return self.load_texture(&p);
            }
            let scene = io::ours(&p);
            let empty = self.scene.items.iter().all(|i| i.mesh().is_none_or(|m| m.pos.is_empty()));
            let add = match self.desk.on_drop {
                1 => false,
                2 => true,
                _ => !(empty || scene && !self.dirty),
            };
            self.open_path(p, add);
        }
    }
}

/// A flat push button that stays lit while its tool or tab is active.
pub fn chip(ui: &mut Ui, t: &str, on: bool, size: egui::Vec2) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let (fill, text) = if on || resp.is_pointer_button_down_on() {
        (PRESS, Color32::BLACK)
    } else if resp.hovered() {
        (HOVER, Color32::WHITE)
    } else {
        (BUTTON, hex(0xd8d8d8))
    };
    let p = ui.painter();
    p.rect(r, 4.0, fill, Stroke::new(1.0, EDGE), StrokeKind::Inside);
    if !t.is_empty() {
        let mut size = 11.5;
        while size > 8.0 && p.layout_no_wrap(t.into(), FontId::proportional(size), text).size().x > r.width() - 5.0 {
            size -= 0.5;
        }
        p.with_clip_rect(r.intersect(ui.clip_rect())).text(r.center(), Align2::CENTER_CENTER, t, FontId::proportional(size), text);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t));
    resp
}
pub fn list_row(ui: &mut Ui, n: usize, on: bool) -> (Rect, egui::Response) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
    let c = if on { ROW_ON } else if resp.hovered() { hex(0xa0a8b0) } else if n % 2 == 0 { TREE } else { TREE2 };
    ui.painter().rect_filled(r, 0.0, c);
    (r, resp)
}

/// Is this number key pressed on the number pad?
#[cfg(windows)]
fn numpad(k: Key) -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetAsyncKeyState(key: i32) -> i16;
    }
    let code = match k {
        Key::Num0 => 0x60,
        Key::Num1 => 0x61,
        Key::Num2 => 0x62,
        Key::Num3 => 0x63,
        Key::Num4 => 0x64,
        Key::Num5 => 0x65,
        Key::Num7 => 0x67,
        Key::Period => 0x6e,
        _ => return false,
    };
    // Reads the state of one key and touches no memory.
    unsafe { GetAsyncKeyState(code) < 0 }
}
#[cfg(not(windows))]
fn numpad(_: Key) -> bool {
    false
}

#[cfg(test)]
thread_local! {
    /// Lets a test see what a Mac would show.
    pub static MAC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
fn on_mac() -> bool {
    #[cfg(test)]
    if MAC.get() {
        return true;
    }
    cfg!(target_os = "macos")
}
/// A text that names keys, with the names they have on this system: Ctrl is Cmd on a Mac, and Alt is Option.
pub fn key_names(t: &str) -> String {
    if !on_mac() {
        return t.into();
    }
    t.split_inclusive(|c: char| !c.is_alphanumeric())
        .map(|w| {
            let n = w.trim_end_matches(|c: char| !c.is_alphanumeric());
            let to = match n {
                "Ctrl" => "Cmd",
                "Alt" => "Option",
                _ => n,
            };
            format!("{to}{}", &w[n.len()..])
        })
        .collect()
}
