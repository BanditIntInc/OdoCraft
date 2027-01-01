//! The Deform tab: large rows with picture and name, some of them holding more tools behind their corner.
use crate::app::*;
use crate::cmds::Ext;
use crate::tools::Kind as K;
use crate::ui::*;
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Popup, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, vec2};

/// Tools that share one row, first those of this tab, then those of the Duplicate tab. The one used last is shown.
pub fn shared() -> Vec<Vec<Cmd>> {
    use Cmd::Tool as T;
    let p = Cmd::preset;
    let mut l = vec![
        vec![T(K::SoftDrag), p("Soft Move"), p("Shear")],
        vec![T(K::Smooth), T(K::Jitter), T(K::Quantize)],
        vec![p("Soft Selection Move"), p("Soft Selection Rotate"), p("Soft Selection Scale"), p("Soft Selection Transform")],
        vec![p("Bulge"), p("Flare")],
    ];
    l.extend(crate::dup::shared());
    l.extend(crate::rows::shared());
    l
}
/// One row of the tab: a tool, or the number of a shared row.
#[derive(Clone, Copy)]
pub enum Row {
    One(Cmd),
    Some(usize),
    /// Something the original has here and this program does not: its name and a picture.
    No(&'static str, &'static str),
}
/// The groups of the tab from top to bottom.
pub fn rows() -> Vec<(&'static str, Vec<Row>)> {
    use Row::*;
    let t = |k| One(Cmd::Tool(k));
    let p = |n| One(Cmd::preset(n));
    vec![
        ("Move Tools", vec![t(K::ElementMove), t(K::ElementPush), p("Flex"), Some(0), Some(1), Some(2)]),
        ("Rotate Tools", vec![p("Twist"), t(K::Bend), p("Vortex"), p("Swirl")]),
        ("Scale Tools", vec![t(K::Push), One(Cmd::X(Ext::Sculpt)), p("Taper"), Some(3)]),
        ("Align Tools", vec![t(K::RadialAlign), t(K::LinearAlign), t(K::QuickAlign), t(K::GroundAlign)]),
        ("Commands", vec![One(Cmd::X(Ext::RelaxAsk))]),
    ]
}
/// The same as a plain list of commands.
pub fn all() -> Vec<(&'static str, Vec<Cmd>)> {
    rows().into_iter().map(|(n, l)| (n, flat(l))).collect()
}
pub fn flat(l: Vec<Row>) -> Vec<Cmd> {
    let s = shared();
    let one = |r| match r {
        Row::One(c) => vec![c],
        Row::Some(i) => s[i].clone(),
        Row::No(..) => vec![],
    };
    l.into_iter().flat_map(one).collect()
}

const HIGH: f32 = 34.0;

impl App {
    /// The tool of a shared row that was used comes to the front.
    pub fn bring_up(&mut self, c: Cmd) {
        for (i, l) in shared().iter().enumerate() {
            if let Some(k) = l.iter().position(|x| *x == c) {
                self.front[i] = k;
            }
        }
    }
    /// Draws a tab of wide rows.
    pub fn wide_tab(&mut self, ui: &mut Ui, rows: Vec<(&'static str, Vec<Row>)>, go: &mut Option<Cmd>) {
        let shared = shared();
        let mine = crate::rows::mine(self.left);
        let (mut small, mut shut) = (false, false);
        for (name, l) in rows {
            if mine && !matches!(name, "" | "~") {
                small = crate::rows::low(name);
            }
            // Folding a group away takes the blocks below it along.
            if mine && shut && matches!(name, "" | "~") {
                continue;
            }
            if name == "~" {
            } else if name.is_empty() {
                // Only a groove.
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover());
                ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, hex(0x303030)));
                ui.painter().hline(r.x_range(), r.center().y + 1.0, Stroke::new(1.0, hex(0x6a6a6a)));
            } else {
                shut = !section(ui, name);
                if shut {
                    continue;
                }
            }
            if name == "Center" && mine {
                let l = flat(l);
                let names: Vec<(String, bool)> = l.iter().map(|c| (crate::rows::shown(self.left, *c).unwrap_or("").to_string(), false)).collect();
                let dim = l.iter().map(|c| !self.usable(*c)).collect();
                for ((i, r), c) in joined_in(ui, &names, Look3::Word, 24.0, &Joint { dim, tri: vec![], ends: (true, true) }).into_iter().enumerate().zip(l) {
                    // With Alt two axes at once.
                    let two = ui.input(|i| i.modifiers.alt) && i < 3;
                    let r = r.on_hover_text(if i < 3 { format!("Center {}; with Alt {}", names[i].0, ["XY", "YZ", "ZX"][i]) } else { "Center on all three axes".into() });
                    if r.clicked() {
                        *go = Some(if two { Cmd::X(Ext::Center2(i)) } else { c });
                    }
                }
                continue;
            }
            ui.spacing_mut().item_spacing.y = 3.0;
            let pair = name == "Align Tools";
            let n = if pair { 2 } else { l.len() };
            let high = if name == "Commands" || small { 22.0 } else { HIGH };
            let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), high * n as f32), Sense::hover());
            ui.painter().rect_filled(all, 5.0, BUTTON);
            for (i, r) in l[..n].iter().enumerate() {
                let at = Rect::from_min_size(all.min + vec2(0.0, i as f32 * high), vec2(all.width(), high));
                self.wide(ui, at, *r, &shared, (i == 0, i + 1 == n), go);
            }
            ui.painter().rect_stroke(all, 5.0, Stroke::new(1.0, hex(0x303030)), StrokeKind::Inside);
            if pair {
                let l: Vec<Cmd> = l[2..].iter().filter_map(|r| if let Row::One(c) = r { Some(*c) } else { None }).collect();
                self.buttons_row(ui, &l, Look3::Both, 23.0, (true, true), go);
            }
        }
    }
    fn wide(&mut self, ui: &mut Ui, r: Rect, row: Row, shared: &[Vec<Cmd>], (top, low): (bool, bool), go: &mut Option<Cmd>) {
        let (c, more) = match row {
            Row::One(c) => (c, &[][..]),
            Row::Some(i) => (shared[i][self.front[i].min(shared[i].len() - 1)], &shared[i][..]),
            Row::No(name, pic) => return missing(ui, r, name, pic, (top, low)),
        };
        let full = c.label();
        let tab = self.left;
        let other = crate::rows::shown(tab, c);
        let name = match c {
            _ if other.is_some() => other.unwrap(),
            Cmd::Tool(K::RadialAlign) => "Radial",
            Cmd::Tool(K::LinearAlign) => "Linear",
            Cmd::Tool(K::Paste) => "Paste",
            _ => &full,
        };
        let resp = ui.interact(r, ui.scope_id().with(("wide", &full)), Sense::click());
        let dim = !self.usable(c);
        let lit = self.on(c) && c != Cmd::X(Ext::ShowVerts) || resp.is_pointer_button_down_on();
        let fill = if lit { PRESS } else if resp.hovered() { HOVER } else { BUTTON };
        let p = ui.painter_at(r);
        let (a, b) = (if top { 5 } else { 0 }, if low { 5 } else { 0 });
        p.rect_filled(r, CornerRadius { nw: a, ne: a, sw: b, se: b }, fill);
        if !top {
            p.hline(r.x_range(), r.top(), Stroke::new(1.0, hex(0x484848)));
        }
        let ink = if lit { Color32::BLACK } else if dim { hex(0x8a8a8a) } else if resp.hovered() { Color32::WHITE } else { hex(0xe0e0e0) };
        let low = r.height() < 30.0;
        let art = crate::icons::stand_in(&full);
        let check = c == Cmd::X(Ext::ShowVerts);
        let pic = crate::icons::has(art) && !check && (!low || !crate::rows::mine(tab) || crate::rows::pictured(c));
        if check {
            let b = Rect::from_center_size(Pos2::new(r.left() + 11.0, r.center().y), vec2(16.0, 16.0));
            p.rect(b, 4.0, if self.show_verts { PRESS } else { hex(0x4c4c4c) }, Stroke::new(1.0, hex(0x303030)), StrokeKind::Inside);
            if self.show_verts {
                let c = b.center();
                p.line(vec![c + vec2(-4.0, 0.0), c + vec2(-1.0, 3.5), c + vec2(4.0, -4.0)], Stroke::new(2.0, Color32::BLACK));
            }
        }
        let x = r.left() + if !low { 36.0 } else { 23.0 };
        p.text(Pos2::new(x, r.center().y), Align2::LEFT_CENTER, name, FontId::proportional(11.5), ink);
        // The rows of the original name no key for Soft Drag, though Ctrl+T starts it.
        let key = if c == Cmd::Tool(K::SoftDrag) { String::new() } else { c.key().replace('+', "-") };
        p.text(Pos2::new(r.right() - 5.0, r.center().y), Align2::RIGHT_CENTER, key, FontId::proportional(11.5), if lit { Color32::BLACK } else { hex(0x8a8a8a) });
        if !more.is_empty() {
            crate::desk::corner(&p, r);
        }
        if pic {
            let (w, size) = if low { (18.0, 20.0) } else { (30.0, 29.0) };
            let show = if dim { crate::icons::show_dim } else { crate::icons::show };
            show(&p, Rect::from_min_size(r.min + vec2(3.0, 0.0), vec2(w, r.height())), size, art);
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        if !more.is_empty() {
            // Wide enough to be reached beside a scroll bar.
            let small = Rect::from_min_max(r.right_top() - vec2(44.0, 0.0), r.max);
            let t = ui.interact(small, resp.id.with("more"), Sense::click());
            t.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("More like {name}")));
            let mut list = |ui: &mut Ui| {
                ui.set_min_width(170.0);
                for m in more {
                    if ui.selectable_label(*m == c, crate::rows::shown(tab, *m).map_or_else(|| m.label(), |n| n.to_string())).clicked() {
                        *go = Some(*m);
                        ui.close();
                    }
                }
            };
            Popup::menu(&t).show(&mut list);
            resp.context_menu(&mut list);
        }
        let resp = resp.on_hover_ui(|ui| {
            ui.label(RichText::new(&full).strong());
            if !c.about().is_empty() {
                ui.label(c.about());
            }
            if !more.is_empty() {
                ui.label("The corner holds more of this kind");
            }
        });
        if resp.clicked() {
            *go = Some(c);
        }
    }
}
/// A row for something that is still missing here.
fn missing(ui: &mut Ui, r: Rect, name: &str, pic: &str, (top, _): (bool, bool)) {
    let resp = ui.interact(r, ui.scope_id().with(("missing", name)), Sense::hover());
    let p = ui.painter_at(r);
    if !top {
        p.hline(r.x_range(), r.top(), Stroke::new(1.0, hex(0x484848)));
    }
    let low = r.height() < 30.0;
    if crate::icons::has(pic) && !low {
        crate::icons::show_dim(&p, Rect::from_min_size(r.min + vec2(3.0, 0.0), vec2(30.0, r.height())), 29.0, pic);
    }
    p.text(Pos2::new(r.left() + if low { 23.0 } else { 36.0 }, r.center().y), Align2::LEFT_CENTER, name, FontId::proportional(11.5), hex(0x7c7c7c));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, false, name));
    resp.on_hover_text(crate::forms::NOT_YET);
}
