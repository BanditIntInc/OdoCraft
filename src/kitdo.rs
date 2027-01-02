//! What the words of `kits.txt` do: brushes, maps, texture positions, mirror images, names of many
//! items, and fusions that follow their source meshes.
use crate::app::*;
use crate::cmds::Ext;
use crate::mesh::*;
use crate::paint::{Brush, MASK};
use crate::scene::*;
use glam::{Vec2, Vec3};
use std::sync::Arc;

/// The name of a mask that is switched off.
const OFF: &str = "Mask (off)";

impl App {
    /// Could this word do anything now?
    pub fn kit_can(&self, w: &str) -> bool {
        let k = w.split(' ').next().unwrap_or(w);
        let mesh = self.scene.mesh();
        let sel = || self.scene.sel.iter().filter_map(|i| self.scene.get(*i));
        match k {
            "fuse" => self.scene.items.iter().filter(|i| i.fuse.is_none() && i.mesh().is_some_and(|m| !m.polys.is_empty())).count() > 1,
            "role" => sel().any(|i| i.mesh().is_some()),
            "sources" | "unfuse" => sel().any(|i| i.fuse.is_some()),
            "uvview" | "uvspread" => mesh.is_some_and(|m| !m.polys.is_empty()),
            "uvalign" | "uvturn" | "uvorigin" | "uvmirror" => mesh.is_some_and(|m| m.has_uv()),
            "maskclear" | "maskflip" => mesh.is_some_and(|m| m.maps.iter().any(|k| k.name == MASK)),
            "mapclear" | "mapdelete" | "mapsmooth" => mesh.is_some_and(|m| m.map(&self.paint.map).is_some()),
            "image" => self.scene.tex_of(self.tex_mat()).is_some(),
            "group" | "mirror" => !self.scene.sel.is_empty(),
            "matchall" => self.scene.sel.len() > 1,
            "mirrorcopy" => self.active().is_some() || sel().any(|i| i.mesh().is_some()),
            "mergecopy" => sel().any(|i| matches!(i.what, What::Instance(_))),
            "planefit" => mesh.is_some_and(|m| m.sel_count(self.mode) > 0),
            "newmap" => mesh.is_some(),
            "hair" => self.hair_can(w.split_once(' ').map_or("", |x| x.1)),
            "grain" => self.grain_can(w.split_once(' ').map_or("", |x| x.1)),
            "b" => match Brush::ALL.into_iter().find(|b| Some(b.label()) == w.split_once(' ').map(|x| x.1)) {
                Some(Brush::SketchGuides) => mesh.is_some_and(|m| !m.polys.is_empty()),
                Some(b) if b.on_hair() => mesh.is_some_and(|m| m.curves.iter().any(crate::hair::is_guide)),
                Some(b) if b.on_grains() && b != Brush::GrainPaint => mesh.is_some_and(|m| !crate::comb::loose(m).is_empty()),
                _ => true,
            },
            _ => true,
        }
    }
    pub fn kit_on(&self, w: &str) -> bool {
        let (k, v) = w.split_once(' ').unwrap_or((w, ""));
        match k {
            "b" => self.paint.brush.is_some_and(|b| b.label() == v) && !(v == "Weight" && self.paint.value <= 0.0),
            "weighterase" => self.paint.brush == Some(Brush::Weight) && self.paint.value <= 0.0,
            "maskon" => !self.scene.mesh().is_some_and(|m| m.maps.iter().any(|k| k.name == OFF)),
            "deform" => self.deform,
            "udim" => self.flat.udim,
            "autoselect" => self.desk.auto_select,
            "role" => {
                let n = v.parse().unwrap_or(0u8);
                n > 0 && self.scene.sel.last().and_then(|i| self.scene.get(*i)).is_some_and(|i| i.role == n)
            }
            _ => self.menu_on(w),
        }
    }
    /// Runs a word of `kits.txt`; what it does not know goes to the menu. False when nothing is called this.
    pub fn kit_do(&mut self, w: &str) -> bool {
        let (k, v) = w.split_once(' ').unwrap_or((w, ""));
        let n = v.parse::<usize>().unwrap_or(0);
        match k {
            "nop" => {}
            "setvalue" => {
                self.drop_tool();
                self.paint.value = if self.paint.value <= 0.0 { 1.0 } else { self.paint.value };
                self.paint.brush = Some(Brush::Weight);
            }
            "b" => {
                let Some(b) = Brush::ALL.into_iter().find(|b| b.label() == v) else { return false };
                let same = self.kit_on(w);
                self.drop_tool();
                if b == Brush::Weight && self.paint.value <= 0.0 {
                    self.paint.value = 1.0;
                }
                self.paint.brush = (!same).then_some(b);
                if !same && self.item_mode() && (b.on_hair() || b.on_grains()) {
                    self.mode = Mode::Vert;
                }
            }
            "weighterase" => {
                let same = self.kit_on(w);
                self.drop_tool();
                self.paint.value = if same { 1.0 } else { 0.0 };
                self.paint.brush = (!same).then_some(Brush::Weight);
            }
            "maskerase" => {
                self.drop_tool();
                self.paint.brush = Some(Brush::Mask);
                self.say(crate::ui::key_names("Hold Ctrl while painting to take the mask away"));
            }
            "maskon" | "maskflip" | "maskclear" => self.mask_do(k),
            "newmap" => {
                let l: Vec<String> = self.scene.mesh().map(|m| crate::wool::plain_maps(m)).unwrap_or_default();
                let name = (1..).map(|k| if k == 1 { "Weight".to_string() } else { format!("Weight {k}") }).find(|n| !l.contains(n)).unwrap();
                let new = name.clone();
                self.edit("New Weight Map", |m, _| {
                    m.map_mut(&new);
                    Ok(())
                });
                if self.scene.mesh().is_some() {
                    self.paint.map = name;
                }
            }
            "mapclear" | "mapdelete" | "mapsmooth" => self.map_do(k),
            "deform" => self.deform = !self.deform,
            "image" => {
                let Some(t) = self.scene.tex_of(self.tex_mat()) else {
                    self.warn("This material has no image yet");
                    return true;
                };
                self.remember(if v == "invert" { "Invert Image" } else { "Clear Image" });
                if let Some(i) = self.scene.images.get_mut(t) {
                    for c in Arc::make_mut(&mut i.px).chunks_exact_mut(4) {
                        (0..3).for_each(|k| c[k] = if v == "invert" { 255 - c[k] } else { 255 });
                        if v != "invert" {
                            c[3] = 255;
                        }
                    }
                }
            }
            "role" => {
                let l: Vec<u32> = self.scene.sel.iter().copied().filter(|i| self.scene.get(*i).is_some_and(|i| i.mesh().is_some() && i.fuse.is_none())).collect();
                if l.is_empty() {
                    self.warn("Select meshes in the item list first");
                    return true;
                }
                self.remember("Set Mesh Role");
                l.iter().for_each(|i| self.scene.get_mut(*i).unwrap().role = n.min(3) as u8);
                self.say(["The meshes have no role any more", "These meshes form the body", "These meshes are cut out of the body", "Only what lies inside these meshes stays"][n.min(3)]);
            }
            "autoselect" => self.desk.auto_select = !self.desk.auto_select,
            "fuse" => self.new_fusion(),
            "sources" => {
                let l: Vec<u32> = self.scene.sel.iter().filter_map(|i| self.scene.get(*i)).filter_map(|i| i.fuse.as_ref()).flat_map(|f| f.of.clone()).filter(|i| self.scene.get(*i).is_some()).collect();
                if l.is_empty() {
                    self.warn("Select a fusion in the item list first");
                    return true;
                }
                self.remember("Select Source Meshes");
                if !self.item_mode() {
                    self.run(Cmd::Mode(Mode::Item));
                }
                self.select_items(l);
            }
            "unfuse" => self.unfuse(v == "copy"),
            "uvview" => self.view_uv(),
            "uvspread" => {
                self.run(Cmd::X(Ext::Uv(5)));
                if !self.note.1 {
                    self.run(Cmd::X(Ext::UvRelax));
                }
            }
            "uvalign" | "uvorigin" | "uvturn" | "uvmirror" => self.uv_place(k, n),
            "unmapped" => {
                if self.mode != Mode::Poly {
                    self.run(Cmd::Mode(Mode::Poly));
                }
                let mut n = 0;
                self.edit("Select Unmapped", |m, _| {
                    let l: Vec<u32> = (0..m.polys.len()).filter(|p| m.polys[*p].uvs().is_none()).map(|p| p as u32).collect();
                    n = l.len();
                    m.clear_sel();
                    m.sel_p = l;
                    Ok(())
                });
                if !self.note.1 {
                    self.say(format!("{n} polygons have no texture positions"));
                }
            }
            "udim" => self.flat.udim = !self.flat.udim,
            "group" => {
                let l = self.scene.sel.clone();
                if l.is_empty() {
                    self.warn("Select items first");
                    return true;
                }
                self.remember("Group Selected");
                self.drop_tool();
                let g = self.scene.add("Group", What::Group);
                l.into_iter().for_each(|i| self.reparent(i, Some(g)));
                self.scene.sel = vec![g];
            }
            "matchall" => (0..3).for_each(|k| self.run(Cmd::X(Ext::Match(k)))),
            "mirror" => {
                if self.scene.sel.is_empty() {
                    self.warn("Select items first");
                    return true;
                }
                self.remember("Mirror Item");
                self.drop_tool();
                let l = self.scene.sel.clone();
                l.into_iter().for_each(|i| self.flip_item(i, n.min(2)));
            }
            "mirrorcopy" => {
                if self.scene.sel.iter().all(|i| self.scene.shape(*i).is_none()) {
                    self.scene.sel = self.active().into_iter().collect();
                }
                let n = self.scene.items.len();
                self.run(Cmd::X(Ext::Instance));
                if self.scene.items.len() > n {
                    let l = self.scene.sel.clone();
                    l.into_iter().for_each(|i| self.flip_item(i, 0));
                    self.say("The instance follows every change, mirrored on X");
                }
            }
            "mergecopy" => self.merge_copy(),
            "planefit" => {
                let (Some(m), Some(id)) = (self.scene.mesh().cloned(), self.active()) else { return true };
                let f = m.vert_flags(&m.sel_as_verts(self.mode));
                let n: Vec3 = (0..m.polys.len()).filter(|p| m.polys[*p].v.iter().all(|v| f[*v as usize])).map(|p| m.normal(p)).sum();
                let n = self.scene.world(id).transform_vector3(n).abs();
                if n.length() < 1e-6 {
                    self.warn("Select at least one whole polygon first");
                    return true;
                }
                let a = (0..3).max_by(|a, b| n[*a].total_cmp(&n[*b])).unwrap();
                self.views.iter_mut().for_each(|w| w.plane = Some(a));
                self.say(format!("New shapes now stand on the plane across {}", ["X", "Y", "Z"][a]));
            }
            _ => return self.menu_do(w),
        }
        true
    }
    fn mask_do(&mut self, k: &str) {
        let name = match k {
            "maskon" => "Enable Mask",
            "maskflip" => "Invert Mask",
            _ => "Clear Mask",
        };
        self.edit(name, |m, _| {
            match k {
                "maskon" => {
                    let (from, to) = if m.maps.iter().any(|k| k.name == OFF) { (OFF, MASK) } else { (MASK, OFF) };
                    m.maps.iter_mut().find(|k| k.name == from).ok_or("Paint a mask first")?.name = to.into();
                }
                "maskflip" => {
                    let k = m.maps.iter_mut().find(|k| k.name == MASK).ok_or("Paint a mask first")?;
                    k.val.iter_mut().for_each(|v| *v = 1.0 - *v);
                }
                _ => {
                    let n = m.maps.len();
                    m.maps.retain(|k| k.name != MASK && k.name != OFF);
                    if m.maps.len() == n {
                        return Err("There is no mask".into());
                    }
                }
            }
            Ok(())
        });
    }
    fn map_do(&mut self, k: &str) {
        let name = self.paint.map.clone();
        let what = match k {
            "mapclear" => "Clear Weight Map",
            "mapdelete" => "Take Weight Map Away",
            _ => "Smooth Weights",
        };
        self.edit(what, |m, mode| {
            let old = m.map(&name).ok_or("There is no weight map")?.val.clone();
            match k {
                "mapclear" => m.map_mut(&name).val.iter_mut().for_each(|v| *v = 0.0),
                "mapdelete" => m.maps.retain(|k| k.name != name),
                _ => {
                    let (t, l) = (m.topo(), m.work_verts(mode));
                    let to = &mut m.map_mut(&name).val;
                    for v in l {
                        let n = &t.vverts[v as usize];
                        if !n.is_empty() {
                            let mid = n.iter().map(|x| old[*x as usize]).sum::<f32>() / n.len() as f32;
                            to[v as usize] = (old[v as usize] + mid) * 0.5;
                        }
                    }
                }
            }
            Ok(())
        });
    }

    // ------------------------------------------------------------ texture positions
    fn view_uv(&mut self) {
        let Some(id) = self.active() else { return self.warn("Add a mesh first") };
        let (view, w) = (self.last_view, self.scene.world(id));
        self.edit("Project from View", |m, _| {
            let l = m.work_polys();
            let mut pts: Map<u32, Vec2> = Map::default();
            for p in &l {
                for v in &m.polys[*p as usize].v {
                    let (q, d) = view.project(w.transform_point3(m.pos[*v as usize]));
                    if d <= 0.0 {
                        return Err("Part of the mesh lies behind the view".into());
                    }
                    pts.insert(*v, Vec2::new(q.x, -q.y));
                }
            }
            let (a, b) = pts.values().fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |x, p| (x.0.min(*p), x.1.max(*p)));
            let s = (b - a).max_element();
            if l.is_empty() || !s.is_finite() || s <= 0.0 {
                return Err("There are no polygons yet".into());
            }
            for p in l {
                let q = &mut m.polys[p as usize];
                q.uv = q.v.iter().map(|v| (*v, (pts[v] - a) / s)).collect();
            }
            Ok(())
        });
    }
    fn uv_place(&mut self, k: &str, n: usize) {
        let mid = self.flat.middle;
        let name = match k {
            "uvalign" => ["Align Top", "Align Bottom", "Align Left", "Align Right"][n.min(3)],
            "uvorigin" => "Move UVs to Origin",
            "uvturn" => "Turn UVs",
            _ => ["Mirror U", "Mirror V"][n.min(1)],
        };
        self.edit(name, |m, mode| {
            let at = crate::flat::corners(m, mode);
            let pts: Vec<Vec2> = at.iter().filter_map(|(q, v)| m.polys[*q].uv_of(*v)).collect();
            if pts.is_empty() {
                return Err("These parts have no texture positions yet".into());
            }
            let (a, b) = pts.iter().fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |x, p| (x.0.min(*p), x.1.max(*p)));
            let c = (a + b) * 0.5;
            for (q, v) in at {
                let Some(u) = m.polys[q].uv.iter_mut().find(|x| x.0 == v).map(|x| &mut x.1) else { continue };
                *u = match (k, n) {
                    ("uvalign", 0) => Vec2::new(u.x, b.y),
                    ("uvalign", 1) => Vec2::new(u.x, a.y),
                    ("uvalign", 2) => Vec2::new(a.x, u.y),
                    ("uvalign", _) => Vec2::new(b.x, u.y),
                    ("uvorigin", _) => *u - a,
                    ("uvturn", 2) => c * 2.0 - *u,
                    ("uvturn", _) => c + Vec2::new(u.y - c.y, c.x - u.x),
                    (_, 0) => Vec2::new(2.0 * mid - u.x, u.y),
                    _ => Vec2::new(u.x, 2.0 * mid - u.y),
                };
            }
            Ok(())
        });
    }

    // ------------------------------------------------------------ items
    /// Turns an item into its own mirror image across a plane through the origin of its parent.
    fn flip_item(&mut self, id: u32, a: usize) {
        let Some(i) = self.scene.get_mut(id) else { return };
        i.pos[a] = -i.pos[a];
        i.scl[a] = -i.scl[a];
        (0..3).filter(|k| *k != a).for_each(|k| i.rot[k] = -i.rot[k]);
    }
    /// Puts instances into the mesh they show, and joins points that meet on the seam.
    fn merge_copy(&mut self) {
        let l: Vec<u32> = self.scene.sel.iter().copied().filter(|i| self.scene.get(*i).is_some_and(|i| matches!(i.what, What::Instance(_)))).collect();
        if l.is_empty() {
            return self.warn("Select an instance first");
        }
        self.remember("Merge Instance");
        self.drop_tool();
        for id in l {
            let Some(What::Instance(of)) = self.scene.get(id).map(|i| i.what.clone()) else { continue };
            let Some(m) = self.scene.get(of).and_then(|i| i.mesh()).cloned() else { continue };
            let mut add = self.moved(id, of);
            // A mirrored copy is inside out.
            if (self.scene.world(of).inverse() * self.scene.world(id)).determinant() < 0.0 {
                add.polys.iter_mut().for_each(|p| p.v.reverse());
            }
            let mut m = (*m).clone();
            let first = m.pos.len() as u32;
            m.append(&add);
            let near = (m.bounds_all().map(|(a, b)| (b - a).length()).unwrap_or(1.0) * 1e-5).max(1e-7);
            let cell = |p: Vec3| (p / (near * 4.0)).round().to_array().map(|x| x as i64);
            let mut at: Map<[i64; 3], Vec<u32>> = Map::default();
            (0..first).for_each(|v| at.entry(cell(m.pos[v as usize])).or_default().push(v));
            let mut map: Vec<u32> = (0..m.pos.len() as u32).collect();
            for v in first..m.pos.len() as u32 {
                let p = m.pos[v as usize];
                let c = cell(p);
                let found = (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| [x, y, z]))).filter_map(|d| at.get(&[c[0] + d[0], c[1] + d[1], c[2] + d[2]])).flatten().find(|o| m.pos[**o as usize].distance(p) < near);
                if let Some(o) = found {
                    map[v as usize] = *o;
                }
            }
            m.weld(&map, false);
            self.scene.set_mesh(of, m);
            let up = self.scene.get(id).and_then(|i| i.parent);
            self.scene.items.iter_mut().filter(|i| i.parent == Some(id)).for_each(|i| i.parent = up);
            self.scene.items.retain(|i| i.id != id);
            self.scene.sel = vec![of];
        }
    }
    /// 0 rename, 1 replace, 2 number, 3 prefix, 4 suffix, 5 cut the start, 6 cut the end.
    pub fn rename_all(&mut self, f: &Names, how: u8) {
        self.remember("Rename Items");
        for (k, id) in self.scene.sel.clone().into_iter().enumerate() {
            let Some(i) = self.scene.get(id) else { continue };
            let old = i.name.clone();
            let new = match how {
                0 => f.to.clone(),
                1 => swap(&old, &f.find, &f.with, f.any_case),
                2 => format!("{old}{}{:0w$}", f.sep, f.start as usize + k, w = f.digits as usize),
                3 => format!("{}{}{old}", f.add, f.sep2),
                4 => format!("{old}{}{}", f.sep2, f.add),
                5 => old.chars().skip(f.count as usize).collect(),
                _ => old.chars().take(old.chars().count().saturating_sub(f.count as usize)).collect(),
            };
            // A name is never left empty.
            if !new.trim().is_empty() && new != old {
                self.scene.get_mut(id).unwrap().name.clear();
                let free = self.scene.free_name(&new);
                self.scene.get_mut(id).unwrap().name = free;
            }
        }
    }

    // ------------------------------------------------------------ fusion
    /// A new mesh made of the meshes with a role; it follows every change of them.
    fn new_fusion(&mut self) {
        let solid = |i: &Item| i.fuse.is_none() && i.mesh().is_some_and(|m| !m.polys.is_empty());
        let used = |s: &Scene, id: u32| s.items.iter().any(|f| f.fuse.as_ref().is_some_and(|f| f.of.contains(&id)));
        let pick = |s: &Scene, f: &dyn Fn(&Item) -> bool| -> Vec<u32> {
            let l: Vec<u32> = s.sel.iter().copied().filter(|i| s.get(*i).is_some_and(|i| solid(i) && f(i))).collect();
            if l.len() > 1 { l } else { s.items.iter().filter(|i| solid(i) && f(i) && !used(s, i.id)).map(|i| i.id).collect() }
        };
        let mut of = pick(&self.scene, &|i| i.role > 0);
        let plain = of.len() < 2;
        if plain {
            // Without roles the first mesh is the body and the others are cut out of it.
            of = pick(&self.scene, &|_| true);
        }
        if of.len() < 2 {
            return self.warn("A fusion needs two meshes. Add a second one with New Mesh");
        }
        self.remember("New Fusion");
        self.drop_tool();
        for (k, i) in of.iter().enumerate() {
            let i = self.scene.get_mut(*i).unwrap();
            if plain && i.role == 0 {
                i.role = if k == 0 { 1 } else { 2 };
            }
        }
        if !of.iter().any(|i| self.scene.get(*i).is_some_and(|i| i.role == 1)) {
            self.scene.get_mut(of[0]).unwrap().role = 1;
        }
        let size = of.iter().filter_map(|i| self.scene.get(*i)?.mesh()?.bounds_all()).map(|(a, b)| (b - a).length()).fold(0.0, f32::max);
        let id = self.scene.add("Fusion Item", What::Mesh(Default::default()));
        self.scene.get_mut(id).unwrap().fuse = Some(Fuse { of: of.clone(), round: size * 0.02, detail: 64, seen: 0 });
        if !self.fuse_now(id) {
            self.run(Cmd::Undo);
            return self.warn("Nothing would be left over. Let the meshes overlap");
        }
        of.iter().for_each(|i| self.scene.get_mut(*i).unwrap().visible = false);
        if !self.item_mode() {
            self.run(Cmd::Mode(Mode::Item));
        }
        if self.desk.auto_select {
            self.select_items(vec![id]);
        }
        self.say("The fusion follows its source meshes. Press Select Source Meshes, then move them");
    }
    fn unfuse(&mut self, copy: bool) {
        let l: Vec<u32> = self.scene.sel.iter().copied().filter(|i| self.scene.get(*i).is_some_and(|i| i.fuse.is_some())).collect();
        if l.is_empty() {
            return self.warn("Select a fusion in the item list first");
        }
        self.remember("Convert Fusion");
        self.drop_tool();
        let mut new = vec![];
        for id in l {
            if copy {
                let i = self.scene.get(id).unwrap().clone();
                let k = self.scene.add(&format!("{} Mesh", i.name), i.what.clone());
                let t = self.scene.get_mut(k).unwrap();
                (t.pos, t.rot, t.scl, t.parent, t.level) = (i.pos, i.rot, i.scl, i.parent, i.level);
                new.push(k);
            } else {
                self.scene.get_mut(id).unwrap().fuse = None;
                new.push(id);
            }
        }
        self.select_items(new);
        self.say("This is an ordinary mesh now");
    }
    /// What the sources of a fusion look like now, as one number.
    fn fuse_key(&self, id: u32, f: &Fuse) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        let back = self.scene.world(id).inverse();
        for i in f.of.iter().filter_map(|i| self.scene.get(*i)) {
            (i.id, i.role, i.mesh().map(|m| Arc::as_ptr(m) as usize)).hash(&mut h);
            (back * self.scene.world(i.id)).to_cols_array().map(|x| (x * 1e5).round() as i64).hash(&mut h);
        }
        (f.round.to_bits(), f.detail).hash(&mut h);
        h.finish().max(1)
    }
    fn fuse_now(&mut self, id: u32) -> bool {
        let Some(f) = self.scene.get(id).and_then(|i| i.fuse.clone()) else { return false };
        let key = self.fuse_key(id, &f);
        let parts: Vec<(Mesh, u8)> =
            f.of.iter().filter_map(|i| self.scene.get(*i)).filter(|i| i.role > 0 && i.mesh().is_some_and(|m| !m.polys.is_empty())).map(|i| (self.moved(i.id, id), i.role)).collect();
        let made = crate::sdf::fuse_all(&parts, f.round, f.detail as usize);
        let good = made.is_ok();
        if let Ok(mut m) = made {
            let mat = parts.iter().find(|p| p.1 == 1).and_then(|p| p.0.polys.first()).map(|p| p.mat).unwrap_or(0);
            m.polys.iter_mut().for_each(|p| p.mat = mat);
            self.scene.set_mesh(id, m);
        }
        if let Some(f) = self.scene.get_mut(id).and_then(|i| i.fuse.as_mut()) {
            f.seen = key;
        }
        good
    }
    /// Brings fusions up to date once the mouse is let go.
    pub fn fuse_all(&mut self) {
        if !self.scene.items.iter().any(|i| i.fuse.is_some()) || self.ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let l: Vec<u32> = self.scene.items.iter().filter(|i| i.fuse.as_ref().is_some_and(|f| f.seen != self.fuse_key(i.id, f))).map(|i| i.id).collect();
        for id in l {
            self.fuse_now(id);
        }
    }
}

/// What the Rename form remembers.
#[derive(Clone)]
pub struct Names {
    pub to: String,
    pub find: String,
    pub with: String,
    pub any_case: bool,
    pub sep: String,
    pub start: u32,
    pub digits: u32,
    pub add: String,
    pub sep2: String,
    pub count: u32,
}
impl Default for Names {
    fn default() -> Self {
        Names { to: String::new(), find: String::new(), with: String::new(), any_case: false, sep: "_".into(), start: 0, digits: 1, add: String::new(), sep2: String::new(), count: 1 }
    }
}
fn swap(s: &str, find: &str, with: &str, any_case: bool) -> String {
    if !any_case {
        return s.replace(find, with);
    }
    let low = |c: char| c.to_lowercase().next().unwrap_or(c);
    let (l, f): (Vec<char>, Vec<char>) = (s.chars().collect(), find.chars().map(low).collect());
    let mut out = String::new();
    let mut i = 0;
    while i < l.len() {
        if !f.is_empty() && i + f.len() <= l.len() && (0..f.len()).all(|k| low(l[i + k]) == f[k]) {
            out += with;
            i += f.len();
        } else {
            out.push(l[i]);
            i += 1;
        }
    }
    out
}

pub fn about(w: &str) -> &'static str {
    if let Some(w) = w.strip_prefix("hair ") {
        return crate::wool::about(w);
    }
    if let Some(w) = w.strip_prefix("grain ") {
        return crate::sand::about(w);
    }
    match w {
        "fuse" => "Melts the meshes with a role into one body with rounded seams. It follows every change of them",
        "role 0" => "The selected meshes take no part in a fusion any more",
        "role 1" => "The selected meshes form the body",
        "role 2" => "The selected meshes are cut out of the body",
        "role 3" => "Only what lies inside the selected meshes stays",
        "autoselect" => "A new fusion is selected right away",
        "sources" => "Selects the meshes a fusion is made of",
        "unfuse" => "The fusion becomes an ordinary mesh",
        "unfuse copy" => "An ordinary mesh that looks like the fusion",
        "uvview" => "Lays the surface flat the way the view sees it",
        "uvspread" => "Opens the surface along its seams, then evens it out",
        "uvorigin" => "Moves the corner of the texture positions to zero",
        "unmapped" => "Selects polygons without texture positions",
        "udim" => "Shows the numbers of the tiles",
        "mirrorcopy" => "An instance that is the mirror image on X",
        "mergecopy" => "Puts the instance into the original mesh and joins the seam",
        "group" => "Puts the selected items into a new group",
        "matchall" => "Position, rotation and scale of the item selected last",
        "planefit" => "New shapes stand on the plane of the selected polygons",
        "plane" => "The work plane follows the view again",
        "newmap" => "An empty weight map to paint on",
        "act Origin" => "Tools work along the axes of the world",
        "act Local" => "Tools work along the axes of the item",
        "deform" => "Joints bend their meshes",
        _ => "",
    }
}
