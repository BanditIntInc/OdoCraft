//! Opening and saving: own scene format, original LXO/LXL scenes, OBJ and STL.
use crate::anim::{Key, Track};
use crate::mesh::*;
use crate::scene::*;
use crate::shade::{self, By, ENV, Kind, Layer as Shade, Pat, Pattern, Place, RENDER, Shader};
use glam::{Mat3, Vec3};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

/// What this program is called.
pub const APP: &str = "OdoCraft";
/// Ending of our own scene files, and the one they had before.
pub const EXT: &str = "ocraft";
pub const OLD_EXT: &str = "mcraft";
/// Can this file be saved again under the same name?
pub fn ours(p: &Path) -> bool {
    p.extension().is_some_and(|e| [EXT, OLD_EXT, "lxo"].iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// Writes next to the target first, so a failure never destroys the old file.
pub fn write_safely(p: &Path, data: &[u8]) -> Result<(), String> {
    let tmp = p.with_extension("saving");
    std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, p).map_err(|e| e.to_string())
}
/// Saves in the kind of file the name asks for.
pub fn save(p: &Path, s: &Scene) -> Result<(), String> {
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lxo")) { crate::lxo::save(p, s) } else { save_scene(p, s) }
}
/// Was this LXO file written by another program? Saving over it would lose what we do not know.
pub fn foreign(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lxo")) && std::fs::read(p).is_ok_and(|d| own_scene(&d).is_none())
}

/// Refuses to write what the reader could not take back: a number that is not finite is written as null, and fails there.
pub fn readable<T: serde::de::DeserializeOwned>(json: &[u8]) -> Result<(), String> {
    serde_json::from_slice::<T>(json).map(|_| ()).map_err(|_| "The scene holds a value that cannot be read back, such as a number that is not finite. Nothing was saved.".into())
}

pub fn save_scene(p: &Path, s: &Scene) -> Result<(), String> {
    #[derive(serde::Serialize)]
    struct File<'a> {
        format: &'a str,
        version: u32,
        scene: &'a Scene,
    }
    #[derive(serde::Deserialize)]
    struct Back {
        #[allow(dead_code)]
        scene: Scene,
    }
    let t = serde_json::to_string(&File { format: "odocraft-scene", version: 1, scene: s }).map_err(|e| e.to_string())?;
    readable::<Back>(t.as_bytes())?;
    write_safely(p, t.as_bytes())
}
/// Repairs what a damaged file may hold.
pub fn sound(mut s: Scene) -> Scene {
    if s.materials.is_empty() {
        s.materials.push(Material::default());
    }
    let n = s.materials.len();
    let k = s.images.len();
    // A picture whose dots do not match its size, or are too many, is replaced by a white placeholder.
    s.images.iter_mut().filter(|i| !i.sized()).for_each(|i| *i = Picture::plain(&i.name, 1, [255; 3]));
    s.materials.iter_mut().filter(|m| m.tex.is_some_and(|t| t >= k)).for_each(|m| m.tex = None);
    // A range that is not finite, or does not run forward, would make the frame clamps panic.
    let d = Time::default();
    if !(s.time.start.is_finite() && s.time.end.is_finite() && s.time.end > s.time.start) {
        (s.time.start, s.time.end) = (d.start, d.end);
    }
    // New items must not reuse a number that is taken; a repeated number gets a new one.
    // Numbers no real scene gets to count as wrong too, so that counting on from them cannot overflow.
    const TOP: u32 = 1 << 31;
    let mut next = s.items.iter().map(|i| i.id.saturating_add(1)).chain([s.next, 1]).filter(|n| *n <= TOP).max().unwrap_or(1);
    let mut seen = std::collections::HashSet::new();
    for i in &mut s.items {
        if i.id >= TOP || !seen.insert(i.id) {
            i.id = next;
            next += 1;
        }
    }
    s.next = next;
    let polys: Vec<(u32, usize)> = s.items.iter().map(|i| (i.id, i.mesh().map_or(0, |m| m.polys.len()))).collect();
    for i in &mut s.items {
        if let What::Replica(of, at) = &mut i.what {
            let keep = places_kept(at.len(), polys.iter().find(|p| p.0 == *of).map_or(0, |p| p.1));
            if keep < at.len() {
                std::sync::Arc::make_mut(at).truncate(keep);
            }
        }
    }
    s.check_layers();
    s.settle();
    for i in &mut s.items {
        if let What::Mesh(m) = &mut i.what
            && m.polys.iter().any(|p| p.mat as usize >= n)
        {
            std::sync::Arc::make_mut(m).polys.iter_mut().filter(|p| p.mat as usize >= n).for_each(|p| p.mat = 0);
        }
    }
    s
}

/// Opens any supported file. The text says what could not be taken over.
pub fn open(p: &Path) -> Result<(Scene, String), String> {
    let data = std::fs::read(p).map_err(|e| e.to_string())?;
    let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    match p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default().as_str() {
        "lxo" | "lxl" | "lxp" => match own_scene(&data) {
            Some(s) => Ok((sound(s), String::new())),
            None => read_lxo(&data, p.parent()),
        },
        "obj" => read_obj(&String::from_utf8_lossy(&data), &name, p.parent()),
        _ => {
            #[derive(serde::Deserialize)]
            struct File {
                scene: Scene,
            }
            let f: File = serde_json::from_slice(&data).map_err(|_| "This is not a scene file this app can read".to_string())?;
            Ok((sound(f.scene), String::new()))
        }
    }
}

// ---------------------------------------------------------------- LXO

struct Rd<'a>(&'a [u8], usize);
impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let r = self.0.get(self.1..self.1.checked_add(n)?)?;
        self.1 += n;
        Some(r)
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn f32(&mut self) -> Option<f32> {
        self.u32().map(f32::from_bits)
    }
    /// Index of variable size: two bytes, or four starting with FF.
    fn vx(&mut self) -> Option<u32> {
        if *self.0.get(self.1)? == 0xff { self.u32().map(|v| v & 0x00ff_ffff) } else { self.u16().map(|v| v as u32) }
    }
    fn text(&mut self) -> Option<String> {
        let rest = self.0.get(self.1..)?;
        let n = rest.iter().position(|b| *b == 0)?;
        self.1 += (n + 2) & !1;
        Some(String::from_utf8_lossy(&rest[..n]).into_owned())
    }
    fn left(&self) -> bool {
        self.1 < self.0.len()
    }
    fn chunk(&mut self, wide: bool) -> Option<([u8; 4], Rd<'a>)> {
        let id = self.take(4)?.try_into().ok()?;
        let n = if wide { self.u32()? as usize } else { self.u16()? as usize };
        let n = n.min(self.0.len() - self.1);
        let b = self.take(n)?;
        self.1 += n & 1;
        Some((id, Rd(b, 0)))
    }
}

/// The scene exactly as we saved it, when nothing else in the file was changed since.
pub fn own_scene(data: &[u8]) -> Option<Scene> {
    let mut r = Rd(data, 12);
    while r.left() {
        let at = r.1;
        let (id, mut c) = r.chunk(true)?;
        if &id == crate::lxo::OWN {
            let (v, m) = (c.u32()?, c.u32()?);
            return if v == 1 && m == crate::lxo::mark(&data[12..at]) { serde_json::from_slice(&c.0[c.1..]).ok() } else { None };
        }
    }
    None
}

/// Gives the scene's movement: which channel of which item follows which curve.
fn read_moves(mut r: Rd, names: &[String], out: &mut Vec<(u32, String, u32)>) -> Option<()> {
    r.text()?;
    r.text()?;
    r.u32()?;
    let mut item = 0;
    while let Some((id, mut c)) = r.chunk(false) {
        let n = match &id {
            b"ITEM" => {
                item = c.u32()?;
                continue;
            }
            b"CHAN" => c.vx().and_then(|n| names.get(n as usize).cloned()),
            b"CHNN" => c.text(),
            _ => continue,
        };
        if let (Some(n), Some(t), Some(e)) = (n, c.u16(), c.vx())
            && t & 16 > 0
        {
            out.push((item, n, e));
        }
    }
    Some(())
}
/// A curve: its number and its keys, with seconds as time.
fn read_curve(mut r: Rd) -> Option<(u32, Vec<Key>)> {
    let id = r.vx()?;
    r.u32()?;
    let mut l: Vec<Key> = vec![];
    while let Some((id, mut c)) = r.chunk(false) {
        match &id {
            b"KEY " => l.push(Key { t: c.f32()?, v: c.f32()?, ease: 0 }),
            b"IKEY" => l.push(Key { t: c.f32()?, v: c.u32()? as i32 as f32, ease: 0 }),
            b"TANO" => {
                c.u32()?;
                let t = c.u16()?;
                if let Some(k) = l.last_mut() {
                    k.ease = if t & 0x20 > 0 { 2 } else if t & 6 > 0 { 1 } else { 0 };
                }
            }
            _ => {}
        }
    }
    l.retain(|k| k.t.is_finite() && k.v.is_finite());
    l.sort_by(|a, b| a.t.total_cmp(&b.t));
    Some((id, l))
}

#[derive(Default)]
struct Rec {
    kind: String,
    name: String,
    id: u32,
    num: HashMap<String, f32>,
    vec: HashMap<String, Vec3>,
    text: HashMap<String, String>,
    links: Vec<(String, u32, u32)>,
    /// Curves over an input: channel and number of the curve.
    ramps: Vec<(String, u32)>,
}

fn read_item(mut r: Rd, names: &[String], junk: &mut usize) -> Option<Rec> {
    let mut i = Rec { kind: r.text()?, name: r.text()?, id: r.u32()?, ..Default::default() };
    while let Some((id, mut c)) = r.chunk(false) {
        match &id {
            b"LINK" => {
                if let (Some(g), Some(a), Some(b)) = (c.text(), c.u32(), c.u32()) {
                    i.links.push((g, a, b));
                }
            }
            b"CHNS" => {
                if let (Some(a), Some(b)) = (c.text(), c.text()) {
                    i.text.insert(a, b);
                }
            }
            b"GRAD" => {
                if let (Some(n), Some(e)) = (c.text(), c.vx()) {
                    i.ramps.push((n, e));
                }
            }
            // The same with the number of a name, or with the name itself.
            b"CHAN" | b"CHNL" => {
                let n = if &id == b"CHNL" { c.text() } else { c.vx().and_then(|n| names.get(n as usize).cloned()) };
                let (Some(n), Some(t)) = (n, c.u16()) else { continue };
                match t & 15 {
                    2 => {
                        if let Some(v) = c.f32() {
                            if v.is_finite() {
                                i.num.insert(n, v);
                            } else {
                                *junk += 1;
                            }
                        }
                    }
                    1 => {
                        c.u32().map(|v| i.num.insert(n, v as i32 as f32));
                    }
                    _ => {
                        c.text().map(|v| i.text.insert(n, v));
                    }
                }
            }
            b"CHNV" => {
                let (Some(n), Some(t), Some(k)) = (c.text(), c.u16(), c.u16()) else { continue };
                let mut v = Vec3::ZERO;
                for a in 0..k.min(3) as usize {
                    let _ = c.text();
                    if t & 15 == 2 {
                        let x = c.f32().unwrap_or(0.0);
                        v[a] = if x.is_finite() {
                            x
                        } else {
                            *junk += 1;
                            0.0
                        };
                    } else {
                        c.u32();
                    }
                }
                i.vec.insert(n, v);
            }
            _ => {}
        }
    }
    Some(i)
}

pub fn read_lxo(data: &[u8], dir: Option<&Path>) -> Result<(Scene, String), String> {
    let mut r = Rd(data, 0);
    let head = r.take(12).ok_or("The file is too short")?;
    if &head[..4] != b"FORM" || !matches!(&head[8..12], b"LXOB" | b"LXPM" | b"LXPR") {
        return Err("This is not an LXO scene".into());
    }
    struct Layer {
        mesh: Mesh,
        id: Option<u32>,
        name: String,
        level: u32,
        /// Polygon numbers in the file, because skipped polygons leave gaps.
        kept: Vec<Option<u32>>,
        tags: Vec<(u32, u16)>,
        /// The same for selection sets and for parts.
        picks: Vec<(u32, u16)>,
        parts: Vec<(u32, u16)>,
        /// Name of the texture map, and (point, polygon if special, position).
        map: Option<String>,
        uv: Vec<(u32, Option<u32>, glam::Vec2)>,
    }
    let (mut tags, mut names, mut layers, mut items) = (vec![], vec![], Vec::<Layer>::new(), vec![]);
    let (mut moves, mut ramps) = (vec![], HashMap::new());
    let (mut curves, mut damaged, mut cut) = (0, false, false);
    // The whole form is declared first; a file shorter than that was cut short.
    if Rd(data, 4).u32().is_none_or(|n| 8 + n as usize > data.len()) {
        cut = true;
    }
    let mut junk = 0;
    while r.left() {
        // A chunk that says it runs past the end of the file, or a header that is not all there, was cut short.
        if Rd(data, r.1 + 4).u32().is_none_or(|n| r.1 + 8 + n as usize > data.len()) {
            cut = true;
        }
        let Some((id, mut c)) = r.chunk(true) else { break };
        match &id {
            b"TAGS" => {
                while let Some(t) = c.text() {
                    tags.push(t);
                }
            }
            b"CHNM" => {
                c.u32();
                while let Some(t) = c.text() {
                    names.push(t);
                }
            }
            b"LAYR" => {
                c.take(16);
                let name = c.text().unwrap_or_default();
                c.u16();
                let level = c.f32().unwrap_or(2.0).round().clamp(0.0, 6.0) as u32;
                c.take(4 + 36);
                layers.push(Layer { mesh: Mesh::default(), id: c.u32(), name, level, kept: vec![], tags: vec![], picks: vec![], parts: vec![], map: None, uv: vec![] });
            }
            b"PNTS" => {
                if let Some(l) = layers.last_mut() {
                    while let (Some(x), Some(y), Some(z)) = (c.f32(), c.f32(), c.f32()) {
                        let p = [x, y, z].map(|v| if v.is_finite() { v } else { junk += 1; 0.0 });
                        l.mesh.pos.push(Vec3::from(p));
                    }
                }
            }
            b"POLS" => {
                let Some(l) = layers.last_mut() else { continue };
                let kind = c.take(4).unwrap_or_default();
                let subd = matches!(kind, b"PSUB" | b"SUBD" | b"CCSS" | b"PTCH");
                let face = subd || kind == b"FACE";
                let n = l.mesh.pos.len() as u32;
                l.kept.clear();
                while c.left() {
                    let Some(k) = c.u16() else { break };
                    let v: Option<Vec<u32>> = (0..k & 0x3ff).map(|_| c.vx()).collect();
                    let Some(v) = v else {
                        damaged = true;
                        break;
                    };
                    if v.iter().any(|v| *v >= n) {
                        damaged = true;
                        l.kept.push(None);
                    } else if face {
                        l.kept.push(Some(l.mesh.polys.len() as u32));
                        l.mesh.polys.push(Poly { v, subd, ..Default::default() });
                    } else if let Some(kind) = [(b"CURV", Line::Curve), (b"BEZR", Line::Bezier), (b"BSPL", Line::BSpline)].iter().find(|k| k.0 == kind && v.len() > 1).map(|k| k.1) {
                        l.kept.push(None);
                        let closed = v.len() > 3 && v.first() == v.last();
                        l.mesh.curves.push(Curve { v: v[..v.len() - closed as usize].to_vec(), kind, closed });
                    } else {
                        l.kept.push(None);
                        curves += 1;
                    }
                }
            }
            b"PTAG" => {
                let Some(l) = layers.last_mut() else { continue };
                let to = match c.take(4) {
                    Some(b"MATR") => &mut l.tags,
                    Some(b"PICK") => &mut l.picks,
                    Some(b"PART") => &mut l.parts,
                    _ => continue,
                };
                while let (Some(p), Some(t)) = (c.vx(), c.u16()) {
                    if let Some(Some(p)) = l.kept.get(p as usize) {
                        to.push((*p, t));
                    }
                }
            }
            b"VMAP" | b"VMAD" => {
                let Some(l) = layers.last_mut() else { continue };
                let kind = c.take(4).unwrap_or_default();
                let dim = c.u16().unwrap_or(0) as usize;
                let name = c.text().unwrap_or_default();
                let one = &id == b"VMAD";
                let n = l.mesh.pos.len() as u32;
                if kind == b"TXUV" && dim == 2 {
                    // Only the first map is taken over.
                    if l.map.get_or_insert_with(|| name.clone()) != &name {
                        continue;
                    }
                    while let Some(v) = c.vx() {
                        let p = if one { c.vx() } else { None };
                        let (Some(x), Some(y)) = (c.f32(), c.f32()) else { break };
                        if !(x.is_finite() && y.is_finite()) {
                            junk += 1;
                            continue;
                        }
                        l.uv.push((v, if one { p.and_then(|p| l.kept.get(p as usize).copied().flatten()).or(Some(u32::MAX)) } else { None }, glam::Vec2::new(x, y)));
                    }
                } else if kind == b"WGHT" && dim == 1 && !one && room_for_map(&l.mesh.maps, &name, n as usize) {
                    let mut k = VMap { name, val: vec![0.0; n as usize] };
                    while let (Some(v), Some(x)) = (c.vx(), c.f32()) {
                        if let Some(o) = k.val.get_mut(v as usize) {
                            *o = x;
                        }
                    }
                    if k.val.iter().any(|x| *x != 0.0) {
                        l.mesh.maps.push(k);
                    }
                } else if matches!(kind, b"PICK" | b"EPCK") && !one && !l.mesh.sets.iter().any(|s| s.name == name && s.mode == (kind == b"EPCK") as u8) {
                    let mut v = vec![];
                    while let Some(k) = c.vx().filter(|k| *k < n) {
                        v.push(k);
                    }
                    l.mesh.sets.push(SelSet { name, mode: (kind == b"EPCK") as u8, v, bit: 0 });
                }
            }
            b"VMED" => {
                let Some(l) = layers.last_mut() else { continue };
                let kind = c.take(4);
                if kind == Some(b"EPCK") {
                    c.u16();
                    let name = c.text();
                    let n = l.mesh.pos.len() as u32;
                    if let Some(s) = l.mesh.sets.iter_mut().find(|s| s.mode == 1 && Some(&s.name) == name.as_ref()) {
                        while let (Some(a), Some(b)) = (c.vx(), c.vx()) {
                            if a < n && b < n {
                                s.v.extend([a, b]);
                            }
                        }
                    }
                } else if kind == Some(b"SUBV") {
                    c.u16();
                    c.text();
                    while let (Some(a), Some(b), Some(w)) = (c.vx(), c.vx(), c.f32()) {
                        if w > 0.0 {
                            l.mesh.crease.insert(ek(a, b), w.min(1.0));
                        }
                    }
                }
            }
            b"ITEM" => items.extend(read_item(c, &names, &mut junk)),
            b"ENVL" => ramps.extend(read_curve(c)),
            b"ACTN" => _ = read_moves(c, &names, &mut moves),
            _ => {}
        }
    }
    let mut s = Scene::empty();
    // Materials: a mask carries the tag name, the material below it carries the values.
    let masks: HashMap<u32, &Rec> = items.iter().filter(|i| i.kind == "mask").map(|i| (i.id, i)).collect();
    let mut by_tag: HashMap<String, u16> = HashMap::new();
    // Number 0 is the part everything is in that was given none.
    let mut by_part: HashMap<String, u16> = HashMap::from([("Default".into(), 0)]);
    // "Default" means no material of its own, unless there is a group for that name.
    let plain = !masks.values().any(|k| k.text.get("ptag").is_some_and(|t| t == "Default"));
    // Which record gave which material.
    let mut mat_of: HashMap<u32, u16> = HashMap::new();
    for i in items.iter().filter(|i| i.kind == "advancedMaterial") {
        let mut m = lxo_material(i);
        let tag = i
            .links
            .iter()
            .find(|l| l.0 == "parent")
            .and_then(|l| masks.get(&l.1))
            .filter(|k| k.text.get("ptyp").is_none_or(|t| t == "Material" || t.is_empty()))
            .and_then(|k| k.text.get("ptag"))
            .filter(|t| !t.is_empty());
        match tag {
            Some(t) if !by_tag.contains_key(t) => {
                m.name = t.clone();
                s.materials.push(m);
                by_tag.insert(t.clone(), s.materials.len() as u16 - 1);
                mat_of.insert(i.id, s.materials.len() as u16 - 1);
            }
            // The lowest material outside any group is the one everything starts from.
            None if i.name == "Base Material" || i.name.is_empty() && !mat_of.values().any(|k| *k == 0) => {
                m.name = "Base Material".into();
                s.materials[0] = m;
                mat_of.insert(i.id, 0);
            }
            _ => {}
        }
    }
    let mut to: HashMap<u32, u32> = HashMap::new();
    for (k, l) in layers.into_iter().enumerate() {
        let mut m = l.mesh;
        for (p, t) in l.tags {
            let Some(name) = tags.get(t as usize).filter(|n| !(plain && *n == "Default")) else { continue };
            let id = *by_tag.entry(name.clone()).or_insert_with(|| {
                s.materials.push(Material { name: name.clone(), ..Default::default() });
                s.materials.len() as u16 - 1
            });
            m.polys[p as usize].mat = id;
        }
        for (p, t) in l.parts {
            let Some(name) = tags.get(t as usize) else { continue };
            let n = by_part.len() as u16;
            let n = *by_part.entry(name.clone()).or_insert(n);
            m.polys[p as usize].part = n;
            if n as usize > m.parts.len() {
                m.parts.resize(n as usize, String::new());
            }
            if n > 0 {
                m.parts[n as usize - 1] = name.clone();
            }
        }
        // One tag may name several selection sets.
        for (p, t) in l.picks {
            for name in tags.get(t as usize).into_iter().flat_map(|t| t.split(';')).filter(|n| !n.is_empty()) {
                let bit = match m.sets.iter().find(|s| s.mode == 2 && s.name == name) {
                    Some(s) => s.bit,
                    None if m.sets.iter().filter(|s| s.mode == 2).count() < 32 => {
                        let bit = m.sets.iter().filter(|s| s.mode == 2).count() as u8;
                        m.sets.push(SelSet { name: name.into(), mode: 2, v: vec![], bit });
                        bit
                    }
                    None => continue,
                };
                m.polys[p as usize].tag |= 1 << bit;
            }
        }
        if !l.uv.is_empty() {
            let common: Map<u32, glam::Vec2> = l.uv.iter().filter(|u| u.1.is_none()).map(|u| (u.0, u.2)).collect();
            m.polys.iter_mut().for_each(|p| p.uv = p.v.iter().filter_map(|v| Some((*v, *common.get(v)?))).collect());
            for (v, p, u) in l.uv {
                let Some(q) = p.and_then(|p| m.polys.get_mut(p as usize)) else { continue };
                // Only a corner the polygon has can be placed; anything else would point past its points.
                if !q.v.contains(&v) {
                    continue;
                }
                match q.uv.iter_mut().find(|x| x.0 == v) {
                    Some(x) => x.1 = u,
                    None => q.uv.push((v, u)),
                }
            }
        }
        let n = m.pos.len() as u32;
        m.crease.retain(|e, _| e.1 < n);
        m.prune_edges();
        let rec = items.iter().find(|i| Some(i.id) == l.id && i.kind == "mesh");
        let name = rec.map(|r| r.name.clone()).filter(|n| !n.is_empty()).unwrap_or(l.name);
        let name = if name.is_empty() { if k == 0 { "Mesh".into() } else { format!("Mesh {}", k + 1) } } else { name };
        let id = s.add(&name, What::Mesh(m.into()));
        let it = s.get_mut(id).unwrap();
        it.level = l.level.max(1);
        if let Some(r) = rec {
            to.insert(r.id, id);
        }
    }
    for i in &items {
        let n = |k: &str, d: f32| i.num.get(k).copied().unwrap_or(d);
        let label = |d: &str| if i.name.is_empty() { d.to_string() } else { i.name.clone() };
        let id = match i.kind.as_str() {
            "camera" => {
                let c = Camera {
                    focal: n("focalLen", 0.05).max(1e-4),
                    film: [n("apertureX", 0.036).max(1e-4), n("apertureY", 0.024).max(1e-4)],
                    focus: n("focusDist", 4.0),
                    fstop: n("fStop", 4.0),
                    dof: n("dof", 0.0) != 0.0,
                };
                s.add(&label("Camera"), What::Camera(c))
            }
            "sunLight" => s.add(
                &label("Directional Light"),
                What::Light(Light { point: false, power: n("radiance", 3.0), soft: n("spread", 0.0).to_degrees(), ..Default::default() }),
            ),
            "pointLight" | "areaLight" | "spotLight" | "cylinderLight" | "domeLight" | "photometryLight" => {
                if i.kind == "domeLight" {
                    continue;
                }
                s.add(&label("Point Light"), What::Light(Light { point: true, power: n("radiance", 3.0), ..Default::default() }))
            }
            "meshInst" => {
                let Some(of) = i.links.iter().find(|l| l.0 == "source").and_then(|l| to.get(&l.1)) else { continue };
                s.add(&label("Mesh Instance"), What::Instance(*of))
            }
            "groupLocator" | "locator" => s.add(&label("Group"), What::Group),
            k if crate::grains::Sort::ALL.iter().any(|s| s.word() == k) => {
                let sort = *crate::grains::Sort::ALL.iter().find(|s| s.word() == k).unwrap();
                let mut g = crate::grains::Grain::new(sort);
                crate::wool::take(&mut g.p, &i.num, &i.vec, &i.text);
                if let Some(t) = i.text.get("expression") {
                    g.text = t.clone();
                }
                s.add(&label(sort.label()), What::Grains(Box::new(g)))
            }
            "scene" => {
                let fps = n("fps", 24.0).clamp(1.0, 1000.0);
                let at = |k: &str, d: f32| (n(k, d / fps) * fps * 1e3).round() / 1e3;
                let t = Time { fps, start: at("sceneS", 0.0), end: at("sceneE", 150.0), now: at("time", 0.0), span: None };
                if t.end > t.start {
                    let span = (at("currentS", t.start), at("currentE", t.end));
                    s.time = Time { span: Some(span).filter(|p| p.0 < p.1 && *p != (t.start, t.end)), ..t };
                }
                continue;
            }
            "environment" => {
                s.env.power = n("radiance", 1.03);
                s.env.visible = n("visCam", 1.0) != 0.0;
                continue;
            }
            "envMaterial" => {
                let c = |k: &str, d: [f32; 3]| i.vec.get(k).map(|v| v.to_array()).unwrap_or(d);
                let d = Env::default();
                s.env.gradient = i.text.get("type").is_some_and(|t| t != "constant");
                s.env.zenith = c("zenColor", d.zenith);
                s.env.sky = c("skyColor", d.sky);
                s.env.ground = c("gndColor", d.ground);
                s.env.nadir = c("nadColor", d.nadir);
                (s.env.sky_exp, s.env.ground_exp) = (n("skyExp", d.sky_exp), n("gndExp", d.ground_exp));
                continue;
            }
            "polyRender" => {
                s.render.w = n("resX", 720.0).clamp(8.0, 8192.0) as u32;
                s.render.h = n("resY", 480.0).clamp(8.0, 8192.0) as u32;
                s.render.indirect = n("globEnable", 1.0) != 0.0;
                s.render.bounces = n("globLimit", s.render.bounces as f32).clamp(0.0, 16.0) as u32;
                continue;
            }
            _ => continue,
        };
        to.insert(i.id, id);
    }
    let mut other = 0;
    for i in &items {
        if let Some(it) = to.get(&i.id).and_then(|t| s.get_mut(*t)) {
            it.visible = !matches!(i.text.get("visible").map(String::as_str), Some("off" | "allOff"));
        }
        match i.kind.as_str() {
            "translation" | "rotation" | "scale" => {
                let Some(t) = i.links.iter().find(|l| l.0 == "xfrmCore").and_then(|l| to.get(&l.1)) else { continue };
                let it = s.get_mut(*t).unwrap();
                match (i.kind.as_str(), i.vec.get("pos"), i.vec.get("rot"), i.vec.get("scl")) {
                    ("translation", Some(v), ..) => it.pos += *v,
                    ("rotation", _, Some(v), _) => {
                        it.rot = *v * (180.0 / std::f32::consts::PI);
                    }
                    ("scale", _, _, Some(v)) => it.scl *= *v,
                    _ => {}
                }
            }
            "lightMaterial" => {
                let of = i.links.iter().find(|l| l.0 == "parent").and_then(|l| to.get(&l.1)).copied();
                if let (Some(c), Some(What::Light(l))) = (i.vec.get("lightCol"), of.and_then(|o| s.get_mut(o)).map(|i| &mut i.what)) {
                    l.color = c.to_array();
                }
            }
            "polyRender" => s.cam = i.links.iter().filter(|l| l.0 == "shadeLoc").find_map(|l| to.get(&l.1)).copied(),
            k if matches!(k, "mesh" | "camera" | "sunLight" | "pointLight" | "groupLocator" | "locator" | "meshInst") || crate::grains::Sort::ALL.iter().any(|s| s.word() == k) => {
                let up = i.links.iter().find(|l| l.0 == "parent").and_then(|l| to.get(&l.1)).copied();
                if let (Some(me), Some(up)) = (to.get(&i.id), up)
                    && !s.is_under(up, *me)
                {
                    s.get_mut(*me).unwrap().parent = Some(up);
                }
            }
            "triSurf" | "deform" | "particleOperator" | "schmNode" => other += 1,
            _ => {}
        }
        if i.kind == "meshInst" && !to.contains_key(&i.id) {
            other += 1;
        }
    }
    // What particle items work on: the links say it, or else the first mesh that fits.
    for i in &items {
        let Some(me) = to.get(&i.id).copied() else { continue };
        let Some(sort) = s.grain(me).map(|g| g.sort) else { continue };
        let link = |n: &str| i.links.iter().find(|l| l.0 == n).and_then(|l| to.get(&l.1)).copied();
        let of = link("particleSource").or_else(|| {
            let mesh = |k: &u32| s.get(*k).is_some_and(|i| i.mesh().is_some());
            sort.on_mesh().then(|| i.links.iter().filter(|l| l.0 != "parent").filter_map(|l| to.get(&l.1)).copied().find(mesh)).flatten()
        });
        let sim = link("particleSim");
        if let Some(What::Grains(g)) = s.get_mut(me).map(|i| &mut i.what) {
            (g.of, g.sim) = (of, sim);
        }
    }
    // Movement: places, turns and sizes are items of their own that point to what they move.
    let fps = s.time.fps;
    for (of, chan, e) in &moves {
        let (Some(i), Some(keys)) = (items.iter().find(|i| i.id == *of), ramps.get(e).filter(|k| !k.is_empty())) else { continue };
        let core = i.links.iter().find(|l| l.0 == "xfrmCore").map(|l| l.1);
        let n = match chan.as_str() {
            "pos.X" => 0, "pos.Y" => 1, "pos.Z" => 2,
            "rot.X" => 3, "rot.Y" => 4, "rot.Z" => 5,
            "scl.X" => 6, "scl.Y" => 7, "scl.Z" => 8,
            "radiance" if i.kind.ends_with("Light") => 10,
            "focalLen" => 10,
            "rate" if i.kind.ends_with("Emitter") => 10,
            _ => continue,
        };
        let Some(t) = to.get(&core.unwrap_or(i.id)).and_then(|t| s.get_mut(*t)) else { continue };
        if (n < 9) == core.is_some() && !t.keys.iter().any(|k| k.chan == n) {
            let f = if (3..6).contains(&n) { 180.0 / std::f32::consts::PI } else { 1.0 };
            t.keys.push(Track { chan: n, keys: keys.iter().map(|k| Key { t: (k.t * fps * 1e3).round() / 1e3, v: k.v * f, ease: k.ease }).collect() });
        }
    }
    s.items.iter_mut().for_each(|i| i.keys.sort_by_key(|k| k.chan));
    let (lost, pale) = lxo_layers(&mut s, &items, &ramps, &mut by_tag, &by_part, &mat_of, &to, dir);
    other += lost;
    // Preset files hold only a mesh; give them something to be seen with.
    let start = Scene::start();
    for (k, what) in [("camera", 1), ("light", 2)] {
        let has = s.items.iter().any(|i| matches!((&i.what, k), (What::Camera(_), "camera") | (What::Light(_), "light")));
        if !has {
            let b = &start.items[what];
            let id = s.add(&b.name, b.what.clone());
            let i = s.get_mut(id).unwrap();
            i.pos = b.pos;
            i.rot = b.rot;
        }
    }
    s.sel = s.items.iter().find(|i| i.mesh().is_some_and(|m| !m.pos.is_empty())).or(s.items.first()).map(|i| i.id).into_iter().collect();
    let mut note = String::new();
    if curves > 0 {
        let _ = write!(note, "{curves} curves were left out. ");
    }
    if other > 0 {
        let _ = write!(note, "{other} special items (effects, particles) were left out. ");
    }
    if pale > 0 {
        let _ = write!(note, "{pale} pictures of image maps could not be found or are no PNG. ");
    }
    if cut {
        note += "The file is cut short. ";
    }
    if junk > 0 {
        let _ = write!(note, "{junk} numbers that are not finite were replaced or left out. ");
    }
    if damaged {
        note += "Some damaged polygons were skipped.";
    }
    Ok((s, note.trim().into()))
}

fn lxo_material(i: &Rec) -> Material {
    let n = |k: &str, d: f32| i.num.get(k).copied().unwrap_or(d);
    let c = |k: &str| i.vec.get(k).map(|v| v.to_array()).unwrap_or([1.0; 3]);
    Material {
        name: "Material".into(),
        diff_col: c("diffCol"),
        diff_amt: n("diffAmt", 0.8),
        diff_rough: n("diffRough", 0.0),
        spec_col: c("specCol"),
        spec_amt: n("specAmt", 0.2),
        spec_fres: n("specFres", 0.0),
        rough: n("rough", 0.4),
        refl_col: c("reflCol"),
        refl_amt: n("reflAmt", 0.0),
        fresnel: n("reflFres", 0.0),
        blurry: n("reflBlur", 0.0) != 0.0,
        coat: n("coatAmt", 0.0),
        tran_col: c("tranCol"),
        tran_amt: n("tranAmt", 0.0),
        tran_rough: n("tranRough", 0.0),
        ior: n("refIndex", 1.0).max(1.0),
        dissolve: n("dissAmt", 0.0),
        bump: n("bumpAmp", 0.005),
        lum_col: c("lumiCol"),
        lum: n("radiance", 0.0),
        smooth: n("smAngle", 40f32.to_radians()).to_degrees(),
        tex: None,
    }
}
/// Builds the shader tree the way the file has it. Gives back how many layers of unknown kinds
/// were left out, and how many pictures are missing.
#[allow(clippy::too_many_arguments)]
fn lxo_layers(s: &mut Scene, items: &[Rec], ramps: &HashMap<u32, Vec<Key>>, by_tag: &mut HashMap<String, u16>, by_part: &HashMap<String, u16>, mat_of: &HashMap<u32, u16>, to: &HashMap<u32, u32>, dir: Option<&Path>) -> (usize, usize) {
    const SHADING: [&str; 13] = ["mask", "furMaterial", "advancedMaterial", "defaultShader", "renderOutput", "imageMap", "constant", "gradient", "checker", "noise", "cellular", "grid", "dots"];
    const MORE: [&str; 8] = ["wood", "weave", "ripples", "process", "occlusion", "vmapTexture", "variationTexture", "shaderFolder"];
    let by_id: HashMap<u32, &Rec> = items.iter().map(|i| (i.id, i)).collect();
    let up_of = |i: &Rec| i.links.iter().find(|l| l.0 == "parent").map(|l| (l.1, l.2));
    let (mut lost, mut pale) = (0, 0);
    s.layers.clear();
    s.layered = 0;
    if !items.iter().any(|i| matches!(i.kind.as_str(), "mask" | "defaultShader" | "imageMap")) {
        s.settle();
        return (0, 0);
    }
    let env = s.add_layer(Kind::Env, ENV, None);
    s.layer_mut(env).unwrap().name = "Environment Material".into();
    // Branches first, then what is in them, always the lowest layer first.
    let mut todo: Vec<(&Rec, u32, u32)> = vec![];
    for i in items.iter().filter(|i| SHADING.contains(&i.kind.as_str()) || MORE.contains(&i.kind.as_str())) {
        let Some((p, n)) = up_of(i) else { continue };
        match by_id.get(&p).map(|p| p.kind.as_str()) {
            Some("polyRender") | None => todo.push((i, RENDER, n)),
            Some("environment") => todo.push((i, ENV, n)),
            _ => {}
        }
    }
    todo.sort_by_key(|t| (t.1, std::cmp::Reverse(t.2)));
    let mut names: HashMap<u32, usize> = HashMap::new();
    let mut steps = 0;
    while let Some((i, up, _)) = todo.pop() {
        steps += 1;
        if steps > 100_000 {
            break;
        }
        let n = |k: &str, d: f32| i.num.get(k).copied().filter(|v| v.is_finite()).unwrap_or(d);
        let c = |k: &str, d: [f32; 3]| i.vec.get(k).map(|v| v.to_array()).unwrap_or(d);
        let word = |k: &str| i.text.get(k).map(String::as_str).unwrap_or("");
        let links = || i.links.iter().filter(|l| l.0 == "shadeLoc").filter_map(|l| by_id.get(&l.1));
        let mut on = n("enable", 1.0) != 0.0;
        let kind = match i.kind.as_str() {
            "mask" => {
                let tag = word("ptag");
                let by = match word("ptyp") {
                    _ if tag.is_empty() => By::All,
                    "Selection Set" => By::Set(tag.into()),
                    "Part" => By::Part(by_part.get(tag).copied().unwrap_or(u16::MAX)),
                    _ => By::Material(*by_tag.entry(tag.into()).or_insert_with(|| {
                        s.materials.push(Material { name: tag.into(), ..Default::default() });
                        s.materials.len() as u16 - 1
                    })),
                };
                let of = links().next();
                let item = of.and_then(|r| to.get(&r.id).copied());
                if of.is_some() && item.is_none() && by == By::All {
                    // It belongs to something that is not there, so it must not colour everything.
                    on = false;
                }
                Kind::Group { by, item }
            }
            "furMaterial" => Kind::Fur(Box::new(crate::wool::read_fur(&i.num, &i.vec, &i.text))),
            "advancedMaterial" => Kind::Material { of: mat_of.get(&i.id).copied(), own: Box::new(lxo_material(i)) },
            "defaultShader" => Kind::Shader(Shader {
                direct: n("dirMult", 1.0),
                indirect: n("indMult", 1.0),
                saturation: n("indSat", 1.0),
                flags: ["shadCast", "shadRecv", "visCam", "visInd", "visRefl", "visRefr"].map(|k| n(k, 1.0) != 0.0),
                alpha: match word("alphaType") { "constant" => 1, "shadow" => 2, _ => 0 },
                alpha_val: n("alphaVal", 1.0),
                fog: match word("fogType") { "linear" => 1, "exp" => 2, _ => 0 },
                fog_col: c("fogColor", [0.5; 3]),
                fog_env: n("fogEnv", 0.0) != 0.0,
                fog_start: n("fogStart", 0.0),
                fog_end: n("fogEnd", 10.0),
                fog_density: n("fogDensity", 0.1),
            }),
            "renderOutput" => Kind::Output(shade::Output { gamma: n("gamma", 2.2), white: n("white", 1.0), black: n("inputBlackLevel", 0.0), saturation: n("saturation", 1.0), depth: n("depthMax", 10.0) }),
            "imageMap" => {
                let still = links().find(|r| r.kind.starts_with("video"));
                let pic = still.and_then(|r| {
                    if let Some(k) = names.get(&r.id) {
                        return Some(*k);
                    }
                    let f = r.text.get("filename")?.replace('\\', "/");
                    let last = f.rsplit(['/', ':']).next().unwrap_or(&f);
                    // The folder may have been moved together with the scene.
                    let near = f.rsplitn(3, '/').take(2).collect::<Vec<_>>();
                    let near = near.iter().rev().fold(std::path::PathBuf::new(), |a, b| a.join(b));
                    let p = load_picture(Path::new(&f)).ok().or_else(|| load_picture(&dir?.join(near)).ok()).or_else(|| load_picture(&dir?.join(last)).ok())?;
                    let p = Picture { name: if r.name.is_empty() { p.name.clone() } else { r.name.clone() }, ..p };
                    s.images.push(p);
                    names.insert(r.id, s.images.len() - 1);
                    Some(s.images.len() - 1)
                });
                pale += pic.is_none() as usize;
                Kind::Image { pic, low: n("sourceLow", 0.0), high: n("sourceHigh", 1.0), alpha: match word("alpha") { "ignore" => 1, "only" => 2, _ => 0 } }
            }
            "constant" => Kind::Constant { value: n("value", 1.0), color: c("color", [1.0; 3]) },
            "gradient" => {
                let input = shade::INPUTS.iter().position(|x| x.1 == word("param")).unwrap_or(0) as u8;
                let end = if input == 0 { 90.0 } else { 1.0 };
                let of = |n: &str| i.ramps.iter().find(|r| r.0 == n).and_then(|r| ramps.get(&r.1)).filter(|k| !k.is_empty()).map(|k| Track { chan: 0, keys: k.clone() });
                let list = ["color.R", "color.G", "color.B", "value"].map(of);
                let mut at: Vec<f32> = list.iter().flatten().flat_map(|t| &t.keys).map(|k| k.t).collect();
                at.sort_by(f32::total_cmp);
                at.dedup();
                let v = |n: usize, t: f32, d: f32| list[n].as_ref().map(|l| l.at(t)).unwrap_or(d);
                let keys = match at.len() {
                    0 => vec![shade::Key { at: 0.0, color: [0.0; 3], value: 0.0 }, shade::Key { at: end, color: [1.0; 3], value: 1.0 }],
                    _ => at.iter().map(|t| shade::Key { at: *t, color: [0, 1, 2].map(|n| v(n, *t, 1.0)), value: v(3, *t, 1.0) }).collect(),
                };
                Kind::Gradient { input, keys }
            }
            k => {
                let Some(pat) = Pat::ALL.into_iter().find(|p| p.words().name.eq_ignore_ascii_case(k)) else {
                    lost += 1;
                    continue;
                };
                let w = pat.words();
                let mut p = Pattern::new(pat);
                p.form = w.forms.iter().position(|f| f.eq_ignore_ascii_case(word("type"))).unwrap_or(0) as u8;
                for a in 0..2 {
                    p.val[a] = n(["value1", "value2"][a], p.val[a]);
                    p.col[a] = c(["color1", "color2"][a], p.col[a]);
                    p.alpha[a] = n(["alpha1", "alpha2"][a], p.alpha[a]);
                }
                (p.bias, p.gain) = (n("bias", 0.5), n("gain", 0.5));
                for (a, m) in w.more.iter().enumerate() {
                    let key = &crate::lxo::more_word(m.0);
                    p.more[a] = n(key, p.more[a]).clamp(m.2, m.3);
                }
                Kind::Pattern(p)
            }
        };
        let mut place = if matches!(kind, Kind::Image { .. }) { Place::uv() } else { Place::default() };
        if let Some(l) = links().find(|r| r.kind == "txtrLocator") {
            let n = |k: &str, d: f32| l.num.get(k).copied().filter(|v| v.is_finite()).unwrap_or(d);
            let pick = |k: &str, l2: &[&str], d: u8| l.text.get(k).and_then(|t| l2.iter().position(|x| x == t)).map(|x| x as u8).unwrap_or(d);
            place.proj = pick("projType", &shade::PROJECTION_WORDS, place.proj);
            place.axis = pick("projAxis", &["x", "y", "z"], place.axis);
            place.wrap = [n("wrapU", 1.0), n("wrapV", 1.0)];
            place.tile = ["tileU", "tileV"].map(|k| pick(k, &["repeat", "mirror", "edge", "reset"], 0));
            place.turn = n("uvRotation", 0.0).to_degrees();
            place.world = n("world", 0.0) != 0.0;
            place.size = l.vec.get("size").copied().unwrap_or(place.size);
            for x in items.iter().filter(|x| x.links.iter().any(|k| k.0 == "xfrmCore" && k.1 == l.id)) {
                place.pos += x.vec.get("pos").copied().unwrap_or(Vec3::ZERO);
                place.rot += x.vec.get("rot").copied().unwrap_or(Vec3::ZERO) * (180.0 / std::f32::consts::PI);
                place.size *= x.vec.get("scl").copied().unwrap_or(Vec3::ONE);
            }
        }
        let id = s.add_layer(kind.clone(), up, None);
        let t = s.layer_mut(id).unwrap();
        let effect = match word("effect") {
            "(all)" => "",
            "" => t.effect.as_str(),
            e => e,
        };
        *t = Shade {
            id,
            // Groups carry the file's own name; the rest is named after what it does.
            name: i.name.clone(),
            kind,
            up,
            on,
            opacity: n("opacity", 1.0).clamp(0.0, 1.0),
            blend: shade::BLEND_WORDS.iter().position(|b| *b == word("blend")).unwrap_or(0) as u8,
            invert: n("invert", 0.0) != 0.0,
            effect: effect.into(),
            place,
        };
        let mut inside: Vec<(&Rec, u32, u32)> = items.iter().filter(|k| k.id != i.id && (SHADING.contains(&k.kind.as_str()) || MORE.contains(&k.kind.as_str()))).filter_map(|k| up_of(k).filter(|u| u.0 == i.id).map(|u| (k, id, u.1))).collect();
        inside.sort_by_key(|t| std::cmp::Reverse(t.2));
        todo.extend(inside);
    }
    // Files without a scene of their own lack the usual lowest and uppermost layers.
    let has = |s: &Scene, f: fn(&Kind) -> bool| s.kids(RENDER).any(|l| f(&l.kind));
    if !has(s, |k| matches!(k, Kind::Material { .. })) {
        s.add_layer(Kind::Material { of: Some(0), own: Default::default() }, RENDER, None);
        let l = s.layers.pop().unwrap();
        s.layers.insert(0, l);
    }
    if !has(s, |k| matches!(k, Kind::Shader(_))) {
        let at = s.kids(RENDER).filter(|l| !matches!(l.kind, Kind::Output(_))).last().map(|l| l.id);
        let id = s.add_layer(Kind::Shader(Shader::default()), RENDER, at);
        s.layer_mut(id).unwrap().name = "Base Shader".into();
    }
    if !has(s, |k| matches!(k, Kind::Output(_))) {
        s.add_layer(Kind::Output(Default::default()), RENDER, None);
        let a = s.add_layer(Kind::Output(shade::Output { gamma: 1.0, ..Default::default() }), RENDER, None);
        s.layer_mut(a).unwrap().effect = "shade.alpha".into();
    }
    // Polygons whose material has no group show the base material.
    s.layered = s.materials.len();
    (lost, pale)
}

// ---------------------------------------------------------------- OBJ

/// A number from a text file. One that is not finite counts as zero, and is counted.
fn number(x: &str, junk: &mut usize) -> f32 {
    let v: f32 = x.parse().unwrap_or(0.0);
    if v.is_finite() {
        v
    } else {
        *junk += 1;
        0.0
    }
}

pub fn read_obj(text: &str, name: &str, dir: Option<&Path>) -> Result<(Scene, String), String> {
    let mut s = Scene::start();
    let mut pts: Vec<Vec3> = vec![];
    let mut uvs: Vec<glam::Vec2> = vec![];
    // Every object or group becomes its own mesh.
    let mut parts: Vec<(String, Mesh, Map<u32, u32>)> = vec![(name.into(), Mesh::default(), Map::default())];
    let mut mats: HashMap<String, u16> = HashMap::new();
    let mut mat = 0u16;
    let mut junk = 0;
    for line in text.lines() {
        let mut w = line.split_whitespace();
        match w.next() {
            Some("v") => {
                // Faces count points by their place in the file, so a line that is skipped would shift all that follow.
                // Words that are no numbers refuse the file; numbers that are not finite become zero and are counted.
                let v: Option<Vec<f32>> = w.take(3).map(|x| x.parse::<f32>().ok().map(|_| number(x, &mut junk))).collect();
                match v.as_deref() {
                    Some([x, y, z]) => pts.push(Vec3::new(*x, *y, *z)),
                    _ => return Err("A vertex line of the file is not three numbers".into()),
                }
            }
            Some("vt") => {
                let v: Vec<f32> = w.take(2).map(|x| number(x, &mut junk)).collect();
                uvs.push(glam::Vec2::new(v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(0.0)));
            }
            Some("o" | "g") => {
                let n = w.collect::<Vec<_>>().join(" ");
                let n = if n.is_empty() { name.to_string() } else { n };
                match parts.iter().position(|p| p.0 == n) {
                    Some(i) => {
                        let p = parts.remove(i);
                        parts.push(p);
                    }
                    None => parts.push((n, Mesh::default(), Map::default())),
                }
            }
            Some("mtllib") => {
                let file = line.trim_start().strip_prefix("mtllib").unwrap_or_default().trim();
                if let Some(t) = dir.and_then(|d| std::fs::read_to_string(d.join(file)).ok()) {
                    junk += read_mtl(&t, dir, &mut s, &mut mats);
                }
            }
            Some("usemtl") => {
                let n = w.collect::<Vec<_>>().join(" ");
                mat = *mats.entry(n.clone()).or_insert_with(|| {
                    s.materials.push(Material { name: n, ..Default::default() });
                    s.materials.len() as u16 - 1
                });
            }
            Some("f") => {
                let (_, m, map) = parts.last_mut().unwrap();
                let mut uv = vec![];
                let v: Vec<u32> = w
                    .filter_map(|x| {
                        let mut n = x.split('/').map(|x| x.parse::<i64>().ok());
                        let at = |i: i64, len: usize| Some(if i < 0 { len as i64 + i } else { i - 1 }).filter(|i| (0..len as i64).contains(i));
                        let i = at(n.next()??, pts.len())?;
                        let v = *map.entry(i as u32).or_insert_with(|| {
                            m.pos.push(pts[i as usize]);
                            m.pos.len() as u32 - 1
                        });
                        if let Some(t) = n.next().flatten().and_then(|t| at(t, uvs.len())) {
                            uv.push((v, uvs[t as usize]));
                        }
                        Some(v)
                    })
                    .collect();
                let v = tidy_loop(&v);
                if v.len() >= 3 {
                    m.polys.push(Poly { v, uv, mat, ..Default::default() });
                }
            }
            _ => {}
        }
    }
    parts.retain(|p| !p.1.polys.is_empty());
    if parts.is_empty() {
        return Err("The file holds no polygons".into());
    }
    s.items.remove(0);
    s.sel.clear();
    let mut first = vec![];
    for (n, m, _) in parts {
        let id = s.add(&n, What::Mesh(m.into()));
        s.sel = vec![s.sel.first().copied().unwrap_or(id)];
        let i = s.items.pop().unwrap();
        first.push(i);
    }
    first.append(&mut s.items);
    s.items = first;
    s.settle();
    let note = if junk > 0 { format!("{junk} numbers that are not finite were replaced or left out.") } else { String::new() };
    Ok((s, note))
}

/// Reads the materials of a library. Gives back how many numbers that are not finite were left out.
fn read_mtl(t: &str, dir: Option<&Path>, s: &mut Scene, mats: &mut HashMap<String, u16>) -> usize {
    let mut junk = 0;
    for line in t.lines() {
        let mut w = line.split_whitespace();
        let Some(k) = w.next() else { continue };
        if k == "newmtl" {
            let n = w.collect::<Vec<_>>().join(" ");
            s.materials.push(Material { name: n.clone(), diff_amt: 1.0, ..Default::default() });
            mats.insert(n, s.materials.len() as u16 - 1);
            continue;
        }
        if mats.is_empty() {
            continue;
        }
        if k == "map_Kd" {
            // Only PNG pictures can be read.
            if let Some(i) = dir.and_then(|d| load_picture(&d.join(w.collect::<Vec<_>>().join(" "))).ok()) {
                s.images.push(i);
                s.materials.last_mut().unwrap().tex = Some(s.images.len() - 1);
            }
            continue;
        }
        let all: Vec<f32> = w.filter_map(|x| x.parse().ok()).collect();
        junk += all.iter().filter(|x| !x.is_finite()).count();
        let v: Vec<f32> = all.into_iter().filter(|x| x.is_finite()).collect();
        let m = s.materials.last_mut().unwrap();
        match (k, v.as_slice()) {
            ("Kd", [r, g, b, ..]) => m.diff_col = [*r, *g, *b],
            ("Ke", [r, g, b, ..]) if r + g + b > 0.0 => {
                m.lum = 1.0;
                m.lum_col = [*r, *g, *b];
            }
            ("Ns", [n, ..]) => m.rough = (2.0 / (n + 2.0)).sqrt().sqrt().clamp(0.0, 1.0),
            ("Ni", [n, ..]) => m.ior = n.max(1.0),
            ("d", [d, ..]) => m.tran_amt = (1.0 - d).clamp(0.0, 1.0),
            _ => {}
        }
    }
    junk
}

/// World-space meshes with corrected facing for mirrored items.
fn baked(s: &Scene) -> Vec<(String, Mesh)> {
    s.items
        .iter()
        .filter(|i| s.shown(i.id))
        .filter_map(|i| {
            let mut m = s.bent(i.id).unwrap_or_else(|| s.shape(i.id).map(|m| (*m.0).clone()).unwrap_or_default());
            if m.pos.is_empty() {
                return None;
            }
            let w = s.world(i.id);
            m.pos.iter_mut().for_each(|p| *p = w.transform_point3(*p));
            if Mat3::from_mat4(w).determinant() < 0.0 {
                m.polys.iter_mut().for_each(|p| p.v.reverse());
            }
            Some((i.name.clone(), m))
        })
        .collect()
}

pub fn save_obj(p: &Path, s: &Scene) -> Result<(), String> {
    let lib = p.with_extension("mtl");
    let clean = |n: &str| n.replace(char::is_whitespace, "_");
    let mut o = format!("mtllib {}\n", lib.file_name().unwrap_or_default().to_string_lossy());
    let mut base = 1;
    let mut mapped = 1;
    for (n, m) in baked(s) {
        let _ = writeln!(o, "o {}", clean(&n));
        m.pos.iter().for_each(|p| {
            let _ = writeln!(o, "v {} {} {}", p.x, p.y, p.z);
        });
        for u in m.polys.iter().filter(|q| q.v.len() >= 3).filter_map(|q| q.uvs()).flatten() {
            let _ = writeln!(o, "vt {} {}", u.x, u.y);
        }
        let mut now = u16::MAX;
        for q in m.polys.iter().filter(|q| q.v.len() >= 3) {
            if q.mat != now {
                now = q.mat;
                let _ = writeln!(o, "usemtl {}", clean(&s.materials[now as usize].name));
            }
            o += "f";
            let uv = q.uvs().is_some();
            q.v.iter().for_each(|v| {
                let _ = write!(o, " {}", v + base);
                if uv {
                    let _ = write!(o, "/{mapped}");
                    mapped += 1;
                }
            });
            o += "\n";
        }
        base += m.pos.len() as u32;
    }
    let mut t = String::new();
    for (k, m) in s.materials.iter().enumerate() {
        let (d, e) = (m.base(), Vec3::from(m.lum_col) * m.lum);
        let a = m.rough.max(0.05).powi(4);
        let _ = writeln!(
            t,
            "newmtl {}\nKd {} {} {}\nKs {} {} {}\nNs {}\nNi {}\nd {}\nKe {} {} {}\n",
            clean(&m.name), d.x, d.y, d.z, m.spec_amt, m.spec_amt, m.spec_amt, 2.0 / a - 2.0, m.ior, 1.0 - m.tran_amt, e.x, e.y, e.z
        );
        if let Some(i) = s.tex_of(k).and_then(|t| s.images.get(t)) {
            let file = format!("{}_{}.png", p.file_stem().unwrap_or_default().to_string_lossy(), clean(&m.name));
            std::fs::write(p.with_file_name(&file), png_bytes(i.w as usize, i.h as usize, &i.px)?).map_err(|e| e.to_string())?;
            t.truncate(t.trim_end().len());
            let _ = writeln!(t, "\nmap_Kd {file}\n");
        }
    }
    std::fs::write(p, o).map_err(|e| e.to_string())?;
    std::fs::write(lib, t).map_err(|e| e.to_string())
}

/// Solid triangles for 3D printing, in millimetres as printers expect.
pub fn save_stl(p: &Path, s: &Scene) -> Result<(), String> {
    let angles = vec![0.0; s.materials.len()];
    let mut o = vec![0u8; 84];
    let mut n = 0u32;
    for i in s.items.iter().filter(|i| s.shown(i.id)) {
        let Some((m, level)) = s.shape(i.id) else { continue };
        let d = match s.bent(i.id) {
            Some(b) => crate::disp::Disp::build(&b, level, &angles),
            None => crate::disp::Disp::build(&m, level, &angles),
        };
        let w = s.world(i.id);
        let flip = Mat3::from_mat4(w).determinant() < 0.0;
        for t in &d.tris {
            let mut v = t.map(|v| w.transform_point3(d.pos[v as usize]) * 1000.0);
            if flip {
                v.swap(1, 2);
            }
            let nrm = (v[1] - v[0]).cross(v[2] - v[0]).normalize_or_zero();
            for q in [nrm, v[0], v[1], v[2]] {
                // Printers think of Z as up.
                for x in [q.x, -q.z, q.y] {
                    o.extend(x.to_le_bytes());
                }
            }
            o.extend([0, 0]);
            n += 1;
        }
    }
    o[80..84].copy_from_slice(&n.to_le_bytes());
    std::fs::write(p, o).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- pictures

pub fn png_bytes(w: usize, h: usize, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut o = vec![];
    let mut e = png::Encoder::new(&mut o, w as u32, h as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let mut k = e.write_header().map_err(|e| e.to_string())?;
    k.write_image_data(rgba).map_err(|e| e.to_string())?;
    k.finish().map_err(|e| e.to_string())?;
    Ok(o)
}
/// Any PNG as red, green, blue, alpha bytes.
pub fn read_png(data: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut d = png::Decoder::new(std::io::Cursor::new(data));
    d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut r = d.read_info().map_err(|e| e.to_string())?;
    // The size comes from the file, so it is checked before anything is allocated for it.
    if dot_bytes(r.info().width, r.info().height).is_none() {
        return Err("The picture is too large".into());
    }
    let mut buf = vec![0; r.output_buffer_size().ok_or("The picture is too large")?];
    let i = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(i.buffer_size());
    let px = match i.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::GrayscaleAlpha => buf.as_chunks::<2>().0.iter().flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        png::ColorType::Rgb => buf.as_chunks::<3>().0.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        _ => buf.iter().flat_map(|c| [*c, *c, *c, 255]).collect(),
    };
    Ok((i.width, i.height, px))
}
pub fn load_picture(p: &Path) -> Result<Picture, String> {
    let (w, h, px) = read_png(&std::fs::read(p).map_err(|e| e.to_string())?)?;
    Ok(Picture { name: p.file_stem().unwrap_or_default().to_string_lossy().to_string(), w, h, px: px.into() })
}

#[cfg(not(test))]
pub use rfd::FileDialog;
/// Tests must not open windows: this one always answers "cancelled".
#[cfg(test)]
pub struct FileDialog;
#[cfg(test)]
#[allow(clippy::new_without_default)]
impl FileDialog {
    pub fn new() -> Self {
        FileDialog
    }
    pub fn add_filter(self, _: impl Into<String>, _: &[impl ToString]) -> Self {
        self
    }
    pub fn set_file_name(self, _: impl Into<String>) -> Self {
        self
    }
    pub fn set_title(self, _: impl Into<String>) -> Self {
        self
    }
    pub fn pick_file(self) -> Option<std::path::PathBuf> {
        None
    }
    pub fn pick_folder(self) -> Option<std::path::PathBuf> {
        None
    }
    pub fn save_file(self) -> Option<std::path::PathBuf> {
        None
    }
}
