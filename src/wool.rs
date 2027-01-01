//! The forms, buttons and file entries of hair: the settings of a fur layer, and the words that the
//! Hair Tools tab and the menus use. The forms of particles build on the same rows.
use crate::app::*;
use crate::hair::{self, Fur, GUIDE_WORDS, LOOK, PRESETS, SHEET, pack, unpack};
use crate::kits::groove;
use crate::mesh::*;
use crate::props::{dead, int_row, list_row, tickbox};
use crate::scene::*;
use crate::shade::{By, Kind, RENDER};
use crate::tools::{Attr, Params, Unit, Val};
use crate::ui::*;
use eframe::egui::Ui;
use glam::Vec3;
use std::collections::HashMap;

// ---------------------------------------------------------------- rows for settings

/// One setting. A colour and a place take three settings at once; gives back how many it used.
fn attr_row(ui: &mut Ui, p: &mut Params, k: usize, any: &mut bool) -> usize {
    let a = p.0[k];
    let three = |p: &Params| [0, 1, 2].map(|i| if let Some(Val::F(v)) = p.0.get(k + i).map(|a| a.val) { v } else { 0.0 });
    if a.key.ends_with(".R") {
        let mut c = three(p);
        if color_row(ui, a.label, &mut c) {
            (0..3).for_each(|i| p.0[k + i].val = Val::F(c[i]));
            *any = true;
        }
        return 3;
    }
    let base = a.key.ends_with(".X");
    for i in 0..if base { 3 } else { 1 } {
        let a: &mut Attr = &mut p.0[k + i];
        let name = match (base, i) {
            (true, 0) => format!("{} X", a.label),
            (true, i) => ["", "Y", "Z"][i].into(),
            _ => a.label.to_string(),
        };
        *any |= ui
            .push_id(a.key, |ui| match &mut a.val {
                Val::F(v) => num_row(ui, &name, v, a.unit, a.min, a.max),
                Val::I(v) => {
                    let mut u = (*v).max(0) as u32;
                    let c = int_row(ui, &name, &mut u, a.min.max(0.0) as u32, a.max as u32);
                    *v = u as i32;
                    c
                }
                Val::B(v) => row(ui, "", |ui, _| tickbox(ui, v, a.label)).changed(),
                Val::C(v) => list_row(ui, &name, v, a.choices),
            })
            .inner;
    }
    if base { 3 } else { 1 }
}
/// The settings of these names, in this order; `-` is a groove.
pub fn sheet(ui: &mut Ui, p: &mut Params, keys: &[&str]) -> bool {
    let mut any = false;
    for k in keys {
        match p.0.iter().position(|a| a.key == *k) {
            Some(i) => _ = attr_row(ui, p, i, &mut any),
            None => groove(ui),
        }
    }
    any
}
/// All settings from one place of the list to another.
pub fn sheet_all(ui: &mut Ui, p: &mut Params, from: usize, to: usize) -> bool {
    let (mut any, mut i) = (false, from);
    while i < to.min(p.0.len()) {
        i += attr_row(ui, p, i, &mut any);
    }
    any
}

/// Names of the weight maps that a person made.
pub fn plain_maps(m: &Mesh) -> Vec<String> {
    m.maps.iter().map(|k| k.name.clone()).filter(|n| n != LOOK).collect()
}
/// The form of a fur layer.
pub fn fur_form(ui: &mut Ui, f: &mut Box<Fur>, was: &Scene) -> bool {
    let mut any = false;
    let names: Vec<&str> = ["(choose)"].into_iter().chain(PRESETS).collect();
    let mut k = 0;
    if list_row(ui, "Preset", &mut k, &names) && k > 0 {
        **f = Fur { length_map: f.length_map.clone(), density_map: f.density_map.clone(), ..Fur::preset(k - 1) };
        any = true;
    }
    let mut maps = vec!["(none)".to_string()];
    for m in was.items.iter().filter_map(|i| i.mesh()) {
        for n in plain_maps(m) {
            if !maps.contains(&n) {
                maps.push(n);
            }
        }
    }
    for (title, keys) in SHEET {
        if !section(ui, title) {
            continue;
        }
        any |= sheet(ui, &mut f.p, keys);
        match title {
            "Fur" => {
                groove(ui);
                for (label, to) in [("Length Map", &mut f.length_map), ("Density Map", &mut f.density_map)] {
                    let mut k = maps.iter().position(|n| n == to).unwrap_or(0);
                    if list_row(ui, label, &mut k, &maps) {
                        *to = if k == 0 { String::new() } else { maps[k].clone() };
                        any = true;
                    }
                }
            }
            "Geometry" => dead(ui, &["^Billboard=Off", "?Adaptive Distance", "?Auto Fade", "*Fur Culling", "Fur Rate=4.0", "?Use Irradiance Cache"]),
            "Guides and Clumps" => dead(ui, &["*Use Guides from Base Surface", "?Clump Interpolation"]),
            _ => {}
        }
    }
    any
}

// ---------------------------------------------------------------- files of the original

/// The word a file has for one of the choices of a setting.
fn code(key: &str, i: usize, label: &str) -> String {
    match key {
        "guides" => GUIDE_WORDS[i.min(5)].into(),
        "mode" => ["fixed", "particle", "pulse", "average"][i.min(3)].into(),
        "billboard" => "off".into(),
        "target" => ["locator", "next", "previous", "camera", "direction"][i.min(4)].into(),
        "condition" => ["lessThan", "greaterThan", "equal", "insideRange", "outsideRange", "nth"][i.min(5)].into(),
        "snap" => ["ray-down", "ray-up", "bi-di-ray", "closest"][i.min(3)].into(),
        _ => label.split_whitespace().next().unwrap_or("").to_lowercase(),
    }
}
/// Gives every setting to `put` the way files have it: a number, a word, or three numbers.
pub enum Cell {
    Num(f32),
    Whole(i32),
    Word(String),
    Color([f32; 3]),
    Three(Vec3),
}
pub fn cells(p: &Params, mut put: impl FnMut(&str, Cell)) {
    let turned = |a: &Attr, v: f32| if a.unit == Unit::Angle { v.to_radians() } else { v };
    let mut i = 0;
    while i < p.0.len() {
        let a = &p.0[i];
        let at = i;
        let three = || [0, 1, 2].map(|k| if let Some(Val::F(v)) = p.0.get(at + k).map(|a| a.val) { turned(a, v) } else { 0.0 });
        i += 1;
        match a.val {
            Val::F(_) if a.key.ends_with(".R") => {
                put(&a.key[..a.key.len() - 2], Cell::Color(three()));
                i += 2;
            }
            Val::F(_) if a.key.ends_with(".X") => {
                put(&a.key[..a.key.len() - 2], Cell::Three(Vec3::from(three())));
                i += 2;
            }
            Val::F(v) => put(a.key, Cell::Num(turned(a, v))),
            Val::I(v) => put(a.key, Cell::Whole(v)),
            Val::B(v) => put(a.key, Cell::Whole(v as i32)),
            Val::C(v) => put(a.key, Cell::Word(code(a.key, v, a.choices.get(v).copied().unwrap_or("")))),
        }
    }
}
/// Takes over what a file says about these settings.
pub fn take(p: &mut Params, num: &HashMap<String, f32>, vec: &HashMap<String, Vec3>, text: &HashMap<String, String>) {
    for a in &mut p.0 {
        let back = |v: f32| if a.unit == Unit::Angle { v.to_degrees() } else { v };
        let axis = a.key.rsplit_once('.').and_then(|(b, c)| Some((b, "XYZRGB".find(c)? % 3)));
        let v = num.get(a.key).copied().or_else(|| axis.and_then(|(b, k)| vec.get(b).map(|v| v[k])));
        match &mut a.val {
            Val::C(k) => {
                let word = text.get(a.key).and_then(|t| (0..a.choices.len()).find(|i| code(a.key, *i, a.choices[*i]).eq_ignore_ascii_case(t)));
                if let Some(w) = word.or(v.map(|v| v.max(0.0) as usize)).filter(|w| *w < a.choices.len()) {
                    *k = w;
                }
            }
            x => {
                // The original marks a setting that was never touched with this number.
                let Some(v) = v.filter(|v| v.is_finite() && *v != -666.0) else { continue };
                match x {
                    Val::F(x) => *x = back(v).clamp(a.min, a.max),
                    Val::I(x) => *x = v.clamp(a.min, a.max).round() as i32,
                    Val::B(x) => *x = v != 0.0,
                    Val::C(_) => {}
                }
            }
        }
    }
}
pub fn read_fur(num: &HashMap<String, f32>, vec: &HashMap<String, Vec3>, text: &HashMap<String, String>) -> Fur {
    let mut f = Fur::default();
    take(&mut f.p, num, vec, text);
    // Without a number of its own the tip is as strong as the root.
    for (tip, root) in [("kinkAmpTip", "kinkAmp"), ("frizAmpTip", "frizAmp")] {
        if num.get(tip).is_none_or(|v| *v == -666.0) {
            let v = f.p.f(root);
            f.p.set(tip, v);
        }
    }
    f
}

// ---------------------------------------------------------------- what the buttons do

/// Guides with a selected point, and nothing when none is selected.
fn marked(m: &Mesh) -> Vec<usize> {
    let f = m.vert_flags(&m.sel_v);
    (0..m.curves.len()).filter(|i| hair::is_guide(&m.curves[*i]) && m.curves[*i].v.iter().any(|v| f[*v as usize])).collect()
}
impl App {
    pub fn hair_can(&self, w: &str) -> bool {
        let m = self.scene.mesh();
        match w.split(' ').next().unwrap_or(w) {
            "color" | "set" | "unhide" | "hiderest" | "hide" => m.is_some_and(|m| m.curves.iter().any(hair::is_guide)),
            "fur" | "tex" => m.is_some_and(|m| !m.polys.is_empty()),
            _ => true,
        }
    }
    pub fn hair_on(&self, w: &str) -> bool {
        match w {
            "defer" => self.comb.defer,
            "back" => self.comb.back,
            "collide" => self.comb.collide,
            _ => false,
        }
    }
    pub fn hair_do(&mut self, w: &str) -> bool {
        let (k, v) = w.split_once(' ').unwrap_or((w, ""));
        match k {
            "defer" => self.comb.defer = !self.comb.defer,
            "back" => self.comb.back = !self.comb.back,
            "collide" => self.comb.collide = !self.comb.collide,
            "fur" => self.grow_fur(v.parse().unwrap_or(0).min(PRESETS.len() - 1)),
            "tex" => {
                let Some(e) = ["furVector", "furDirection", "furLength"].into_iter().find(|e| *e == v) else { return false };
                self.fur_texture(e);
            }
            "color" => {
                let c = self.comb.color;
                self.edit("Set Guide Color", |m, _| {
                    let l = hair::chosen(m);
                    if l.is_empty() {
                        return Err("There are no guides yet".into());
                    }
                    let v: Vec<u32> = l.iter().flat_map(|i| m.curves[*i].v.clone()).collect();
                    let map = m.map_mut(LOOK);
                    v.iter().for_each(|v| map.val[*v as usize] = pack(c));
                    Ok(())
                });
            }
            "hide" | "hiderest" | "unhide" => self.edit(["Hide Selected Guides", "Hide Unselected Guides", "Unhide Guides"][if k == "hide" { 0 } else if k == "hiderest" { 1 } else { 2 }], |m, _| {
                let l = marked(m);
                if l.is_empty() && k != "unhide" {
                    return Err("Select points of some guides first".into());
                }
                let all: Vec<usize> = (0..m.curves.len()).filter(|i| hair::is_guide(&m.curves[*i])).collect();
                for i in all {
                    let away = match k {
                        "hide" => l.contains(&i),
                        "hiderest" => !l.contains(&i),
                        _ => false,
                    };
                    // What is hidden already stays hidden until it is shown again.
                    if !away && k != "unhide" {
                        continue;
                    }
                    let v = m.curves[i].v.clone();
                    let map = m.map_mut(LOOK);
                    for v in v {
                        let x = &mut map.val[v as usize];
                        // One stands for "no colour of its own".
                        *x = if away { -x.abs().max(1.0) } else if unpack(*x).is_some() { x.abs() } else { 0.0 };
                    }
                }
                if k == "hide" {
                    m.sel_v.clear();
                }
                Ok(())
            }),
            "set" => {
                let mut told = String::new();
                self.edit("Assign Set", |m, _| {
                    let l = hair::chosen(m);
                    if l.is_empty() {
                        return Err("There are no guides yet".into());
                    }
                    let n = l.len();
                    let name = (1..).map(|k| if k == 1 { "Guides".to_string() } else { format!("Guides {k}") }).find(|n| !m.sets.iter().any(|s| s.name == *n)).unwrap();
                    let v = l.iter().flat_map(|i| m.curves[*i].v.clone()).collect();
                    told = format!("{n} guides are kept in the selection set {name}");
                    m.sets.push(SelSet { name, mode: 0, v, bit: 0 });
                    Ok(())
                });
                if !told.is_empty() {
                    self.say(told);
                }
            }
            _ => return false,
        }
        true
    }
    /// Fur on the active mesh, in a group of its own. A second time only the settings change.
    fn grow_fur(&mut self, k: usize) {
        let Some(id) = self.active().filter(|i| self.scene.get(*i).and_then(|i| i.mesh()).is_some_and(|m| !m.polys.is_empty())) else {
            return self.warn("Fur needs a mesh with polygons. Add a shape first");
        };
        self.remember("Grow Fur");
        self.drop_tool();
        self.scene.settle();
        let mut f = Fur::preset(k);
        // Very small and very large things get hair of a fitting length.
        let w = self.scene.world(id);
        let size = self.scene.mesh().and_then(|m| m.bounds_all()).map_or(1.0, |(a, b)| (w.transform_vector3(b - a)).abs().max_element());
        let fit = if size < 0.5 { size / 0.5 } else if size > 3.0 { size / 3.0 } else { 1.0 };
        for n in ["dist", "length", "clumpSize", "guideRange"] {
            let v = f.p.f(n);
            f.p.set(n, v * fit.max(1e-4));
        }
        let old = self.scene.layers.iter().find(|l| {
            matches!(l.kind, Kind::Fur(_)) && self.scene.layer(l.up).is_some_and(|g| matches!(&g.kind, Kind::Group { by: By::All, item: Some(i) } if *i == id))
        });
        let at = match old.map(|l| l.id) {
            Some(l) => {
                let l = self.scene.layer_mut(l).unwrap();
                if let Kind::Fur(was) = &mut l.kind {
                    f.length_map = was.length_map.clone();
                    f.density_map = was.density_map.clone();
                    **was = f;
                }
                l.on = true;
                l.id
            }
            None => {
                let top = self.scene.below_shader();
                let g = self.scene.add_layer(Kind::Group { by: By::All, item: Some(id) }, RENDER, top);
                self.scene.layer_mut(g).unwrap().name = format!("Fur on {}", self.scene.get(id).unwrap().name);
                self.scene.add_layer(Kind::Fur(Box::new(f)), g, None)
            }
        };
        let g = self.scene.layer(at).map_or(RENDER, |l| l.up);
        self.tree.open.extend([g, RENDER]);
        self.picked = vec![at];
        self.focus = Focus::Layer;
        self.low = LowTab::Properties;
        self.show_colors();
        self.say(format!("{} grows on the mesh. Its settings are in Properties; the view shows a tenth of the hairs", PRESETS[k]));
    }
    /// A new picture that changes the fur of the current material.
    fn fur_texture(&mut self, effect: &str) {
        self.remember("Add Fur Texture");
        self.drop_tool();
        self.scene.settle();
        if !self.need_uv() {
            return self.warn("This needs a mesh with polygons");
        }
        let k = self.tex_mat();
        // Straight up, and as long as the layer says.
        let (name, c) = match effect {
            "furLength" => ("Fur Length", [255, 255, 255]),
            "furDirection" => ("Fur Direction", [128, 128, 255]),
            _ => ("Fur Vector", [128, 128, 255]),
        };
        self.scene.images.push(Picture::plain(name, 512, c));
        let g = self.scene.need_group(k);
        let pic = Some(self.scene.images.len() - 1);
        let id = self.scene.add_layer(Kind::Image { pic, low: 0.0, high: 1.0, alpha: 0 }, g, None);
        self.scene.layer_mut(id).unwrap().effect = effect.into();
        self.tree.open.extend([g, RENDER]);
        self.picked = vec![id];
        self.focus = Focus::Layer;
        self.low = LowTab::Properties;
        self.say(format!("{name} is chosen: the brushes of the Paint shelf now paint on it"));
    }
    /// Settings of the hair brushes on the tab.
    pub fn comb_form(&mut self, ui: &mut Ui, w: &str) {
        match w {
            "comb" => _ = num_row(ui, "Tip Falloff", &mut self.comb.tip, Unit::Pct, 0.0, 20.0),
            "lift" => _ = num_row(ui, "Collide offset", &mut self.comb.offset, Unit::Dist, 0.0, 1e3),
            _ => _ = color_row(ui, "Guide Color", &mut self.comb.color),
        }
    }
}
pub fn about(w: &str) -> &'static str {
    match w {
        "defer" => "The fur waits until the brush is let go",
        "back" => "The brushes also take guides on the far side",
        "collide" => "Guides never go below the surface",
        "color" => "Gives the chosen guides, or all of them, the color above",
        "set" => "Keeps the chosen guides as a selection set",
        "hide" => "Guides with selected points go out of sight",
        "hiderest" => "Only guides with selected points stay in sight",
        "unhide" => "All guides can be seen again",
        "tex furVector" => "A picture that leads the hairs and sets how long they are",
        "tex furDirection" => "A picture that leads the hairs",
        "tex furLength" => "A picture that makes hairs shorter where it is dark",
        "fur 0" | "fur 1" | "fur 2" | "fur 3" => "Makes the active mesh grow hair; the settings stay open to change",
        _ => "",
    }
}
