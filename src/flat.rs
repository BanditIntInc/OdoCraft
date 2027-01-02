//! The flat view of the texture: where every polygon lies on the picture.
use crate::app::*;
use crate::mesh::*;
use crate::ui::*;
use crate::uv;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, vec2};
use glam::Vec2;
use std::sync::Arc;

pub struct Flat {
    center: Vec2,
    /// Pixels for one whole picture.
    zoom: f32,
    pub tool: usize,
    drag: Option<Grab>,
    tex: Option<(usize, egui::TextureHandle)>,
    /// Where mirror images turn round.
    pub middle: f32,
    /// Numbers of the tiles.
    pub udim: bool,
    /// Grid, picture, tinted polygons, text in the corner.
    grid: bool,
    image: bool,
    tint: bool,
    info: bool,
}
struct Grab {
    from: Vec2,
    base: Arc<Mesh>,
    mid: Vec2,
    moved: bool,
    /// What dragging does, and the tool that comes back afterwards.
    tool: usize,
    back: Option<crate::tools::Kind>,
}
impl Default for Flat {
    fn default() -> Self {
        Flat { center: Vec2::splat(0.5), zoom: 0.0, tool: 0, drag: None, tex: None, middle: 0.5, udim: true, grid: true, image: true, tint: true, info: true }
    }
}
const TOOLS: [&str; 4] = ["Select", "Move", "Rotate", "Scale"];

fn inside(p: Vec2, l: &[Vec2]) -> bool {
    let mut on = false;
    for i in 0..l.len() {
        let (a, b) = (l[i], l[(i + 1) % l.len()]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            on = !on;
        }
    }
    on
}
/// The corners an edit moves: those of the selected parts, or all.
pub fn corners(m: &Mesh, mode: Mode) -> Vec<(usize, u32)> {
    let none = m.sel_count(mode) == 0;
    let f = m.vert_flags(&m.sel_as_verts(mode));
    let p = m.poly_flags(&m.sel_p);
    let mut out = vec![];
    for (i, q) in m.polys.iter().enumerate().filter(|q| !q.1.hidden) {
        for (v, _) in &q.uv {
            if none || if mode.comp() == Mode::Poly { p[i] } else { f.get(*v as usize).copied().unwrap_or(false) } {
                out.push((i, *v));
            }
        }
    }
    out
}

impl App {
    /// What dragging on the map does: its own choice, or the tool in use.
    fn flat_tool(&self) -> usize {
        use crate::tools::Kind as K;
        match self.sess.as_ref().map(|s| s.kind) {
            Some(K::Move | K::Transform | K::ElementMove) => 1,
            Some(K::Rotate) => 2,
            Some(K::Scale | K::UScale) => 3,
            _ => self.flat.tool,
        }
    }
    /// The small buttons above the flat view.
    fn flat_bar(&mut self, ui: &mut Ui, r: Rect) {
        use crate::desk::{font, glyph};
        let p = ui.painter_at(r);
        let mid = r.top() + 13.0;
        let id = ui.scope_id().with("flat bar");
        let pill = |ui: &mut Ui, x: f32, w: f32, name: &str, text: &str, on: bool| {
            let b = Rect::from_min_max(Pos2::new(x, mid - 7.5), Pos2::new(x + w, mid + 7.5));
            let resp = ui.interact(b, id.with(name), Sense::click());
            p.rect(b, 6.0, if on { hex(0xf89a2b) } else if resp.hovered() { hex(0x646464) } else { hex(0x515151) }, Stroke::new(1.0, hex(0x343434)), egui::StrokeKind::Inside);
            p.text(b.center(), Align2::CENTER_CENTER, text, font(11.0), if on { Color32::BLACK } else { hex(0xc8c8c8) });
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            resp
        };
        p.circle_filled(Pos2::new(r.left() + 10.0, mid), 2.6, hex(0x303030));
        let x = r.left();
        let opt = pill(ui, x + 24.0, 64.0, "UV Options", "Options...", false);
        let map = pill(ui, x + 90.0, 104.0, "Texture Map", "UV: Texture", false);
        egui::Popup::menu(&map).show(|ui| {
            ui.set_min_width(130.0);
            let _ = ui.selectable_label(self.scene.mesh().is_some_and(|m| m.has_uv()), "Texture").on_hover_text("A mesh has one texture map in this program");
        });
        let l = [
            ("Grid of the Map", "checker", "The grid and its numbers", self.flat.grid),
            ("Show Image", "half", "The picture of the chosen material", self.flat.image),
            ("Checker", "wires", "Shows a checker pattern on the model to judge stretching", self.checker),
            ("Tile Numbers", "frame", "Numbers of the tiles", self.flat.udim),
            ("Texture Text", "text", "The text in the corner", self.flat.info),
            ("Fill Polygons", "uv", "Tints the polygons", self.flat.tint),
        ];
        let mut at = x + 204.0;
        for (i, (name, pic, tip, on)) in l.into_iter().enumerate() {
            if at + 22.0 > r.right() - 110.0 {
                break;
            }
            let b = pill(ui, at, 21.0, name, "", on);
            glyph(&p, b.rect.center(), pic, if on { hex(0x202020) } else { hex(0xd0d0d0) }, 0.72);
            at += 24.0;
            if b.on_hover_text(tip).clicked() {
                let f = &mut self.flat;
                match i {
                    0 => f.grid = !f.grid,
                    1 => f.image = !f.image,
                    2 => self.checker = !self.checker,
                    3 => f.udim = !f.udim,
                    4 => f.info = !f.info,
                    _ => f.tint = !f.tint,
                }
            }
        }
        if at + 80.0 < r.right() - 106.0 && pill(ui, at, 80.0, "Real Size", "Real Size", false).on_hover_text("One dot of the picture is one dot on the screen").clicked() {
            self.flat.zoom = self.scene.tex_of(self.tex_mat()).and_then(|t| self.scene.images.get(t)).map_or(1024.0, |i| i.w as f32) / ui.ctx().pixels_per_point();
        }
        // ---- a second row: what dragging does
        for (i, n) in TOOLS.iter().enumerate() {
            let b = Rect::from_min_size(Pos2::new(x + 24.0 + 52.0 * i as f32, mid + 11.0), vec2(50.0, 15.0));
            if b.right() > r.right() {
                break;
            }
            let on = self.flat_tool() == i;
            let resp = ui.interact(b, id.with(("tool", i)), Sense::click());
            p.rect(b, 6.0, if on { hex(0xf89a2b) } else if resp.hovered() { hex(0x646464) } else { hex(0x515151) }, Stroke::new(1.0, hex(0x343434)), egui::StrokeKind::Inside);
            p.text(b.center(), Align2::CENTER_CENTER, n, font(11.0), if on { Color32::BLACK } else { hex(0xc8c8c8) });
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, *n));
            if resp.on_hover_text("What dragging on the map does").clicked() {
                self.drop_tool();
                self.flat.tool = i;
            }
        }
        let tool = |ui: &mut Ui, off: f32, g: &str, name: &str| {
            let b = Rect::from_center_size(Pos2::new(r.right() - off, mid), vec2(18.0, 18.0));
            let resp = ui.interact(b, id.with(("t", name)), Sense::click_and_drag());
            glyph(&p, b.center() + vec2(1.0, 1.0), g, Color32::from_black_alpha(120), 0.85);
            glyph(&p, b.center(), g, if resp.hovered() || resp.dragged() { Color32::WHITE } else { hex(0xd8d8d8) }, 0.85);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            resp.on_hover_text(name)
        };
        if r.width() < 300.0 {
            return;
        }
        let d = tool(ui, 93.0, "pan", "Drag to Move the Map").drag_delta();
        self.flat.center -= Vec2::new(d.x, -d.y) / self.flat.zoom;
        let d = tool(ui, 73.0, "zoom", "Drag to Zoom the Map").drag_delta();
        self.flat.zoom = (self.flat.zoom * 1.01f32.powf(d.x - d.y)).clamp(20.0, 60000.0);
        if tool(ui, 54.0, "grow", "Show the Whole Map").clicked() {
            self.flat.zoom = 0.0;
        }
        let gear = tool(ui, 36.0, "gear", "Options of the Map");
        for b in [&opt, &gear] {
            egui::Popup::menu(b).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                ui.set_min_width(170.0);
                for (i, n) in TOOLS.iter().enumerate() {
                    ui.radio_value(&mut self.flat.tool, i, *n);
                }
                ui.separator();
                crate::props::tickbox(ui, &mut self.flat.grid, "Grid");
                crate::props::tickbox(ui, &mut self.flat.image, "Image");
                crate::props::tickbox(ui, &mut self.flat.tint, "Fill Polygons");
                crate::props::tickbox(ui, &mut self.flat.udim, "Tile Numbers");
                crate::props::tickbox(ui, &mut self.flat.info, "Text");
                crate::props::tickbox(ui, &mut self.checker, "Checker on the Model");
                if ui.button("Fit").clicked() {
                    self.flat.zoom = 0.0;
                }
            });
        }
    }
    pub fn flat_view(&mut self, ui: &mut Ui) {
        let all = ui.available_rect_before_wrap();
        let r = all;
        let resp = ui.interact(r, ui.scope_id().with("flat"), Sense::click_and_drag());
        ui.allocate_rect(all, Sense::hover());
        if self.flat.zoom <= 0.0 {
            self.flat.zoom = (r.width() * 0.885).min(r.height() * 0.8);
            self.flat.center = Vec2::splat(0.5);
        }
        let (pos, mods, wheel, delta, alt) = ui.input(|i| {
            let w: f32 = i.events.iter().map(|e| if let egui::Event::MouseWheel { unit, delta, .. } = e { delta.y / if *unit == egui::MouseWheelUnit::Point { 50.0 } else { 1.0 } } else { 0.0 }).sum();
            (i.pointer.latest_pos(), i.modifiers, w, i.pointer.delta(), i.modifiers.alt)
        });
        let from = |c: Vec2, z: f32, p: Pos2| Vec2::new((p.x - r.center().x) / z + c.x, c.y - (p.y - r.center().y) / z);
        if let (true, true, Some(p)) = (resp.contains_pointer(), wheel != 0.0, pos) {
            let u = from(self.flat.center, self.flat.zoom, p);
            let k = 1.18f32.powf(wheel);
            self.flat.zoom = (self.flat.zoom * k).clamp(20.0, 60000.0);
            self.flat.center = u + (self.flat.center - u) / k;
        }
        if resp.dragged() && (alt || resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary)) {
            self.flat.center -= Vec2::new(delta.x, -delta.y) / self.flat.zoom;
        }
        let (c, z) = (self.flat.center, self.flat.zoom);
        let to = |u: Vec2| Pos2::new(r.center().x + (u.x - c.x) * z, r.center().y - (u.y - c.y) * z);
        let p = ui.painter_at(r);
        p.rect_filled(r, 0.0, hex(0x434343));
        let page = Rect::from_two_pos(to(Vec2::ZERO), to(Vec2::ONE));
        let pic = self.scene.tex_of(self.tex_mat()).and_then(|t| self.scene.images.get(t)).cloned().filter(|_| self.flat.image);
        let (lo, hi) = (from(c, z, r.left_bottom()), from(c, z, r.right_top()));
        // Fine lines, stronger ones at the tenths, black at whole pictures.
        if self.flat.grid {
            let step = [0.002, 0.01, 0.02, 0.1, 0.2, 1.0].into_iter().find(|s| s * z >= 9.0).unwrap_or(10.0);
            let strong = if step < 0.01 { 0.01 } else if step < 0.1 { 0.1 } else { 1.0f32 };
            for (a, b, up) in [(lo.x, hi.x, true), (lo.y, hi.y, false)] {
                for k in (a / step).floor() as i64..=(b / step).ceil() as i64 {
                    let v = k as f32 * step;
                    let near = |s: f32| (v / s - (v / s).round()).abs() < 0.01;
                    let col = if near(1.0) { Color32::BLACK } else if near(strong) { hex(0x303030) } else { hex(0x3b3b3b) };
                    let q = to(Vec2::splat(v));
                    if up { p.vline(q.x, r.y_range(), Stroke::new(1.0, col)) } else { p.hline(r.x_range(), q.y, Stroke::new(1.0, col)) };
                }
            }
        }
        // ---- the picture itself
        if let Some(i) = pic {
            let key = Arc::as_ptr(&i.px) as usize;
            if self.flat.tex.as_ref().is_none_or(|t| t.0 != key) {
                let img = egui::ColorImage::from_rgba_unmultiplied([i.w as usize, i.h as usize], &i.px);
                match &mut self.flat.tex {
                    Some(t) => {
                        t.1.set(img, Default::default());
                        t.0 = key;
                    }
                    None => self.flat.tex = Some((key, ui.ctx().load_texture("flat", img, Default::default()))),
                }
            }
            p.image(self.flat.tex.as_ref().unwrap().1.id(), page, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        // ---- the two axes, bright along the first picture
        p.vline(page.left(), r.y_range(), Stroke::new(1.0, hex(0x0a7a0a)));
        p.hline(r.x_range(), page.bottom(), Stroke::new(1.0, hex(0x7a0a0a)));
        p.vline(page.left(), page.y_range(), Stroke::new(1.5, hex(0x12e012)));
        p.hline(page.x_range(), page.bottom(), Stroke::new(1.5, hex(0xff0d0d)));
        let label = [0.05, 0.1, 0.2, 0.5, 1.0].into_iter().find(|s| s * z >= 60.0).unwrap_or(5.0);
        let word = |v: f32| format!("{}", (v * 100.0).round() / 100.0);
        let faint = Color32::from_black_alpha(110);
        for k in (lo.x / label).ceil() as i64..=(hi.x / label).floor() as i64 {
            let v = k as f32 * label;
            p.text(to(Vec2::new(v, 0.0)) + vec2(6.0, -6.0), Align2::LEFT_BOTTOM, word(v), FontId::proportional(10.5), faint);
        }
        for k in (lo.y / label).ceil() as i64..=(hi.y / label).floor() as i64 {
            let v = k as f32 * label;
            if k != 0 {
                p.text(to(Vec2::new(0.0, v)) + vec2(6.0, -6.0), Align2::LEFT_BOTTOM, word(v), FontId::proportional(10.5), faint);
            }
        }
        // Numbers of the tiles: ten to a row, from 1001.
        if self.flat.udim && z > 60.0 {
            for v in (lo.y.floor() as i64).max(0)..=hi.y.floor() as i64 {
                for u in (lo.x.floor() as i64).max(0)..=(hi.x.floor() as i64).min(9) {
                    p.text(to(Vec2::new(u as f32 + 0.05, v as f32 + 0.06)), Align2::LEFT_BOTTOM, 1001 + u + 10 * v, FontId::proportional(11.0), hex(0xd0d0d0));
                }
            }
        }
        self.flat_bar(ui, r);
        let (Some(id), Some(m)) = (self.active(), self.scene.mesh().cloned()) else { return };
        // ---- the net
        let sel = m.poly_flags(&m.sel_p);
        let vsel = m.vert_flags(&m.sel_v);
        let esel: Set<E> = m.sel_e.iter().copied().collect();
        let mode = self.mode.comp();
        let mut shapes = vec![];
        let mut top = vec![];
        let mut shown = 0;
        let clip = r.expand(4.0);
        for (i, q) in m.polys.iter().enumerate().filter(|q| !q.1.hidden) {
            let Some(u) = q.uvs() else { continue };
            let l: Vec<Pos2> = u.iter().map(|u| to(*u)).collect();
            if !Rect::from_points(&l).intersects(clip) || shown > 25_000 {
                continue;
            }
            shown += 1;
            let on = sel[i] && mode == Mode::Poly;
            if on || self.flat.tint {
                let col = if on { Color32::from_rgba_unmultiplied(255, 160, 40, 90) } else { Color32::from_white_alpha(68) };
                for t in triangulate(&u.iter().map(|u| u.extend(0.0)).collect::<Vec<_>>()) {
                    shapes.push(egui::Shape::convex_polygon(t.map(|k| l[k]).to_vec(), col, Stroke::NONE));
                }
            }
            for k in 0..l.len() {
                let n = (k + 1) % l.len();
                let on = sel[i] && mode == Mode::Poly || esel.contains(&ek(q.v[k], q.v[n]));
                let s = egui::Shape::line_segment([l[k], l[n]], Stroke::new(if on { 1.8 } else { 0.8 }, if on { ACCENT } else { hex(0xb4b6b6) }));
                if on { top.push(s) } else { shapes.push(s) }
                if mode == Mode::Vert {
                    let on = vsel[q.v[k] as usize];
                    top.push(egui::Shape::circle_filled(l[k], if on { 3.5 } else { 2.0 }, if on { ACCENT } else { Color32::BLACK }));
                }
            }
        }
        shapes.extend(top);
        p.extend(shapes);
        if shown == 0 && !m.has_uv() {
            let t = if m.polys.is_empty() { "Make a shape first" } else { "No texture map yet: use the UV Projection Tool on the left" };
            p.text(page.center(), Align2::CENTER_CENTER, t, FontId::proportional(13.0), Color32::WHITE);
        }
        if self.flat.info {
            let names: Vec<&str> = self.scene.sel.iter().filter_map(|i| self.scene.get(*i)).map(|i| i.name.as_str()).collect();
            let l = [
                (if names.is_empty() { "No Items".to_string() } else if let [n] = names[..] { n.into() } else { format!("{} Items", names.len()) }, hex(0xffcc4c)),
                (format!("{} : {}", Cmd::Mode(self.mode).label(), match m.sel_count(mode) { 0 => "Face".to_string(), n => n.to_string() }), hex(0xc8ccd0)),
                (format!("GL: {shown}"), hex(0xc8ccd0)),
            ];
            for (i, (t, c)) in l.into_iter().rev().enumerate() {
                p.text(Pos2::new(r.right() - 13.0, r.bottom() - 7.0 - i as f32 * 15.0), Align2::RIGHT_BOTTOM, t, FontId::proportional(11.0), c);
            }
        }
        // ---- selecting and moving
        if alt || !resp.is_pointer_button_down_on() && self.flat.drag.is_none() {
            return;
        }
        let Some(at) = pos else { return };
        let u = from(c, z, at);
        if ui.input(|i| i.pointer.primary_pressed()) && self.flat.drag.is_none() && resp.contains_pointer() {
            let l = corners(&m, self.mode);
            let pts: Vec<Vec2> = l.iter().filter_map(|(q, v)| m.polys[*q].uv_of(*v)).collect();
            let (a, b) = pts.iter().fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p)));
            self.flat.drag = Some(Grab { from: u, base: m.clone(), mid: (a + b) * 0.5, moved: false, tool: self.flat_tool(), back: None });
        }
        let down = ui.input(|i| i.pointer.primary_down());
        let Some(g) = &mut self.flat.drag else { return };
        let far = to(g.from).distance(at) > 3.0;
        if down && far && !g.moved {
            g.moved = true;
            if g.tool > 0 {
                let n = format!("UV {}", TOOLS[g.tool]);
                g.back = self.sess.as_ref().map(|s| s.kind).filter(|k| k.is_xform());
                self.drop_tool();
                self.remember(&n);
            }
        }
        let g = self.flat.drag.as_ref().unwrap();
        let (f, mid, base, moved, tool, back) = (g.from, g.mid, g.base.clone(), g.moved, g.tool, g.back);
        if tool > 0 && moved {
            let d = u - f;
            let snap = |x: f32, s: f32| if mods.command { (x / s).round() * s } else { x };
            let turn = snap((u - mid).to_angle() - (f - mid).to_angle(), std::f32::consts::PI / 12.0);
            let size = snap(1.0 + d.x * z / 100.0, 0.1).max(0.0);
            let mut n = (*base).clone();
            for (q, v) in corners(&base, self.mode) {
                if let Some(k) = n.polys[q].uv.iter_mut().find(|k| k.0 == v) {
                    k.1 = match tool {
                        1 if mods.command => k.1 + if d.x.abs() > d.y.abs() { Vec2::X * d.x } else { Vec2::Y * d.y },
                        1 => k.1 + d,
                        2 => mid + Vec2::from_angle(turn).rotate(k.1 - mid),
                        _ => mid + (k.1 - mid) * size,
                    };
                }
            }
            self.scene.set_mesh(id, n);
        } else if moved && down {
            p.rect_stroke(Rect::from_two_pos(to(f), at), 0.0, Stroke::new(1.2, hex(0x66ffff)), egui::StrokeKind::Middle);
        }
        if down {
            return;
        }
        self.flat.drag = None;
        if tool > 0 && moved {
            if let Some(k) = back {
                self.start_tool(k);
            }
            return;
        }
        // Letting go selects: what is under the pointer, or everything in the box.
        let mut n = (*m).clone();
        let (lo, hi) = (f.min(u), f.max(u));
        let boxed = |p: Vec2| p.cmpge(lo).all() && p.cmple(hi).all();
        let (mut ps, mut es, mut vs): (Vec<u32>, Vec<E>, Vec<u32>) = (vec![], vec![], vec![]);
        let mut best = 9.0 / z;
        for (i, q) in m.polys.iter().enumerate().filter(|q| !q.1.hidden) {
            let Some(l) = q.uvs() else { continue };
            if mode == Mode::Poly {
                if if moved { l.iter().any(|p| boxed(*p)) } else { ps.is_empty() && inside(u, &l) } {
                    ps.push(i as u32);
                }
                continue;
            }
            for k in 0..l.len() {
                let w = (k + 1) % l.len();
                if mode == Mode::Vert {
                    let d = l[k].distance(u);
                    if moved && boxed(l[k]) {
                        vs.push(q.v[k]);
                    } else if !moved && d < best {
                        best = d;
                        vs = vec![q.v[k]];
                    }
                } else if moved {
                    if boxed(l[k]) && boxed(l[w]) {
                        es.push(ek(q.v[k], q.v[w]));
                    }
                } else {
                    let s = l[w] - l[k];
                    let d = (l[k] + s * ((u - l[k]).dot(s) / s.length_squared().max(1e-20)).clamp(0.0, 1.0)).distance(u);
                    if d < best {
                        best = d;
                        es = vec![ek(q.v[k], q.v[w])];
                    }
                }
            }
        }
        fn put<T: Copy + PartialEq + Ord>(l: &mut Vec<T>, mut new: Vec<T>, m: egui::Modifiers) {
            new.sort_unstable();
            new.dedup();
            if m.command {
                l.retain(|x| !new.contains(x));
            } else {
                if !m.shift {
                    l.clear();
                }
                let old = l.clone();
                l.extend(new.into_iter().filter(|x| !old.contains(x)));
            }
        }
        match mode {
            Mode::Poly => {
                // Double-click takes the whole piece.
                if resp.double_clicked() {
                    let all: Vec<u32> = (0..m.polys.len() as u32).collect();
                    ps = uv::islands(&m, &all).into_iter().find(|g| ps.iter().any(|p| g.contains(p))).unwrap_or(ps);
                }
                put(&mut n.sel_p, ps, mods)
            }
            Mode::Edge => put(&mut n.sel_e, es, mods),
            _ => put(&mut n.sel_v, vs, mods),
        }
        if n.sel_p != m.sel_p || n.sel_e != m.sel_e || n.sel_v != m.sel_v {
            self.remember("Select");
            self.scene.set_mesh(id, n);
        }
    }
}
