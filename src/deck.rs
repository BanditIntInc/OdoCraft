//! The time bar: ruler, range, transport buttons, the track with all keys, and the blocks below the
//! view of the Animate layout. Places and sizes are for a window 1913 wide and scale from there.
use crate::anim::EASES;
use crate::app::*;
use crate::cmds::Ext;
use crate::desk::{DARK, FAINT, LIGHT, font, glyph};
use crate::kits::picture;
use crate::scene::*;
use crate::shelf::Shelf;
use crate::tools::*;
use crate::ui::*;
use eframe::egui::{self, Align2, Color32, CornerRadius, Popup, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, vec2};
use glam::Vec3;

/// Height of ruler, range and one row of buttons.
pub const LOW: f32 = 81.0;
/// The same with the track and the three rows of the Animate layout.
pub const FULL: f32 = 197.0;
/// The windows that can float above the view.
pub const PALETTES: [&str; 9] = ["Items", "Groups", "Channels", "Shading", "Item Properties", "Tools", "Images", "Vertex Maps", "Statistics"];
pub const AUTO: [&str; 3] = ["Off", "Animated", "All"];
const LINE: Color32 = hex(0x303030);
const SEAM: Color32 = hex(0x484848);

pub struct Deck {
    /// The curves below the view.
    pub graph: bool,
    /// The lists beside the Animate view.
    pub side: bool,
    /// Dragging in the view moves through time.
    pub scrub: bool,
    /// The way of the selected items is drawn, and a dot for every frame on it.
    pub path: bool,
    pub chart: bool,
    pub backwards: bool,
    pub open: [bool; 9],
    pub actor: Option<u32>,
    pub pose: usize,
    /// The three round switches of the track.
    icr: [bool; 3],
    grab: Option<Grab>,
    /// Where the pointer meets the work plane.
    pub at: Vec3,
}
#[derive(Clone, Copy)]
pub enum Grab {
    Keys(f32),
    Left,
    Right,
    Both(f32, f32, f32),
}
impl Default for Deck {
    fn default() -> Self {
        Deck { graph: false, side: false, scrub: false, path: false, chart: false, backwards: false, open: [false; 9], actor: None, pose: 0, icr: [false, true, true], grab: None, at: Vec3::ZERO }
    }
}

// ---------------------------------------------------------------- buttons at a given place

pub struct Knob<'a> {
    pub name: &'a str,
    pub pic: &'a str,
    pub text: &'a str,
    pub on: bool,
    pub can: bool,
    /// There is a list behind it.
    pub menu: bool,
}
pub fn knob<'a>(name: &'a str, pic: &'a str) -> Knob<'a> {
    Knob { name, pic, text: "", on: false, can: true, menu: false }
}
impl<'a> Knob<'a> {
    pub fn text(mut self, t: &'a str) -> Self {
        self.text = t;
        self
    }
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    pub fn can(mut self, can: bool) -> Self {
        self.can = can;
        self
    }
    pub fn menu(mut self) -> Self {
        self.menu = true;
        self
    }
}
/// Joined buttons of equal size that fill a rectangle, beside or below each other.
pub fn knobs(ui: &mut Ui, all: Rect, l: &[Knob], down: bool) -> Vec<Response> {
    let n = l.len() as f32;
    let p = ui.painter().clone();
    p.rect_filled(all, 5.0, BUTTON);
    let mut out = vec![];
    for (i, k) in l.iter().enumerate() {
        let (w, h) = if down { (all.width(), all.height() / n) } else { (all.width() / n, all.height()) };
        let r = Rect::from_min_size(all.min + if down { vec2(0.0, h * i as f32) } else { vec2(w * i as f32, 0.0) }, vec2(w, h));
        let (first, last) = (i == 0, i + 1 == l.len());
        let c = |a: bool| if a { 5 } else { 0 };
        let round = if down {
            CornerRadius { nw: c(first), ne: c(first), sw: c(last), se: c(last) }
        } else {
            CornerRadius { nw: c(first), sw: c(first), ne: c(last), se: c(last) }
        };
        let resp = ui.interact(r, ui.scope_id().with(("knob", k.name)), Sense::click());
        let lit = k.on || k.can && resp.is_pointer_button_down_on();
        if lit || k.can && resp.hovered() {
            p.rect_filled(r, round, if lit { PRESS } else { HOVER });
        }
        if i > 0 {
            if down { p.hline(r.x_range(), r.top(), Stroke::new(1.0, SEAM)) } else { p.vline(r.left(), r.y_range().shrink(1.0), Stroke::new(1.0, SEAM)) };
        }
        let col = if lit { Color32::BLACK } else if !k.can { FAINT } else if resp.hovered() { Color32::WHITE } else { TEXT };
        let clip = p.with_clip_rect(r.intersect(ui.clip_rect()));
        if k.text.is_empty() {
            picture(&clip, r, (r.height() - 2.0).clamp(20.0, 30.0), k.pic, !k.can);
        } else {
            let mut x = r.left() + 6.0;
            if !k.pic.is_empty() {
                picture(&clip, Rect::from_min_size(r.min + vec2(2.0, 0.0), vec2(20.0, r.height())), 20.0, k.pic, !k.can);
                x = r.left() + 23.0;
            }
            let g = clip.layout_no_wrap(k.text.into(), font(11.5), col);
            if k.pic.is_empty() {
                x = r.center().x - g.size().x * 0.5;
            }
            clip.galley(Pos2::new(x, r.center().y - g.size().y * 0.5), g, col);
        }
        if k.menu {
            crate::desk::corner(&p, r);
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, k.can, k.name));
        out.push(resp.on_hover_text(if k.can { k.name.to_string() } else { format!("{}: {}", k.name, crate::forms::NOT_YET) }));
    }
    p.rect_stroke(all, 5.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
    out
}
/// A list that opens on a click: what is chosen, and a small triangle.
pub fn combo(ui: &mut Ui, r: Rect, name: &str, shown: &str, can: bool) -> Response {
    let resp = ui.interact(r, ui.scope_id().with(("combo", name)), Sense::click());
    let p = ui.painter_at(r);
    p.rect(r, 5.0, if can && resp.hovered() { HOVER } else { BUTTON }, Stroke::new(1.0, LINE), StrokeKind::Inside);
    let c = if can { TEXT } else { hex(0x8a8a8a) };
    p.text(r.center() - vec2(6.0, 0.0), Align2::CENTER_CENTER, shown, font(11.5), c);
    glyph(&p, Pos2::new(r.right() - 10.0, r.center().y), "down", if can { hex(0xb8b8b8) } else { hex(0x7a7a7a) }, 0.75);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, can, name));
    resp.on_hover_text(name)
}
/// A light number field with the two small arrows at its end; the arrows can be dragged too.
pub fn spin(ui: &mut Ui, r: Rect, v: &mut f32, unit: Unit, can: bool) -> bool {
    spin_in(ui, r, v, unit, can, 4.into(), (-1e6, 1e6))
}
pub fn spin_in(ui: &mut Ui, r: Rect, v: &mut f32, unit: Unit, can: bool, round: CornerRadius, span: (f32, f32)) -> bool {
    spin_at(ui, r, v, unit, can, round, span).changed()
}
pub fn spin_at(ui: &mut Ui, r: Rect, v: &mut f32, unit: Unit, can: bool, round: CornerRadius, span: (f32, f32)) -> Response {
    let arrows = Rect::from_min_max(Pos2::new(r.right() - 14.0, r.top()), r.max);
    let p = ui.painter().clone();
    p.rect_filled(r, round, if can { FIELD } else { hex(0x757c84) });
    let b = Rect::from_min_max(r.min, Pos2::new(arrows.left(), r.bottom())).shrink(1.0);
    let mut resp = if can {
        ui.scope_builder(egui::UiBuilder::new().max_rect(b), |ui| plain_number(ui, v, unit, span.0, span.1, b.size())).inner
    } else {
        p.with_clip_rect(b.intersect(ui.clip_rect())).text(Pos2::new(r.left() + 7.0, r.center().y), Align2::LEFT_CENTER, unit_text(*v, unit), font(11.5), hex(0x50565c));
        ui.interact(b, ui.scope_id().with(("still", r.left() as i32, r.top() as i32)), Sense::hover())
    };
    let a = ui.interact(arrows, ui.scope_id().with(("arrows", r.left() as i32, r.top() as i32)), Sense::drag());
    if can && a.dragged() {
        let mut by = a.drag_delta().x * step_of(*v, unit);
        if unit == Unit::Whole {
            // Parts of a step add up until they make a whole one.
            let sum = ui.data(|d| d.get_temp::<f32>(a.id)).filter(|_| !a.drag_started()).unwrap_or(0.0) + by;
            by = sum.trunc();
            ui.data_mut(|d| d.insert_temp(a.id, sum - by));
        }
        if by != 0.0 {
            *v = (*v + by).clamp(span.0, span.1);
            resp.mark_changed();
        }
    }
    let m = arrows.center();
    let col = if can { hex(0xd0d4d8) } else { hex(0x8a9096) };
    p.vline(arrows.left(), r.y_range().shrink(1.0), Stroke::new(1.0, hex(0x6c747c)));
    for s in [-1.0, 1.0] {
        p.add(Shape::convex_polygon(vec![m + vec2(6.0 * s, 0.0), m + vec2(1.5 * s, -5.0), m + vec2(1.5 * s, 5.0)], col, Stroke::new(0.8, hex(0x707880))));
    }
    p.rect_stroke(r, round, Stroke::new(1.0, LINE), StrokeKind::Inside);
    resp
}

/// Where a track, the ruler and the range have their first and last frame.
struct Scale {
    x0: f32,
    x1: f32,
    a: f32,
    b: f32,
}
impl Scale {
    fn x(&self, f: f32) -> f32 {
        self.x0 + (f - self.a) / (self.b - self.a).max(1.0) * (self.x1 - self.x0)
    }
    fn f(&self, x: f32) -> f32 {
        self.a + (x - self.x0) / (self.x1 - self.x0).max(1.0) * (self.b - self.a)
    }
}

impl App {
    /// The items whose keys the time bar shows: the selected ones, or else all.
    fn timed(&self) -> Vec<u32> {
        let l: Vec<u32> = self.scene.sel.clone();
        if l.is_empty() && !self.desk.deck.icr[0] { self.scene.items.iter().map(|i| i.id).collect() } else { l }
    }
    fn key_times(&self) -> Vec<f32> {
        let l = self.timed();
        let mut t: Vec<f32> = self.scene.items.iter().filter(|i| l.contains(&i.id)).flat_map(|i| &i.keys).flat_map(|k| k.keys.iter().map(|k| k.t)).collect();
        t.sort_by(f32::total_cmp);
        t.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        t
    }
    /// Changes one number of several items and keeps it as a key where that is wanted.
    pub fn put_chan(&mut self, l: &[u32], c: u8, v: f32, force: bool) {
        self.remember_once("Channel");
        let (t, ease, auto) = (self.scene.time.now.round(), self.ease, if force { 2 } else { self.autokey });
        for id in l {
            if let Some(i) = self.scene.get_mut(*id) {
                i.set_chan(c, v);
                i.auto(t, c..c + 1, ease, auto);
            }
        }
        self.scene.follow();
    }
    /// Sets the keys of one number at this frame, or takes them away.
    pub fn flip_key(&mut self, l: &[u32], c: u8) {
        self.remember("Key Channel");
        let (now, ease) = (self.scene.time.now.round(), self.ease);
        let here = l.iter().filter_map(|i| self.scene.get(*i)).any(|i| i.has_key(c, now));
        for id in l {
            let Some(i) = self.scene.get_mut(*id) else { continue };
            if here {
                i.keys.iter_mut().filter(|k| k.chan == c).for_each(|k| k.keys.retain(|k| (k.t - now).abs() >= 0.5));
                i.keys.retain(|k| !k.keys.is_empty());
            } else {
                i.key(now, c..c + 1, ease);
            }
        }
    }

    // ------------------------------------------------------------ the bar
    /// Ruler, range and one row of buttons: every layout but Animate.
    pub fn deck(&mut self, ui: &mut Ui) {
        let all = ui.max_rect();
        let p = ui.painter().clone();
        p.hline(all.x_range(), all.top() + 0.5, Stroke::new(1.0, LIGHT));
        let s = self.scale(all.left() + 32.0, all.right() - 33.0);
        self.ruler(ui, Rect::from_min_max(all.min + vec2(4.0, 8.0), Pos2::new(all.right() - 4.0, all.top() + 32.0)), &s, None);
        self.range(ui, Rect::from_min_max(Pos2::new(all.left() + 4.0, all.top() + 33.0), Pos2::new(all.right() - 4.0, all.top() + 46.0)));
        let y = all.top() + 51.0;
        p.hline(all.x_range(), y + 0.5, Stroke::new(1.0, LIGHT));
        // The row is 955 wide and stands in the middle.
        let k = (all.width() / 963.0).min(1.0);
        let left = all.left() + ((all.width() - 955.0) * 0.5).max(4.0);
        let x = |v: f32| left + (v - 144.0) * k;
        let r = |a: f32, b: f32| Rect::from_min_max(Pos2::new(x(a), y + 5.0), Pos2::new(x(b), y + 28.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(all).id_salt("row"), |ui| {
            let a = knobs(ui, r(144.0, 223.0), &[knob("Audio", "*note").text("Audio").menu()], false);
            self.deck_menu(&a[0], "Audio");
            if knobs(ui, r(226.0, 317.0), &[knob("Graph Editor", "*graph").text("Graph Editor").on(self.desk.deck.graph)], false)[0].clicked() {
                self.deck_do("Graph Editor");
            }
            self.transport(ui, &|a, b| r(a, b), true);
            self.row_of(ui, r(948.0, 1016.0), vec![knob("Key Position", "*movekey"), knob("Key Rotation", "*turnkey"), knob("Key Scale", "*sizekey")]);
            let a = knobs(ui, r(1020.0, 1099.0), &[knob("Time Settings", "*gear").text("Settings").menu()], false);
            self.deck_menu(&a[0], "Time Settings");
        });
        ui.allocate_rect(all, Sense::hover());
    }
    fn scale(&self, x0: f32, x1: f32) -> Scale {
        let (a, b) = self.scene.time.view();
        Scale { x0, x1, a, b }
    }
    fn row_of(&mut self, ui: &mut Ui, r: Rect, l: Vec<Knob<'static>>) {
        let hit = knobs(ui, r, &l, false).iter().position(|r| r.clicked()).filter(|i| l[*i].can).map(|i| l[i].name);
        if let Some(n) = hit {
            self.deck_do(n);
        }
    }
    /// The row from the list of automatic keys to the buttons for keys. `at` turns places in the row's own units into places on the screen.
    fn transport(&mut self, ui: &mut Ui, at: &dyn Fn(f32, f32) -> Rect, one_row: bool) {
        // The same buttons stand a little closer in the single row.
        let o = |a: f32, b: f32, c: f32, d: f32| if one_row { at(a, b) } else { at(c, d) };
        let r = combo(ui, o(320.0, 443.0, 339.0, 462.0), "Automatic Keys", AUTO[self.autokey.min(2) as usize], true);
        Popup::menu(&r).show(|ui| {
            ui.set_min_width(150.0);
            for (k, t) in ["Changes set no keys", "Changes set keys where there are keys already", "Every change sets keys"].into_iter().enumerate() {
                if ui.selectable_label(self.autokey as usize == k, AUTO[k]).on_hover_text(t).clicked() {
                    self.autokey = k as u8;
                    ui.close();
                }
            }
        });
        self.row_of(ui, o(446.0, 492.0, 465.0, 511.0), vec![knob("First Frame", "*first"), knob("Previous Frame", "*prev")]);
        let mut now = self.scene.time.now;
        if spin_frame(ui, o(495.0, 569.0, 514.0, 588.0), &mut now) {
            self.playing = false;
            self.scene.go_to(now.round());
        }
        self.row_of(ui, o(572.0, 618.0, 591.0, 637.0), vec![knob("Next Frame", "*next1"), knob("Last Frame", "*last")]);
        let a = knobs(ui, o(621.0, 700.0, 640.0, 719.0), &[knob("Play", if self.playing { "*stop" } else { "*play" }).text(if self.playing { "Stop" } else { "Play" }).on(self.playing).menu()], false);
        if a[0].clicked() {
            self.desk.deck.backwards = false;
            self.run(Cmd::X(Ext::Play));
        }
        a[0].context_menu(|ui| {
            for (n, back) in [("Play Forwards", false), ("Play Backwards", true)] {
                if ui.button(n).clicked() {
                    self.desk.deck.backwards = back;
                    self.playing = true;
                    ui.close();
                }
            }
        });
        knobs(ui, o(703.0, 726.0, 722.0, 745.0), &[knob("Cache Deformers", "*save3").can(false)], false);
        self.row_of(ui, o(729.0, 775.0, 748.0, 794.0), vec![knob("Take Out One Frame", "*clockup"), knob("Insert One Frame", "*clockdown")]);
        self.row_of(ui, o(778.0, 824.0, 797.0, 875.0), vec![knob("First Key", "*kfirst"), knob("Previous Key", "*kprev")]);
        let a = knobs(ui, o(827.0, 895.0, 878.0, 996.0), &[knob("Key Channels", "*curvekey"), knob("Key Animated", "*rec"), knob("Key Group", "*setkey").menu()], false);
        for (r, n) in a.iter().zip(["Key Channels", "Key Animated"]) {
            if r.clicked() {
                self.deck_do(n);
            }
        }
        self.deck_menu(&a[2], "Key Group");
        self.row_of(ui, o(899.0, 945.0, 998.0, 1076.0), vec![knob("Next Key", "*knext"), knob("Last Key", "*klast")]);
    }
    fn ruler(&mut self, ui: &mut Ui, r: Rect, s: &Scale, left: Option<f32>) {
        let resp = ui.interact(r, ui.scope_id().with("ruler"), Sense::click_and_drag());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, "Time Ruler"));
        if let (true, Some(q)) = (resp.is_pointer_button_down_on() || resp.dragged(), resp.interact_pointer_pos())
            && q.x >= left.unwrap_or(r.left())
        {
            self.playing = false;
            self.scene.go_to(s.f(q.x).round().clamp(s.a, s.b));
        }
        let p = ui.painter_at(r.expand(1.0));
        let round = if left.is_none() { CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 } } else { CornerRadius::ZERO };
        p.rect_filled(r, round, hex(0x828990));
        p.rect_filled(Rect::from_min_max(Pos2::new(s.x0, r.top()), Pos2::new(s.x1, r.bottom())), 0.0, FIELD);
        let one = (s.x1 - s.x0) / (s.b - s.a).max(1.0);
        let (big, small) = [(1.0, 1.0), (2.0, 1.0), (3.0, 1.0), (6.0, 1.0), (15.0, 3.0), (30.0, 6.0), (60.0, 12.0), (150.0, 30.0), (300.0, 60.0), (600.0, 120.0), (1500.0, 300.0)].into_iter().find(|b| b.0 * one >= 60.0).unwrap_or((6000.0, 1200.0));
        let ink = hex(0x3a4048);
        let mut f = (s.a / small).ceil() * small;
        while f <= s.b + 0.01 {
            let major = (f / big - (f / big).round()).abs() < 1e-3;
            p.vline(s.x(f), r.top()..=r.top() + if major { 7.0 } else { 3.5 }, Stroke::new(1.0, ink));
            if major {
                p.text(Pos2::new(s.x(f), r.top() + 15.0), Align2::CENTER_CENTER, f.round() as i64, font(11.0), ink);
            }
            f += small;
        }
        if left.is_none() {
            for t in self.key_times() {
                let c = Pos2::new(s.x(t), r.bottom() - 3.5);
                p.add(Shape::convex_polygon(vec![c - vec2(0.0, 3.5), c + vec2(3.0, 0.0), c + vec2(0.0, 3.5), c - vec2(3.0, 0.0)], hex(0xe8862c), Stroke::new(0.6, hex(0x503010))));
            }
        }
        // The present frame.
        let now = self.scene.time.now;
        let x = s.x(now);
        let t = p.layout_no_wrap(format!("{}", now.round() as i64), font(11.0), Color32::WHITE);
        let b = Rect::from_center_size(Pos2::new(x, r.top() + 15.0), t.size() + vec2(4.0, -2.0));
        p.rect_filled(b, 0.0, FIELD);
        p.galley(b.center() - t.size() * 0.5, t, Color32::WHITE);
        p.vline(x, r.top()..=r.top() + 8.0, Stroke::new(1.5, Color32::WHITE));
        p.rect_stroke(r.expand(0.5), round, Stroke::new(1.0, LINE), StrokeKind::Outside);
    }
    /// The bar that shows which part of the scene's time the ruler covers.
    fn range(&mut self, ui: &mut Ui, r: Rect) {
        let time = self.scene.time;
        let s = Scale { x0: r.left() + 18.0, x1: r.right() - 18.0, a: time.start, b: time.end };
        let (a, b) = time.view();
        let resp = ui.interact(r, ui.scope_id().with("range"), Sense::click_and_drag());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, "Time Range"));
        if resp.drag_started()
            && let Some(q) = ui.input(|i| i.pointer.press_origin())
        {
            let (da, db) = ((q.x - s.x(a)).abs(), (q.x - s.x(b)).abs());
            self.desk.deck.grab = Some(if da < 14.0 && da <= db { Grab::Left } else if db < 14.0 { Grab::Right } else { Grab::Both(s.f(q.x), a, b) });
        }
        if let (true, Some(q), Some(g)) = (resp.dragged(), resp.interact_pointer_pos(), self.desk.deck.grab) {
            let f = s.f(q.x).round();
            let (x, y) = pulled(g, f, &time);
            self.scene.time.span = (x > time.start || y < time.end).then_some((x, y));
        }
        if resp.drag_stopped() {
            self.desk.deck.grab = None;
        }
        if resp.double_clicked() {
            self.scene.time.span = None;
        }
        let p = ui.painter_at(r.expand(1.0));
        let round = CornerRadius { nw: 0, ne: 0, sw: 5, se: 5 };
        let (xa, xb) = (s.x(a), s.x(b));
        p.rect_filled(r, round, hex(0x525252));
        p.rect_filled(Rect::from_min_max(Pos2::new(if a <= time.start { r.left() } else { xa }, r.top()), Pos2::new(if b >= time.end { r.right() } else { xb }, r.bottom())), round, if resp.hovered() { hex(0x686868) } else { BUTTON });
        for x in [xa, xb] {
            p.vline(x, r.y_range(), Stroke::new(1.0, hex(0x484848)));
        }
        let t = |x: f32, a: Align2, v: f32| p.text(Pos2::new(x, r.center().y), a, v.round() as i64, font(11.0), hex(0x202020));
        t(xa + 4.0, Align2::LEFT_CENTER, a);
        t((xa + xb) * 0.5, Align2::CENTER_CENTER, b - a);
        t(xb - 4.0, Align2::RIGHT_CENTER, b);
        p.rect_stroke(r.expand(0.5), round, Stroke::new(1.0, LINE), StrokeKind::Outside);
        resp.on_hover_text("Drag the ends to show a part of the time, the middle to move along; double-click shows all");
    }
    /// The two blue rows above the ruler: every key of the shown items as one mark.
    fn track(&mut self, ui: &mut Ui, r: Rect, s: &Scale, cell: f32) {
        let mid = r.top() + 26.0;
        let (up, low) = (Rect::from_min_max(r.min, Pos2::new(r.right(), mid - 1.0)), Rect::from_min_max(Pos2::new(r.left(), mid), r.max));
        let p = ui.painter_at(r.expand(1.0));
        let round = CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 };
        p.rect_filled(r, round, LINE);
        p.rect_filled(up, round, hex(0x5a6570));
        p.rect_filled(low, 0.0, hex(0x57636f));
        if self.desk.deck.icr[2] {
            p.rect_filled(Rect::from_min_max(Pos2::new(s.x0, up.top()), Pos2::new(s.x1, up.bottom())), 0.0, hex(0x64707c));
        }
        let one = (s.x1 - s.x0) / (s.b - s.a).max(1.0);
        let big = [1.0, 2.0, 3.0, 6.0, 15.0, 30.0, 60.0, 150.0, 300.0, 600.0, 1500.0].into_iter().find(|b| b * one >= 60.0).unwrap_or(6000.0);
        let mut f = (s.a / big).ceil() * big;
        while f <= s.b + 0.01 {
            p.vline(s.x(f), up.y_range(), Stroke::new(1.0, hex(0x505c68)));
            f += big;
        }
        for t in [s.a, s.b, 0.0, self.scene.time.now] {
            if t >= s.a && t <= s.b {
                p.vline(s.x(t), r.y_range(), Stroke::new(1.0, Color32::BLACK));
            }
        }
        p.vline(cell, r.y_range(), Stroke::new(1.0, hex(0x303840)));
        p.text(Pos2::new(r.left() + 22.0, up.center().y), Align2::LEFT_CENTER, "Summary", font(11.5), hex(0xb0b8d8));
        for (i, (n, tip)) in [("i", "Only the selected items"), ("c", "Marks for the keys"), ("r", "The time outside the range is darker")].into_iter().enumerate() {
            let c = Pos2::new(cell - 59.0 + i as f32 * 18.0, up.center().y);
            let b = ui.interact(Rect::from_center_size(c, vec2(16.0, 16.0)), ui.scope_id().with(("icr", i)), Sense::click());
            let on = self.desk.deck.icr[i];
            p.circle(c, 6.6, if on { hex(0x383e44) } else { hex(0x6a747e) }, Stroke::new(1.0, if b.hovered() { Color32::WHITE } else { hex(0x8a949e) }));
            p.text(c, Align2::CENTER_CENTER, n, crate::desk::bold(10.5), if on { Color32::WHITE } else { hex(0x9aa4ae) });
            b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
            if b.on_hover_text(tip).clicked() {
                self.desk.deck.icr[i] = !on;
            }
        }
        picture(&p, Rect::from_center_size(Pos2::new(cell - 23.0, low.center().y), vec2(18.0, 16.0)), 18.0, "*clapper", false);
        let field = Rect::from_min_max(Pos2::new(cell + 1.0, r.top()), r.max);
        let resp = ui.interact(field, ui.scope_id().with("track"), Sense::click_and_drag());
        let times = self.key_times();
        if resp.drag_started()
            && let Some(q) = ui.input(|i| i.pointer.press_origin())
        {
            let near = times.iter().copied().filter(|t| (s.x(*t) - q.x).abs() < 7.0).min_by(|a, b| (s.x(*a) - q.x).abs().total_cmp(&(s.x(*b) - q.x).abs()));
            self.desk.deck.grab = near.map(Grab::Keys);
            if near.is_some() {
                self.remember("Move Keys");
            }
        }
        if let (true, Some(q)) = (resp.dragged(), resp.interact_pointer_pos()) {
            let f = s.f(q.x).round();
            match self.desk.deck.grab {
                Some(Grab::Keys(t)) => {
                    if (f - t).abs() > 0.4 && self.move_keys(t, f) {
                        self.desk.deck.grab = Some(Grab::Keys(f));
                    }
                }
                _ => self.scene.go_to(f.clamp(s.a, s.b)),
            }
        } else if resp.clicked()
            && let Some(q) = resp.interact_pointer_pos()
        {
            self.scene.go_to(s.f(q.x).round().clamp(s.a, s.b));
        }
        if resp.drag_stopped() {
            self.desk.deck.grab = None;
        }
        if self.desk.deck.icr[1] {
            for t in times.iter().filter(|t| **t >= s.a && **t <= s.b) {
                let c = Pos2::new(s.x(*t), up.center().y);
                p.add(Shape::convex_polygon(vec![c - vec2(0.0, 7.0), c + vec2(4.5, 0.0), c + vec2(0.0, 7.0), c - vec2(4.5, 0.0)], hex(0xf0a030), Stroke::new(1.0, hex(0x403010))));
            }
        }
        p.rect_stroke(r.expand(0.5), round, Stroke::new(1.0, LINE), StrokeKind::Outside);
    }
    /// Moves every shown key at one frame to another. False when one of them would land on another key.
    pub fn move_keys(&mut self, from: f32, to: f32) -> bool {
        let l = self.timed();
        let at = |t: f32, f: f32| (t - f).abs() < 0.5;
        let items = || self.scene.items.iter().filter(|i| l.contains(&i.id));
        if items().flat_map(|i| &i.keys).any(|k| k.keys.iter().any(|k| at(k.t, from)) && k.keys.iter().any(|k| at(k.t, to))) {
            return false;
        }
        for i in self.scene.items.iter_mut().filter(|i| l.contains(&i.id)) {
            for k in &mut i.keys {
                k.keys.iter_mut().filter(|k| at(k.t, from)).for_each(|k| k.t = to);
                k.keys.sort_by(|a, b| a.t.total_cmp(&b.t));
            }
        }
        let now = self.scene.time.now;
        self.scene.go_to(now);
        true
    }

    // ------------------------------------------------------------ the Animate layout
    /// Track, ruler and range over the whole width, and three rows of controls below.
    pub fn deck_full(&mut self, ui: &mut Ui) {
        let all = ui.max_rect();
        let p = ui.painter().clone();
        p.hline(all.x_range(), all.top() + 3.5, Stroke::new(1.0, LIGHT));
        let (a, b, t) = (all.left() + 4.0, all.right() - 4.0, all.top());
        // The sizes are meant for a window 1913 wide.
        let cell = a + (183.0 * (all.width() / 1913.0).sqrt()).max(150.0);
        let s = self.scale(cell, b - 15.0);
        self.track(ui, Rect::from_min_max(Pos2::new(a, t + 7.0), Pos2::new(b, t + 52.0)), &s, cell);
        self.ruler(ui, Rect::from_min_max(Pos2::new(a, t + 53.0), Pos2::new(b, t + 77.0)), &s, Some(cell));
        self.range(ui, Rect::from_min_max(Pos2::new(a, t + 78.0), Pos2::new(b, t + 91.0)));
        let y = t + 96.0;
        p.hline(all.x_range(), y + 0.5, Stroke::new(1.0, LIGHT));
        let k = (all.width() / 1617.0).clamp(0.74, 1.0);
        let wide = 1611.0 * k;
        let area = Rect::from_min_max(Pos2::new(all.left(), y + 1.0), all.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(area).id_salt("blocks"), |ui| {
            egui::ScrollArea::horizontal().id_salt("blocks").auto_shrink([false; 2]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(wide.max(area.width()), area.height()), Sense::hover());
                let left = r.left() + (r.width() - wide) * 0.5;
                self.blocks(ui, &|a, b, c, d| Rect::from_min_max(Pos2::new(left + (a - 153.0) * k, r.top() + c - 1.0), Pos2::new(left + (b - 153.0) * k, r.top() + d - 1.0)));
            });
        });
        ui.allocate_rect(all, Sense::hover());
    }
    fn blocks(&mut self, ui: &mut Ui, at: &dyn Fn(f32, f32, f32, f32) -> Rect) {
        let p = ui.painter().clone();
        // The ridges between the blocks and the rows.
        for x in [153.0, 287.0, 334.0, 1085.0, 1166.0, 1600.0, 1645.0, 1763.0] {
            let r = at(x, x, 0.0, 103.0);
            p.vline(r.left(), r.y_range(), Stroke::new(1.0, DARK));
            p.vline(r.left() + 1.0, r.y_range(), Stroke::new(1.0, LIGHT));
        }
        for (a, b) in [(335.0, 1085.0), (1167.0, 1600.0)] {
            for y in [34.0, 67.0] {
                let r = at(a, b, y, y);
                p.hline(r.x_range(), r.top(), Stroke::new(1.0, DARK));
                p.hline(r.x_range(), r.top() + 1.0, Stroke::new(1.0, LIGHT));
            }
        }
        let rows = [(6.0, 29.5), (39.5, 63.0), (73.5, 97.0)];
        // ---- spacing, parents, motion path, sound
        self.row_of(ui, at(158.0, 281.0, 6.0, 30.0), vec![knob("Spacing Chart", "*keyin").on(self.desk.deck.chart), knob("Inbetween Tool", "*keyout")]);
        let a = knobs(ui, at(158.0, 282.0, 32.0, 99.0), &[
            knob("Dynamic Parenting", "*parent").text("Dynamic Parenting").menu(),
            knob("Motion Path", "*way").text("Motion Path").menu().on(self.desk.deck.path),
            knob("Audio", "*note").text("Audio").menu(),
        ], true);
        for (r, n) in a.iter().zip(["Dynamic Parenting", "Motion Path", "Audio"]) {
            self.deck_menu(r, n);
        }
        // ---- time and pose tool
        let pose = self.sess.as_ref().is_some_and(|s| s.kind == Kind::Transform);
        let a = knobs(ui, at(293.0, 328.0, 5.0, 75.0), &[knob("Time Tool", "*timetool").on(self.desk.deck.scrub), knob("Pose Tool", "*posetool").on(pose)], true);
        if a[0].clicked() {
            self.desk.deck.scrub = !self.desk.deck.scrub;
            self.say(if self.desk.deck.scrub { "Drag sideways in the view to move through time" } else { "" });
        }
        if a[1].clicked() {
            self.run(if pose { Cmd::Drop } else { Cmd::Tool(Kind::Transform) });
        }
        // ---- transport and sets
        let (c, d) = rows[0];
        self.transport(ui, &|a, b| at(a, b, c, d), false);
        let (c, d) = rows[1];
        knobs(ui, at(339.0, 434.0, c, d), &[knob("Channel Sets", "*set").text("Channel Sets").menu().can(false)], false);
        combo(ui, at(433.0, 556.0, c, d), "Channel Set", "(none)", false);
        knobs(ui, at(559.0, 582.0, c, d), &[knob("Show Animated Channels", "*pair").can(false)], false);
        knobs(ui, at(771.0, 794.0, c, d), &[knob("Filter by Key Set", "*funnel2").can(false)], false);
        knobs(ui, at(797.0, 877.0, c, d), &[knob("Key Sets", "*keyset").text("Key Sets").menu().can(false)], false);
        combo(ui, at(876.0, 1000.0, c, d), "Key Set", "(none)", false);
        knobs(ui, at(999.0, 1078.0, c, d), &[knob("Key the Set", "*keyone").text("Key").can(false)], false);
        let (c, d) = rows[2];
        let a = knobs(ui, at(339.0, 432.0, c, d), &[knob("Actors", "*pose").text("Actors").menu()], false);
        self.deck_menu(&a[0], "Actors");
        let groups: Vec<(u32, String)> = self.scene.items.iter().filter(|i| matches!(i.what, What::Group)).map(|i| (i.id, i.name.clone())).collect();
        let now = groups.iter().find(|g| Some(g.0) == self.desk.deck.actor).map(|g| g.1.clone());
        let r = combo(ui, at(431.0, 554.0, c, d), "Actor", now.as_deref().unwrap_or("(none)"), !groups.is_empty());
        Popup::menu(&r).show(|ui| {
            ui.set_min_width(130.0);
            if ui.selectable_label(now.is_none(), "(none)").clicked() {
                self.desk.deck.actor = None;
                ui.close();
            }
            for (id, n) in &groups {
                if ui.selectable_label(Some(*id) == self.desk.deck.actor, n).clicked() {
                    self.desk.deck.actor = Some(*id);
                    self.pick_actor(*id);
                    ui.close();
                }
            }
        });
        knobs(ui, at(557.0, 637.0, c, d), &[knob("Actions", "*run").text("Actions").menu().can(false)], false);
        combo(ui, at(636.0, 760.0, c, d), "Action", "(none)", false);
        let a = knobs(ui, at(797.0, 877.0, c, d), &[knob("Poses", "*run").text("Poses").menu()], false);
        self.deck_menu(&a[0], "Poses");
        let poses: Vec<String> = self.scene.poses.iter().map(|p| p.name.clone()).collect();
        let r = combo(ui, at(876.0, 1000.0, c, d), "Pose", poses.get(self.desk.deck.pose).map_or("(none)", |n| n), !poses.is_empty());
        Popup::menu(&r).show(|ui| {
            ui.set_min_width(130.0);
            for (k, n) in poses.iter().enumerate() {
                if ui.selectable_label(k == self.desk.deck.pose, n).clicked() {
                    self.desk.deck.pose = k;
                    ui.close();
                }
            }
        });
        if knobs(ui, at(999.0, 1078.0, c, d), &[knob("Set Pose", "*setpose").text("Set").can(!poses.is_empty())], false)[0].clicked() && !poses.is_empty() {
            self.use_pose(self.desk.deck.pose);
        }
        // ---- the whole tree, rest shape, discard, apply
        self.row_of(ui, at(1089.0, 1160.0, 3.0, 39.0), vec![knob("Select with Everything Below", "*tree"), knob("Rest Shape", "*bones").on(!self.deform)]);
        self.row_of(ui, at(1089.0, 1160.0, 42.0, 77.0), vec![knob("Discard Changes", "*ex"), knob("Apply Changes", "*drop")]);
        self.numbers(ui, at, &rows);
        // ---- world or own axes
        let a = knobs(ui, at(1605.0, 1641.0, 5.0, 75.0), &[knob("World Axes", "*world").on(self.act == Act::Origin), knob("Own Axes", "*local").on(self.act == Act::Local)], true);
        for (r, want) in a.iter().zip([Act::Origin, Act::Local]) {
            if r.clicked() {
                self.act = if self.act == want { Act::Auto } else { want };
                if self.sess.as_ref().is_some_and(|s| s.kind.is_deform()) {
                    self.rebase();
                }
            }
        }
        // ---- what the window shows
        self.row_of(ui, at(1650.0, 1757.0, 6.0, 30.0), vec![knob("Editors", "*barlow").on(self.desk.deck.graph), knob("Side Panel", "*barside").on(self.desk.deck.side)]);
        let a = knobs(ui, at(1650.0, 1757.0, 32.0, 99.0), &[
            knob("Preview GL", "*film").text("Preview GL").menu(),
            knob("Palettes", "*sheets").text("Palettes").menu(),
            knob("Time Settings", "*gear").text("Settings").menu(),
        ], true);
        for (r, n) in a.iter().zip(["Preview GL", "Palettes", "Time Settings"]) {
            self.deck_menu(r, n);
        }
    }
    /// Position, rotation and scale of the selected items.
    fn numbers(&mut self, ui: &mut Ui, at: &dyn Fn(f32, f32, f32, f32) -> Rect, rows: &[(f32, f32); 3]) {
        let p = ui.painter().clone();
        let l = self.scene.sel.clone();
        let item = l.last().and_then(|i| self.scene.get(*i)).cloned();
        let can = item.is_some();
        let now = self.scene.time.now.round();
        let tools = [(Kind::Move, "Move", "Key Position", "*movekey"), (Kind::Rotate, "Rotate", "Key Rotation", "*turnkey"), (Kind::Scale, "Scale", "Key Scale", "*sizekey")];
        for (row, (kind, name, key, pic)) in tools.into_iter().enumerate() {
            let (c, d) = rows[row];
            let a = knobs(ui, at(1170.0, 1216.0, c, d), &[knob(name, name).on(self.on(Cmd::Tool(kind))), knob(key, pic)], false);
            if a[0].clicked() {
                self.run(if self.on(Cmd::Tool(kind)) { Cmd::Drop } else { Cmd::Tool(kind) });
            }
            if a[1].clicked() {
                self.deck_do(key);
            }
            for axis in 0..3 {
                let x = 1217.0 + axis as f32 * 117.0;
                let c8 = (row * 3 + axis) as u8;
                let t = at(x, x + 10.0, c, d);
                p.text(t.center(), Align2::CENTER_CENTER, ["X", "Y", "Z"][axis], font(11.5), hex(0x9a9a9a));
                let ring = at(x + 12.0, x + 27.0, c, d);
                p.rect(ring, CornerRadius { nw: 5, sw: 5, ne: 0, se: 0 }, hex(0x565656), Stroke::new(1.0, LINE), StrokeKind::Inside);
                let b = ui.interact(ring, ui.scope_id().with(("ring", c8)), Sense::click());
                let (here, some) = item.as_ref().map_or((false, false), |i| (i.has_key(c8, now), i.keys.iter().any(|k| k.chan == c8)));
                p.circle(ring.center(), 4.8, if here { hex(0xf49c1c) } else if some { hex(0x86683a) } else { Color32::TRANSPARENT }, Stroke::new(1.0, if b.hovered() && can { TEXT } else { hex(0x3c3c3c) }));
                b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, can, format!("Key {}", crate::anim::CHANS[c8 as usize])));
                if b.on_hover_text("Sets a key at this frame, or takes it away").clicked() && can {
                    self.flip_key(&l, c8);
                }
                let mut v = item.as_ref().map_or(if row == 2 { 1.0 } else { 0.0 }, |i| i.chan(c8));
                if spin(ui, at(x + 27.0, x + 116.0, c, d), &mut v, [Unit::Dist, Unit::Angle, Unit::Pct][row], can) {
                    self.put_chan(&l, c8, v, false);
                }
            }
            let zero = ["Reset Position", "Reset Rotation", "Reset Scale"][row];
            if knobs(ui, at(1571.0, 1593.0, c, d), &[knob(zero, "*ring")], false)[0].clicked() && can {
                for a in 0..3 {
                    self.put_chan(&l, (row * 3 + a) as u8, if row == 2 { 1.0 } else { 0.0 }, false);
                }
            }
        }
    }

    // ------------------------------------------------------------ what the buttons do
    fn pick_actor(&mut self, g: u32) {
        let l: Vec<u32> = self.scene.items.iter().filter(|i| i.id != g && self.scene.is_under(i.id, g)).map(|i| i.id).collect();
        if !l.is_empty() {
            self.remember("Select Item");
            self.drop_tool_if_other(&l);
            self.select_items(l);
        }
    }
    /// Runs a button of the time bar by its name.
    pub fn deck_do(&mut self, n: &str) {
        let items = self.scene.sel.clone();
        let now = self.scene.time.now.round();
        let (a, b) = self.scene.time.view();
        let go = |app: &mut App, t: f32| {
            app.playing = false;
            app.scene.go_to(t);
        };
        match n {
            "First Frame" => go(self, a),
            "Last Frame" => go(self, b),
            "Previous Frame" => go(self, (now - 1.0).max(a)),
            "Next Frame" => go(self, (now + 1.0).min(b)),
            "First Key" | "Last Key" => {
                let l = self.key_times();
                if let Some(t) = if n == "First Key" { l.first() } else { l.last() } {
                    go(self, *t);
                }
            }
            "Previous Key" => self.run(Cmd::X(Ext::KeyPrev)),
            "Next Key" => self.run(Cmd::X(Ext::KeyNext)),
            "Key Channels" => self.run(Cmd::X(Ext::Key(0))),
            "Key Position" => self.run(Cmd::X(Ext::Key(1))),
            "Key Rotation" => self.run(Cmd::X(Ext::Key(2))),
            "Key Scale" => self.run(Cmd::X(Ext::Key(3))),
            "Key Animated" => {
                if items.iter().filter_map(|i| self.scene.get(*i)).all(|i| i.keys.is_empty()) {
                    return self.run(Cmd::X(Ext::Key(0)));
                }
                self.remember("Key Animated");
                let ease = self.ease;
                for id in items {
                    let i = self.scene.get_mut(id).unwrap();
                    i.auto(now, 0..crate::anim::CHANS.len() as u8, ease, 1);
                }
                self.say(format!("Key set at frame {now}"));
            }
            "Insert One Frame" | "Take Out One Frame" => {
                self.remember(n);
                let put = n == "Insert One Frame";
                for k in self.scene.items.iter_mut().flat_map(|i| &mut i.keys) {
                    if put {
                        k.keys.iter_mut().filter(|k| k.t > now + 0.01).for_each(|k| k.t += 1.0);
                    } else {
                        // The frame that goes takes its keys along.
                        k.keys.retain(|k| (k.t - now).abs() > 0.5);
                        k.keys.iter_mut().filter(|k| k.t > now).for_each(|k| k.t -= 1.0);
                    }
                }
                self.scene.items.iter_mut().for_each(|i| i.keys.retain(|k| !k.keys.is_empty()));
                let t = self.scene.time.now;
                self.scene.go_to(t);
            }
            "Discard Changes" => {
                // Whatever has keys goes back to what its keys say.
                self.remember("Discard Changes");
                let t = self.scene.time.now;
                self.scene.go_to(t);
            }
            "Apply Changes" => {
                self.remember("Apply Changes");
                let ease = self.ease;
                let mut count = 0;
                for i in &mut self.scene.items {
                    let l: Vec<u8> = i.keys.iter().filter(|k| !k.keys.is_empty() && (k.at(now) - i.chan(k.chan)).abs() > 1e-6).map(|k| k.chan).collect();
                    count += l.len();
                    l.into_iter().for_each(|c| i.key(now, c..c + 1, ease));
                }
                self.say(format!("{count} changed channels have a key at frame {now} now"));
            }
            "Select with Everything Below" => {
                let l: Vec<u32> = self.scene.items.iter().filter(|i| items.iter().any(|r| *r == i.id || self.scene.is_under(i.id, *r))).map(|i| i.id).collect();
                if l.is_empty() {
                    return self.warn("Select an item first");
                }
                self.remember("Select Item");
                self.select_items(l);
            }
            "Rest Shape" => self.deform = !self.deform,
            "Spacing Chart" => self.desk.deck.chart = !self.desk.deck.chart,
            "Inbetween Tool" => self.between(0.5),
            "Graph Editor" | "Editors" => self.desk.deck.graph = !self.desk.deck.graph,
            "Side Panel" => self.desk.deck.side = !self.desk.deck.side,
            _ => {}
        }
    }
    /// Sets a key between the one before and the one after this frame.
    pub fn between(&mut self, share: f32) {
        let items = self.scene.sel.clone();
        if items.is_empty() {
            return self.warn("Select an item with keys first");
        }
        self.remember("Inbetween");
        let (now, ease) = (self.scene.time.now.round(), self.ease);
        let mut n = 0;
        for id in items {
            let i = self.scene.get_mut(id).unwrap();
            let l: Vec<(u8, f32)> = i
                .keys
                .iter()
                .filter_map(|k| {
                    let a = k.keys.iter().filter(|k| k.t < now - 0.5).last()?;
                    let b = k.keys.iter().find(|k| k.t > now + 0.5)?;
                    Some((k.chan, a.v + (b.v - a.v) * share))
                })
                .collect();
            n += l.len();
            for (c, v) in l {
                i.set_chan(c, v);
                i.key(now, c..c + 1, ease);
            }
        }
        self.scene.follow();
        if n == 0 { self.warn("Go to a frame between two keys first") } else { self.say(format!("Halfway between its neighbours at frame {now}")) }
    }
    /// The lists behind the buttons with a corner.
    fn deck_menu(&mut self, r: &Response, which: &str) {
        let dead = |ui: &mut Ui, l: &[&str]| {
            for n in l {
                ui.add_enabled(false, egui::Button::new(*n)).on_disabled_hover_text(crate::forms::NOT_YET);
            }
        };
        let stay = egui::PopupCloseBehavior::CloseOnClickOutside;
        let menu = Popup::menu(r);
        let menu = if matches!(which, "Time Settings" | "Motion Path" | "Palettes") { menu.close_behavior(stay) } else { menu };
        menu.show(|ui| {
            ui.set_min_width(if which == "Time Settings" { 260.0 } else { 150.0 });
            match which {
                "Audio" => dead(ui, &["Audio Item", "Audio Range", "Loop", "Scrub", "Mute", "Audio List", "Waveform Display"]),
                "Dynamic Parenting" => dead(ui, &["Add Parent", "Set Parent", "Remove Current", "Select Modifier", "Draw"]),
                "Motion Path" => {
                    crate::props::tickbox(ui, &mut self.desk.deck.path, "Show the Way of the Selected Items");
                    crate::props::tickbox(ui, &mut self.desk.deck.chart, "A Dot for Every Frame");
                    dead(ui, &["Edit Motion Path"]);
                }
                "Key Group" => {
                    let g = self.desk.deck.actor.filter(|g| self.scene.get(*g).is_some());
                    if ui.add_enabled(g.is_some(), egui::Button::new("Actor")).on_hover_text("Keys for everything in the chosen actor").clicked() {
                        self.pick_actor(g.unwrap());
                        self.run(Cmd::X(Ext::Key(0)));
                    }
                    for k in 0..4 {
                        let c = Cmd::X(Ext::Key(k));
                        if ui.button(c.label()).clicked() {
                            self.run(c);
                        }
                    }
                    ui.separator();
                    if ui.button(Cmd::X(Ext::KeyDelete).label()).clicked() {
                        self.run(Cmd::X(Ext::KeyDelete));
                    }
                }
                "Actors" => {
                    if ui.button("New").on_hover_text("Puts the selected items into a group that can be chosen here").clicked() {
                        self.kit_do("group");
                        self.desk.deck.actor = self.scene.sel.last().copied();
                    }
                }
                "Poses" => {
                    if ui.button("Store...").on_hover_text("Keeps the present places of the selected items, or of all joints").clicked() {
                        self.run(Cmd::X(Ext::PoseStore));
                        self.desk.deck.pose = self.scene.poses.len().saturating_sub(1);
                    }
                    let k = self.desk.deck.pose;
                    if ui.add_enabled(k < self.scene.poses.len(), egui::Button::new("Take Away")).clicked() {
                        self.remember("Remove Pose");
                        self.scene.poses.remove(k);
                        self.desk.deck.pose = 0;
                    }
                }
                "Preview GL" => {
                    dead(ui, &["Preview GL", "Preview GL 1/2", "Preview GL 1/4"]);
                    ui.separator();
                    if ui.button("Image Sequence ...").on_hover_text("Finished pictures of every frame").clicked() {
                        self.run(Cmd::X(Ext::RenderAnim));
                    }
                }
                "Palettes" => {
                    for (k, n) in PALETTES.into_iter().enumerate() {
                        crate::props::tickbox(ui, &mut self.desk.deck.open[k], n);
                    }
                    crate::props::tickbox(ui, &mut self.desk.deck.graph, "Graph Editor");
                    dead(ui, &["Dopesheet", "Camera"]);
                }
                _ => self.time_form(ui),
            }
        });
    }
    /// Range, speed and the kind of new keys.
    fn time_form(&mut self, ui: &mut Ui) {
        let mut t = self.scene.time;
        let (a, b) = t.view();
        let (mut a2, mut b2) = (a, b);
        let mut set = false;
        let num = |ui: &mut Ui, n: &str, v: &mut f32, lo: f32| row(ui, n, |ui, w| field(ui, w, |ui| ui.add_sized([w, 19.0], egui::DragValue::new(v).speed(0.25).max_decimals(0).range(lo..=1e5)))).changed();
        set |= num(ui, "Scene Start", &mut t.start, -1e5);
        set |= num(ui, "End", &mut t.end, -1e5);
        let span = num(ui, "Current Start", &mut a2, -1e5) | num(ui, "Current End", &mut b2, -1e5);
        ui.separator();
        set |= num(ui, "Frames per Second", &mut t.fps, 1.0);
        row(ui, "New Keys", |ui, w| {
            egui::ComboBox::from_id_salt("ease").width(w).selected_text(EASES[self.ease.min(2) as usize]).show_ui(ui, |ui| {
                for (k, n) in EASES.iter().enumerate() {
                    ui.selectable_value(&mut self.ease, k as u8, *n);
                }
            });
        });
        ui.label(RichText::new(format!("    {:.2} seconds", (t.end - t.start) / t.fps)).color(hex(0x9a9a9a)).size(11.0));
        if set || span {
            self.remember_once("Time Range");
            t.end = t.end.max(t.start + 1.0);
            if span {
                let (x, y) = (a2.clamp(t.start, t.end - 1.0), b2.clamp(t.start + 1.0, t.end));
                t.span = (x < y && (x > t.start || y < t.end)).then_some((x, y));
            }
            self.scene.time = t;
        }
    }
    /// The windows opened from "Palettes", and the toolbox where a layout has none of its own.
    pub fn palettes(&mut self, ctx: &egui::Context) {
        // The "+" beside the tabs asks for a window this way.
        if let Some(k) = ctx.data_mut(|d| d.remove_temp::<usize>(egui::Id::unique("new palette"))) {
            self.desk.deck.open[k.min(8)] = true;
        }
        for (k, n) in PALETTES.into_iter().enumerate() {
            let mut open = self.desk.deck.open[k];
            if !open {
                continue;
            }
            let at = [60.0 + 40.0 * k as f32, 90.0 + 30.0 * k as f32];
            let size = if k == 5 { [236.0, 560.0] } else { [360.0, 420.0] };
            egui::Window::new(n).id(egui::Id::unique(("palette", k))).open(&mut open).default_pos(at).default_size(size).resizable(true).show(ctx, |ui| match k {
                0 => self.pane(ui, Pane::Items),
                1 => self.pane(ui, Pane::Groups),
                2 => self.pane(ui, Pane::Channels),
                3 => self.pane(ui, Pane::Shading),
                4 => self.pane(ui, Pane::Properties),
                6 => self.pane(ui, Pane::Images),
                7 => self.pane(ui, Pane::Maps),
                8 => self.pane(ui, Pane::Stats),
                _ => self.tool_side(ui),
            });
            self.desk.deck.open[k] = open;
        }
    }
    /// Shows the tools of a kind: beside the view, or in a window where the layout leaves no room for them.
    pub fn open_kit(&mut self, s: Shelf) {
        let same = self.kit == s;
        if self.shelf.boxless() {
            self.desk.deck.open[5] = !(same && self.desk.deck.open[5]);
        }
        if !same {
            self.old_kit = std::mem::replace(&mut self.kit, s);
            self.go_tab(s.tabs()[0]);
        }
    }
}

fn spin_frame(ui: &mut Ui, r: Rect, v: &mut f32) -> bool {
    let arrows = Rect::from_min_max(Pos2::new(r.right() - 15.0, r.top()), r.max);
    let p = ui.painter().clone();
    p.rect_filled(r, 4.0, FIELD);
    let b = Rect::from_min_max(r.min, Pos2::new(arrows.left(), r.bottom())).shrink(1.0);
    let mut c = field(ui, 0.0, |ui| ui.put(b, egui::DragValue::new(v).speed(0.25).max_decimals(0).range(-1e5..=1e5))).on_hover_text("The present frame").changed();
    let a = ui.interact(arrows, ui.scope_id().with("frame arrows"), Sense::click_and_drag());
    if a.dragged() {
        *v += a.drag_delta().x * 0.25;
        c = true;
    } else if a.clicked()
        && let Some(q) = a.interact_pointer_pos()
    {
        *v = v.round() + if q.x < arrows.center().x { -1.0 } else { 1.0 };
        c = true;
    }
    p.vline(arrows.left(), r.y_range().shrink(1.0), Stroke::new(1.0, hex(0x6c747c)));
    for s in [-1.0, 1.0] {
        let m = arrows.center();
        p.add(Shape::convex_polygon(vec![m + vec2(6.0 * s, 0.0), m + vec2(1.5 * s, -5.0), m + vec2(1.5 * s, 5.0)], hex(0xd0d4d8), Stroke::new(0.8, hex(0x707880))));
    }
    p.rect_stroke(r, 4.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
    c
}
/// How far one dot of dragging moves a number.
pub fn step_of(v: f32, unit: Unit) -> f32 {
    match unit {
        Unit::Dist => (v.abs() * 0.01).clamp(0.005, 10.0),
        Unit::Angle => 0.5,
        Unit::Pct => 0.005,
        Unit::Num | Unit::Glow => 0.01,
        Unit::Whole => 0.08,
    }
}

/// The part of the time the ruler covers, after its bar is dragged to a frame.
pub fn pulled(g: Grab, f: f32, time: &Time) -> (f32, f32) {
    let (a, b) = time.view();
    // Not `clamp`, which panics when the range is shorter than a frame.
    match g {
        Grab::Left => (f.min(b - 1.0).max(time.start), b),
        Grab::Right => (a, f.max(a + 1.0).min(time.end)),
        Grab::Both(at, a0, b0) => {
            let d = (f - at.round()).max(time.start - a0).min(time.end - b0);
            (a0 + d, b0 + d)
        }
        Grab::Keys(_) => (a, b),
    }
}
