//! Writes LXO scenes: big-endian chunks as the file format asks for, and at the end
//! one chunk of our own with the whole scene, which other programs step over.
use crate::anim::Track;
use crate::mesh::*;
use crate::scene::*;
use crate::shade::{self, By, ENV, Kind, LIBRARY, Layer, RENDER};
use glam::{Vec2, Vec3};
use std::collections::HashMap;
use std::path::Path;

/// The chunk only this program knows.
pub const OWN: &[u8; 4] = b"ODOC";
const LIT: u32 = u32::from_be_bytes([0xc8, 0xc8, 0xc8, 0xff]);

/// Collects bytes the way the format wants them.
#[derive(Default)]
pub struct Out(pub Vec<u8>);
impl Out {
    fn u16(&mut self, v: u16) -> &mut Self {
        self.0.extend(v.to_be_bytes());
        self
    }
    fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend(v.to_be_bytes());
        self
    }
    fn f32(&mut self, v: f32) -> &mut Self {
        self.u32(if v.is_finite() { v } else { 0.0 }.to_bits())
    }
    fn vec(&mut self, v: Vec3) -> &mut Self {
        self.f32(v.x).f32(v.y).f32(v.z)
    }
    /// Index of variable size.
    fn vx(&mut self, v: u32) -> &mut Self {
        if v < 0xff00 { self.u16(v as u16) } else { self.u32(v | 0xff00_0000) }
    }
    /// Text with an end mark, filled up to an even length.
    fn text(&mut self, t: &str) -> &mut Self {
        let mut n = t.len().min(20_000);
        while !t.is_char_boundary(n) {
            n -= 1;
        }
        self.0.extend(t.as_bytes()[..n].iter().filter(|b| **b != 0));
        self.0.push(0);
        if self.0.len() & 1 > 0 {
            self.0.push(0);
        }
        self
    }
    fn raw(&mut self, b: &[u8]) -> &mut Self {
        self.0.extend(b);
        self
    }
    fn even(&mut self) {
        if self.0.len() & 1 > 0 {
            self.0.push(0);
        }
    }
    fn chunk(&mut self, id: &[u8; 4], f: impl FnOnce(&mut Out)) -> &mut Self {
        let mut o = Out::default();
        f(&mut o);
        if !o.0.is_empty() {
            self.raw(id).u32(o.0.len() as u32).raw(&o.0).even();
        }
        self
    }
    fn part(&mut self, id: &[u8; 4], f: impl FnOnce(&mut Out)) -> &mut Self {
        let mut o = Out::default();
        f(&mut o);
        self.raw(id).u16(o.0.len() as u16).raw(&o.0).even();
        self
    }
}

enum Val {
    Int(i32),
    Num(f32),
    /// One of a list of words.
    Word(String),
    Text(String),
    Color([f32; 3]),
    Xyz(Vec3),
    /// A curve over some input: times, and values.
    Ramp(Vec<(f32, f32)>),
}
use Val::*;

#[derive(Default)]
struct Rec {
    kind: &'static str,
    name: String,
    id: u32,
    /// Items in space: which mesh layer, or a running number.
    layr: Option<u32>,
    links: Vec<(&'static str, u32, u32)>,
    chans: Vec<(String, Val)>,
    /// Movement: channel, and keys as (seconds, value, kind).
    keys: Vec<(String, Vec<crate::anim::Key>)>,
}
impl Rec {
    fn int(&mut self, n: &str, v: i32) -> &mut Self {
        self.put(n, Int(v))
    }
    fn on(&mut self, n: &str, v: bool) -> &mut Self {
        self.int(n, v as i32)
    }
    fn num(&mut self, n: &str, v: f32) -> &mut Self {
        self.put(n, Num(v))
    }
    fn word(&mut self, n: &str, v: &str) -> &mut Self {
        self.put(n, Word(v.into()))
    }
    fn text(&mut self, n: &str, v: &str) -> &mut Self {
        self.put(n, Text(v.into()))
    }
    fn color(&mut self, n: &str, v: [f32; 3]) -> &mut Self {
        self.put(n, Color(v))
    }
    fn vec(&mut self, n: &str, v: Vec3) -> &mut Self {
        self.put(n, Xyz(v))
    }
    fn put(&mut self, n: &str, v: Val) -> &mut Self {
        self.chans.push((n.into(), v));
        self
    }
    fn link(&mut self, g: &'static str, to: u32, at: u32) -> &mut Self {
        self.links.push((g, to, at));
        self
    }
}

#[derive(Default)]
struct Book {
    recs: Vec<Rec>,
    names: Vec<String>,
    at: HashMap<String, u32>,
    envs: Out,
    count: u32,
}
impl Book {
    fn add(&mut self, kind: &'static str, name: &str) -> &mut Rec {
        let id = self.recs.len() as u32;
        self.recs.push(Rec { kind, name: name.into(), id, ..Default::default() });
        self.recs.last_mut().unwrap()
    }
    fn name(&mut self, n: &str) -> u32 {
        if let Some(k) = self.at.get(n) {
            return *k;
        }
        self.names.push(n.into());
        self.at.insert(n.into(), self.names.len() as u32 - 1);
        self.names.len() as u32 - 1
    }
    /// One curve: keys with their slopes on both sides. Gives back its number.
    fn curve(&mut self, keys: &[(f32, f32, u8)], straight: bool) -> u32 {
        let id = self.count;
        self.count += 1;
        let n = keys.len();
        let line = |a: usize, b: usize| (keys[b].1 - keys[a].1) / (keys[b].0 - keys[a].0).max(1e-6);
        // Slopes that never let the curve swing past a key, the same rule as while playing.
        let soft = |k: usize| {
            if k == 0 || k + 1 >= n {
                return 0.0;
            }
            let (s, u) = (line(k - 1, k), line(k, k + 1));
            if s * u <= 0.0 { 0.0 } else { ((s + u) * 0.5).clamp(-3.0 * s.abs().min(u.abs()), 3.0 * s.abs().min(u.abs())) }
        };
        self.envs.chunk(b"ENVL", |o| {
            o.vx(id).u32(0);
            o.part(b"PRE ", |o| _ = o.u16(1)).part(b"POST", |o| _ = o.u16(1));
            for (k, (t, v, ease)) in keys.iter().enumerate() {
                o.part(b"KEY ", |o| _ = o.f32(*t).f32(*v));
                // The kind of a key describes the way to the next one.
                let side = |way: u8, out: bool| match way {
                    2 => (0x20, 0.0),
                    1 if out && k + 1 < n => (4, line(k, k + 1)),
                    1 if !out && k > 0 => (2, line(k - 1, k)),
                    _ => (0x10, soft(k)),
                };
                let ease = if straight { 1 } else { *ease };
                let before = if k > 0 { if straight { 1 } else { keys[k - 1].2 } } else { ease };
                let (a, b) = (side(if before == 2 { 0 } else { before }, false), side(ease, true));
                let weight = |s: f32, dt: f32| dt.max(1e-3) / 3.0 * (1.0 + s * s).sqrt();
                let gap = |a: usize, b: usize| if b < n && a < b { keys[b].0 - keys[a].0 } else { 1.0 };
                o.part(b"TANI", |o| _ = o.u16(a.0).u16(0).f32(a.1).f32(weight(a.1, gap(k.wrapping_sub(1), k))).f32(*v));
                o.part(b"TANO", |o| _ = o.u32(if a == b { 0 } else { 6 }).u16(b.0).u16(0).f32(b.1).f32(weight(b.1, gap(k, k + 1))).f32(*v));
                o.part(b"FLAG", |o| _ = o.u32(0xf00));
            }
        });
        id
    }
    fn write_items(&mut self, o: &mut Out) {
        let recs = std::mem::take(&mut self.recs);
        let mut seen: HashMap<&str, u32> = HashMap::new();
        let (mut setup, mut scene) = (Out::default(), Out::default());
        for r in &recs {
            let nth = seen.entry(r.kind).or_default();
            *nth += 1;
            let mut i = Out::default();
            i.text(r.kind).text(&r.name).u32(r.id);
            if let Some(l) = r.layr {
                i.part(b"LAYR", |o| _ = o.u32(l).u32(9).u32(LIT));
            }
            for (g, to, at) in &r.links {
                i.part(b"LINK", |o| _ = o.text(g).u32(*to).u32(*at));
            }
            let set = &mut setup;
            set.part(b"ITEM", |o| _ = o.u32(r.id));
            for (n, v) in &r.chans {
                let three = |i: &mut Out, l: [f32; 3], w: [&str; 3]| {
                    i.part(b"CHNV", |o| {
                        o.text(n).u16(2).u16(3);
                        l.iter().zip(w).for_each(|(v, w)| _ = o.text(w).f32(*v));
                    });
                };
                let mut single = |n: &str, t: u16, f: &dyn Fn(&mut Out)| {
                    let k = self.name(n);
                    set.part(b"CHAN", |o| f(o.vx(k).u16(t).vx(0)));
                    k
                };
                match v {
                    Int(v) => {
                        let k = single(n, 1, &|o| _ = o.u32(*v as u32));
                        i.part(b"CHAN", |o| _ = o.vx(k).u16(1).u32(*v as u32));
                    }
                    Num(v) => {
                        let k = single(n, 2, &|o| _ = o.f32(*v));
                        i.part(b"CHAN", |o| _ = o.vx(k).u16(2).f32(*v));
                    }
                    Word(v) => {
                        let k = single(n, 3, &|o| _ = o.text(v));
                        i.part(b"CHAN", |o| _ = o.vx(k).u16(3).text(v));
                    }
                    Text(v) => {
                        i.part(b"CHNS", |o| _ = o.text(n).text(v));
                        set.part(b"CHNS", |o| _ = o.text(n).text(v));
                    }
                    Color(v) => {
                        three(&mut i, *v, ["R", "G", "B"]);
                        ["R", "G", "B"].iter().zip(v).for_each(|(w, v)| _ = single(&format!("{n}.{w}"), 2, &|o| _ = o.f32(*v)));
                    }
                    Xyz(v) => {
                        three(&mut i, v.to_array(), ["X", "Y", "Z"]);
                        ["X", "Y", "Z"].iter().zip(v.to_array()).for_each(|(w, v)| _ = single(&format!("{n}.{w}"), 2, &|o| _ = o.f32(v)));
                    }
                    Ramp(l) => {
                        let l: Vec<(f32, f32, u8)> = l.iter().map(|k| (k.0, k.1, 1)).collect();
                        let (e, k) = (self.curve(&l, true), self.name(n));
                        i.part(b"GRAD", |o| _ = o.text(n).vx(e).u32(0).text("float").text("float"));
                        set.part(b"GRAD", |o| _ = o.vx(k).vx(e).u32(0).text("").text("float").text("float"));
                    }
                }
            }
            if !r.keys.is_empty() {
                scene.part(b"ITEM", |o| _ = o.u32(r.id));
            }
            for (n, l) in &r.keys {
                let l: Vec<(f32, f32, u8)> = l.iter().map(|k| (k.t, k.v, k.ease)).collect();
                let (k, e) = (self.name(n), self.curve(&l, false));
                scene.part(b"CHAN", |o| _ = o.vx(k).u16(0x12).vx(e).f32(l[0].1));
            }
            i.part(b"UNIQ", |o| _ = o.text(&format!("{}{nth:03}", r.kind))).part(b"UIDX", |o| _ = o.u32(1));
            o.raw(b"ITEM").u32(i.0.len() as u32).raw(&i.0).even();
        }
        o.raw(&self.envs.0);
        // What is done now rests on the scene's movement, and that on the settings.
        for (k, (name, body)) in [("edit", Out::default()), ("scene", scene), ("setup", setup)].into_iter().enumerate() {
            o.chunk(b"ACTN", |o| {
                o.text(name).text(name).u32(k as u32);
                if k < 2 {
                    o.part(b"PRNT", |o| _ = o.u32(k as u32 + 1));
                }
                o.raw(&body.0);
            });
        }
        o.chunk(b"AANI", |o| _ = o.part(b"AASE", |o| _ = o.u32(0).u16(1).u32(0)));
    }
}

/// Words from the scene that stand for polygon labels; each has its number in the file.
#[derive(Default)]
struct Tags(Vec<String>);
impl Tags {
    fn at(&mut self, t: &str) -> u16 {
        let k = self.0.iter().position(|x| x == t).unwrap_or_else(|| {
            self.0.push(t.into());
            self.0.len() - 1
        });
        k.min(u16::MAX as usize) as u16
    }
}

/// Names for the materials that occur only once; the first one is the base.
fn labels(s: &Scene) -> Vec<String> {
    let mut l: Vec<String> = vec!["Default".into()];
    for m in s.materials.iter().skip(1) {
        let n = if m.name.trim().is_empty() { "Material" } else { m.name.as_str() };
        let free = (1..).map(|k| if k == 1 { n.to_string() } else { format!("{n} ({k})") }).find(|n| !l.contains(n)).unwrap();
        l.push(free);
    }
    l
}

fn mesh(o: &mut Out, m: &Mesh, tags: &mut Tags, mats: &[String]) {
    o.chunk(b"PNTS", |o| m.pos.iter().for_each(|p| _ = o.vec(*p)));
    if let Some((a, b)) = m.bounds_all() {
        o.chunk(b"BBOX", |o| _ = o.vec(a).vec(b));
    }
    let map = |o: &mut Out, kind: &[u8; 4], dim: u16, name: &str, f: &mut dyn FnMut(&mut Out)| {
        o.chunk(b"VMPA", |o| _ = o.u32(1).u32(6));
        o.chunk(b"VMAP", |o| f(o.raw(kind).u16(dim).text(name)));
    };
    // A point has one place on the texture; corners that differ are listed apart.
    let mut common: Map<u32, Vec2> = Map::default();
    m.polys.iter().filter(|p| p.uvs().is_some()).flat_map(|p| &p.uv).for_each(|u| _ = common.entry(u.0).or_insert(u.1));
    // A polygon that is not on the map must not find places for all its points.
    m.polys.iter().filter(|p| p.uvs().is_none()).flat_map(|p| &p.v).for_each(|v| _ = common.remove(v));
    if m.polys.iter().any(|p| p.uvs().is_some()) {
        let mut l: Vec<_> = common.iter().collect();
        l.sort_by_key(|u| *u.0);
        map(o, b"TXUV", 2, "Texture", &mut |o| l.iter().for_each(|(v, u)| _ = o.vx(**v).f32(u.x).f32(u.y)));
    }
    for k in &m.maps {
        map(o, b"WGHT", 1, &k.name, &mut |o| k.val.iter().take(m.pos.len()).enumerate().filter(|v| v.1.is_finite()).for_each(|(v, w)| _ = o.vx(v as u32).f32(*w)));
    }
    if !m.crease.is_empty() {
        map(o, b"SUBV", 1, "Subdivision", &mut |_| {});
    }
    for k in m.sets.iter().filter(|k| k.mode < 2) {
        map(o, if k.mode == 0 { b"PICK" } else { b"EPCK" }, 0, &k.name, &mut |o| k.v.iter().filter(|_| k.mode == 0).for_each(|v| _ = o.vx(*v)));
    }
    // More corners than a polygon may have in the file: it goes out as triangles.
    let mut list: Vec<(Vec<u32>, usize)> = vec![];
    for (i, p) in m.polys.iter().enumerate() {
        if p.v.len() <= 1023 { list.push((p.v.clone(), i)) } else { list.extend(m.triangulate(i).iter().map(|t| (t.map(|c| p.v[c]).to_vec(), i))) }
    }
    for (kind, subd) in [(b"PSUB", true), (b"FACE", false)] {
        let l: Vec<&(Vec<u32>, usize)> = list.iter().filter(|p| m.polys[p.1].subd == subd).collect();
        if l.is_empty() {
            continue;
        }
        o.chunk(b"POLS", |o| {
            o.raw(kind);
            for (v, _) in &l {
                o.u16(v.len() as u16);
                v.iter().for_each(|v| _ = o.vx(*v));
            }
        });
        let mut far = Out::default();
        for (n, (v, p)) in l.iter().enumerate() {
            let p = &m.polys[*p];
            for c in v.iter().filter(|_| p.uvs().is_some()) {
                let u = p.uv_of(*c).unwrap();
                if common.get(c) != Some(&u) {
                    far.vx(*c).vx(n as u32).f32(u.x).f32(u.y);
                }
            }
        }
        if !far.0.is_empty() {
            o.chunk(b"VMAD", |o| _ = o.raw(b"TXUV").u16(2).text("Texture").raw(&far.0));
        }
        let mut tag = |kind: &[u8; 4], f: &dyn Fn(&Poly) -> String| {
            let mut t = Out::default();
            for (n, (_, p)) in l.iter().enumerate() {
                let w = f(&m.polys[*p]);
                if !w.is_empty() {
                    t.vx(n as u32).u16(tags.at(&w));
                }
            }
            if !t.0.is_empty() {
                o.chunk(b"PTAG", |o| _ = o.raw(kind).raw(&t.0));
            }
        };
        tag(b"MATR", &|p| mats.get(p.mat as usize).unwrap_or(&mats[0]).clone());
        tag(b"PART", &|p| m.part_name(p.part));
        tag(b"PICK", &|p| m.sets.iter().filter(|s| s.mode == 2 && p.tag >> s.bit & 1 > 0).map(|s| s.name.replace(';', ",")).collect::<Vec<_>>().join(";"));
    }
    for (kind, line) in [(b"CURV", Line::Curve), (b"BEZR", Line::Bezier), (b"BSPL", Line::BSpline)] {
        let l: Vec<&Curve> = m.curves.iter().filter(|c| c.kind == line && c.v.len() < 1023).collect();
        if l.is_empty() {
            continue;
        }
        o.chunk(b"POLS", |o| {
            o.raw(kind);
            for c in &l {
                // Closed curves come back to their first point.
                o.u16(c.v.len() as u16 + c.closed as u16);
                c.v.iter().chain(c.v.iter().take(c.closed as usize)).for_each(|v| _ = o.vx(*v));
            }
        });
        let t = tags.at("Default");
        o.chunk(b"PTAG", |o| {
            o.raw(b"MATR");
            (0..l.len()).for_each(|n| _ = o.vx(n as u32).u16(t));
        });
    }
    if !m.crease.is_empty() {
        let mut l: Vec<_> = m.crease.iter().collect();
        l.sort_by_key(|c| *c.0);
        o.chunk(b"VMED", |o| {
            o.raw(b"SUBV").u16(1).text("Subdivision");
            l.iter().for_each(|(e, w)| _ = o.vx(e.0).vx(e.1).f32(**w));
        });
    }
    for k in m.sets.iter().filter(|k| k.mode == 1 && !k.v.is_empty()) {
        o.chunk(b"VMED", |o| {
            o.raw(b"EPCK").u16(0).text(&k.name);
            k.v.iter().for_each(|v| _ = o.vx(*v));
        });
    }
}

fn material(r: &mut Rec, m: &Material) {
    r.color("diffCol", m.diff_col).num("diffAmt", m.diff_amt).color("specCol", m.spec_col).num("specAmt", m.spec_amt);
    r.color("reflCol", m.refl_col).num("reflAmt", m.refl_amt).color("tranCol", m.tran_col).num("tranAmt", m.tran_amt);
    r.color("lumiCol", m.lum_col).num("radiance", m.lum).num("coatAmt", m.coat).num("dissAmt", m.dissolve);
    r.num("diffRough", m.diff_rough).num("rough", m.rough).num("specFres", m.spec_fres).num("reflFres", m.fresnel);
    r.num("refIndex", m.ior).num("tranRough", m.tran_rough).num("bumpAmp", m.bump).num("smooth", 1.0);
    r.num("smAngle", m.smooth.to_radians()).on("reflBlur", m.blurry);
}

/// The channel a setting of a pattern has in the file.
pub fn more_word(n: &str) -> String {
    match n {
        "Transition Width" => "transWidth",
        "Frequencies" => "octaves",
        "Frequency Ratio" => "freqRatio",
        "Amplitude Ratio" => "ampRatio",
        "Cell Width" => "cellWidth",
        "Line Width" => "lineWidth",
        "Dot Width" => "dotWidth",
        "Yarn Width" => "yarnWidth",
        "Ring Scale" => "ringScale",
        "Wave Scale" => "waveScale",
        "Grain Scale" => "grainScale",
        "Value Variation" => "varyValue",
        "Graininess" => "grain",
        "Waviness" => "wave",
        o => return o.to_lowercase(),
    }
    .into()
}

/// Settings by name, the way files have them.
fn sheet(r: &mut Rec, p: &crate::tools::Params) {
    use crate::wool::Cell;
    crate::wool::cells(p, |k, v| {
        match v {
            Cell::Num(v) => r.num(k, v),
            Cell::Whole(v) => r.int(k, v),
            Cell::Word(v) => r.word(k, &v),
            Cell::Color(v) => r.color(k, v),
            Cell::Three(v) => r.vec(k, v),
        };
    });
}
struct Tree<'a> {
    s: &'a Scene,
    mats: &'a [String],
    ids: &'a HashMap<u32, u32>,
    /// File items of the pictures.
    pics: Vec<u32>,
    render: u32,
}
impl Tree<'_> {
    fn layer(&self, b: &mut Book, l: &Layer, up: u32, nth: u32) {
        let s = self.s;
        let pat;
        let kind = match &l.kind {
            Kind::Group { .. } => "mask",
            Kind::Material { .. } => "advancedMaterial",
            Kind::Shader(_) => "defaultShader",
            Kind::Output(_) => "renderOutput",
            Kind::Env => "envMaterial",
            Kind::Image { .. } => "imageMap",
            Kind::Constant { .. } => "constant",
            Kind::Gradient { .. } => "gradient",
            Kind::Fur(_) => "furMaterial",
            Kind::Pattern(p) => {
                pat = p.pat.words().name.to_lowercase();
                ["cellular", "checker", "dots", "grid", "noise", "ripples", "weave", "wood"].into_iter().find(|k| *k == pat).unwrap_or("noise")
            }
        };
        let texture = matches!(l.kind, Kind::Image { .. } | Kind::Constant { .. } | Kind::Gradient { .. } | Kind::Pattern(_));
        let base = l.name.is_empty() && matches!(l.kind, Kind::Material { of: Some(0), .. });
        let r = b.add(kind, if base { "Base Material" } else { &l.name });
        let id = r.id;
        r.link("parent", up, nth);
        r.on("enable", l.on).num("opacity", l.opacity).word("blend", shade::BLEND_WORDS[l.blend.min(14) as usize]).on("invert", l.invert);
        r.text("effect", if kind == "mask" { "(all)" } else { &l.effect });
        match &l.kind {
            Kind::Group { by, item } => {
                let (kind, tag) = match by {
                    By::All => ("Material", String::new()),
                    By::Material(k) => ("Material", self.mats.get(*k as usize).cloned().unwrap_or_default()),
                    By::Part(k) => ("Part", s.items.iter().filter_map(|i| i.mesh()).find(|m| m.polys.iter().any(|p| p.part == *k)).map(|m| m.part_name(*k)).unwrap_or(format!("Part {k}"))),
                    By::Set(n) => ("Selection Set", n.replace(';', ",")),
                };
                r.text("ptag", &tag).text("ptyp", kind).on("submask", false).word("surfType", "all").on("addLayer", true);
                if let Some(i) = item.and_then(|i| self.ids.get(&i)) {
                    r.link("shadeLoc", *i, 0);
                }
            }
            Kind::Material { of, own } => material(r, of.and_then(|k| s.materials.get(k as usize)).unwrap_or(own)),
            Kind::Shader(k) => {
                r.num("dirMult", k.direct).num("indMult", k.indirect).num("indSat", k.saturation);
                ["shadCast", "shadRecv", "visCam", "visInd", "visRefl", "visRefr"].iter().zip(k.flags).for_each(|(n, v)| _ = r.on(n, v));
                r.word("alphaType", ["opacity", "constant", "shadow"][k.alpha.min(2) as usize]).num("alphaVal", k.alpha_val);
                r.word("fogType", ["none", "linear", "exp"][k.fog.min(2) as usize]).color("fogColor", k.fog_col).on("fogEnv", k.fog_env);
                r.num("fogStart", k.fog_start).num("fogEnd", k.fog_end).num("fogDensity", k.fog_density);
            }
            Kind::Output(k) => {
                r.num("gamma", k.gamma).num("white", k.white).num("inputBlackLevel", k.black).num("saturation", k.saturation).num("depthMax", k.depth);
                r.text("filename", "").text("format", "");
            }
            Kind::Env => {
                let e = &s.env;
                r.word("type", if e.gradient { "grad4" } else { "constant" });
                r.color("zenColor", e.zenith).color("skyColor", e.sky).color("gndColor", e.ground).color("nadColor", e.nadir);
                r.num("skyExp", e.sky_exp).num("gndExp", e.ground_exp);
            }
            Kind::Image { pic, low, high, alpha } => {
                r.num("sourceLow", *low).num("sourceHigh", *high).word("alpha", ["use", "ignore", "only"][(*alpha).min(2) as usize]);
                if let Some(p) = pic.and_then(|p| self.pics.get(p)) {
                    r.link("shadeLoc", *p, 0);
                }
            }
            Kind::Constant { value, color } => _ = r.num("value", *value).color("color", *color),
            Kind::Fur(f) => sheet(r, &f.p),
            Kind::Gradient { input, keys } => {
                r.text("param", shade::INPUTS[(*input as usize).min(shade::INPUTS.len() - 1)].1);
                let mut keys = keys.clone();
                keys.sort_by(|a, b| a.at.total_cmp(&b.at));
                for (c, n) in ["color.R", "color.G", "color.B"].into_iter().enumerate() {
                    r.put(n, Ramp(keys.iter().map(|k| (k.at, k.color[c])).collect()));
                }
                r.put("value", Ramp(keys.iter().map(|k| (k.at, k.value)).collect()));
            }
            Kind::Pattern(p) => {
                let w = p.pat.words();
                if let Some(f) = w.forms.get(p.form as usize) {
                    r.word("type", &f.to_lowercase());
                }
                for a in 0..2 {
                    r.num(["value1", "value2"][a], p.val[a]).color(["color1", "color2"][a], p.col[a]).num(["alpha1", "alpha2"][a], p.alpha[a]);
                }
                r.num("bias", p.bias).num("gain", p.gain);
                w.more.iter().zip(p.more).for_each(|(m, v)| _ = r.num(&more_word(m.0), v));
            }
        }
        if texture {
            let place = &l.place;
            let n = b.recs.len() as u32;
            b.recs[id as usize].link("shadeLoc", n, 1);
            let t = b.add("txtrLocator", "");
            t.word("projType", shade::PROJECTION_WORDS[place.proj.min(5) as usize]).word("projAxis", ["x", "y", "z"][place.axis.min(2) as usize]);
            t.num("wrapU", place.wrap[0]).num("wrapV", place.wrap[1]);
            for (n, k) in ["tileU", "tileV"].iter().zip(place.tile) {
                t.word(n, ["repeat", "mirror", "edge", "reset"][k.min(3) as usize]);
            }
            t.num("uvRotation", place.turn.to_radians()).on("world", place.world).vec("size", place.size).text("uvMap", "Texture");
            space(b, n, place.pos, place.rot, None, &[], 1.0);
        }
        for (k, l) in s.kids(l.id).enumerate() {
            self.layer(b, l, id, k as u32);
        }
    }
}

/// Place, turn and size of an item, each an item of its own in the file.
fn space(b: &mut Book, of: u32, pos: Vec3, rot: Vec3, scl: Option<Vec3>, keys: &[Track], fps: f32) {
    let turn = Vec3::splat(1f32.to_radians());
    let list = [("scale", "scl", scl, 6), ("rotation", "rot", Some(rot * turn), 3), ("translation", "pos", Some(pos), 0)];
    for (n, (kind, chan, v, first)) in list.into_iter().enumerate() {
        let Some(v) = v else { continue };
        let r = b.add(kind, "");
        r.link("xfrmCore", of, n as u32).word("type", "core").vec(chan, v);
        if kind == "rotation" {
            r.word("order", "zxy");
        }
        for t in keys.iter().filter(|t| (first..first + 3).contains(&t.chan) && !t.keys.is_empty()) {
            let f = if first == 3 { 1f32.to_radians() } else { 1.0 };
            r.keys.push((format!("{chan}.{}", ["X", "Y", "Z"][(t.chan - first) as usize]), timed(&t.keys, fps, f)));
        }
    }
}
fn timed(l: &[crate::anim::Key], fps: f32, f: f32) -> Vec<crate::anim::Key> {
    l.iter().map(|k| crate::anim::Key { t: k.t / fps, v: k.v * f, ease: k.ease }).collect()
}

/// A number that tells whether the other chunks are still the ones we wrote.
pub fn mark(d: &[u8]) -> u32 {
    d.iter().fold(0x811c_9dc5u32, |h, b| (h ^ *b as u32).wrapping_mul(0x0100_0193))
}

/// A file name for a picture: letters that every system takes.
fn file_name(i: usize, n: &str) -> String {
    let c: String = n.chars().map(|c| if c.is_alphanumeric() || " -_()".contains(c) { c } else { '_' }).take(60).collect();
    format!("{:02} {}.png", i + 1, c.trim())
}

/// The whole scene as an LXO file. Pictures are written beside it.
pub fn save(p: &Path, s: &Scene) -> Result<(), String> {
    let mut s = s.clone();
    s.settle();
    let mut folder = None;
    if !s.images.is_empty() {
        let d = p.with_file_name(format!("{} Images", p.file_stem().unwrap_or_default().to_string_lossy()));
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        for (i, k) in s.images.iter().enumerate() {
            std::fs::write(d.join(file_name(i, &k.name)), crate::io::png_bytes(k.w as usize, k.h as usize, &k.px)?).map_err(|e| e.to_string())?;
        }
        folder = Some(d);
    }
    let data = bytes(&s, folder.as_deref())?;
    crate::io::write_safely(p, &data)
}

/// The file as bytes. Without a folder the pictures have names only.
pub fn bytes(s: &Scene, folder: Option<&Path>) -> Result<Vec<u8>, String> {
    let mats = labels(s);
    let fps = s.time.fps.max(1.0);
    let (mut b, mut tags, mut meshes) = (Book::default(), Tags::default(), Out::default());
    b.name("unknown");
    // Items in space come first, so that their numbers are known to the links.
    let ids: HashMap<u32, u32> = s.items.iter().enumerate().map(|(n, i)| (i.id, n as u32)).collect();
    let mut layers = 0;
    for (n, i) in s.items.iter().enumerate() {
        let solid = match &i.what {
            What::Mesh(m) => Some((m.clone(), i.level)),
            What::Replica(..) => s.shape(i.id),
            _ => None,
        };
        let kind = match &i.what {
            _ if solid.is_some() => "mesh",
            What::Camera(_) => "camera",
            What::Light(l) => if l.point { "pointLight" } else { "sunLight" },
            What::Instance(_) => "meshInst",
            What::Joint => "locator",
            What::Grains(g) => g.sort.word(),
            _ => "groupLocator",
        };
        let r = b.add(kind, &i.name);
        r.layr = Some(n as u32);
        if let Some(up) = i.parent.and_then(|p| ids.get(&p)) {
            let nth = s.items[..n].iter().filter(|k| k.parent == i.parent).count();
            r.link("parent", *up, nth as u32);
        }
        if let What::Instance(of) = &i.what
            && let Some(of) = ids.get(of)
        {
            r.link("source", *of, 0);
        }
        r.word("visible", if i.visible { "default" } else { "off" }).word("render", "default").num("size", 1.0);
        let mut own = None;
        match &i.what {
            What::Camera(c) => {
                r.num("focalLen", c.focal).num("apertureX", c.film[0]).num("apertureY", c.film[1]).on("dof", c.dof).num("focusDist", c.focus);
                r.num("fStop", c.fstop).word("projType", "persp").num("target", c.focus);
                own = Some("focalLen");
            }
            What::Grains(g) => {
                sheet(r, &g.p);
                if !g.text.is_empty() {
                    r.text("expression", &g.text);
                }
                // The names of these two links are our own; other programs do not know them.
                for (n, o) in [("particleSource", g.of), ("particleSim", g.sim)] {
                    if let Some(o) = o.and_then(|o| ids.get(&o)) {
                        r.link(n, *o, 0);
                    }
                }
                own = g.p.has("rate").then_some("rate");
            }
            What::Light(l) => {
                r.num("radiance", l.power);
                if !l.point {
                    r.num("spread", l.soft.to_radians());
                }
                own = Some("radiance");
            }
            _ => {}
        }
        if let (Some(c), Some(t)) = (own, i.keys.iter().find(|t| t.chan == 10 && !t.keys.is_empty())) {
            r.keys.push((c.into(), timed(&t.keys, fps, 1.0)));
        }
        if let Some((m, level)) = solid {
            meshes.chunk(b"LAYR", |o| {
                o.u16(layers).u16(if i.visible { 9 } else { 8 }).vec(Vec3::ZERO).text(&i.name).u16(0xffff).f32(level as f32).f32(5f32.to_radians());
                [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].iter().for_each(|v| _ = o.f32(*v));
                o.u32(n as u32).raw(&[0, 0x10, 0, 0, 0, 0, 0, 0, 0, 1, 0, 2, 0, 2, 0, 2, 0, 1, 0, 1]);
            });
            layers += 1;
            mesh(&mut meshes, &m, &mut tags, &mats);
        }
    }
    for (n, i) in s.items.iter().enumerate() {
        space(&mut b, n as u32, i.pos, i.rot, Some(i.scl), &i.keys, fps);
        if let What::Light(l) = &i.what {
            b.add("lightMaterial", "").link("parent", n as u32, 0).on("enable", true).color("lightCol", l.color);
        }
    }
    let t = &s.time;
    let (from, to) = t.span.unwrap_or((t.start, t.end));
    let r = b.add("scene", "");
    r.num("time", t.now / fps).num("sceneS", t.start / fps).num("sceneE", t.end / fps).num("currentS", from / fps).num("currentE", to / fps);
    r.num("workS", from / fps).num("workE", to / fps).word("timeSys", "frames").num("fps", fps).int("upAxis", 1);
    let r = b.add("polyRender", "");
    let render = r.id;
    if let Some(c) = s.main_cam().and_then(|c| ids.get(&c)) {
        r.link("shadeLoc", *c, 0);
    }
    let g = &s.render;
    r.int("resX", g.w as i32).int("resY", g.h as i32).word("resUnit", "pixels").on("globEnable", g.indirect).int("globLimit", g.bounces as i32);
    r.int("first", t.start as i32).int("last", t.end as i32).int("step", 1);
    r.word("aa", &format!("s{}", g.samples.clamp(1, 4096).next_power_of_two()));
    let r = b.add("environment", "");
    let env = r.id;
    r.num("radiance", s.env.power).on("visCam", s.env.visible);
    let mut pics = vec![];
    for (i, k) in s.images.iter().enumerate() {
        let f = file_name(i, &k.name);
        let f = folder.map(|d| d.join(&f).to_string_lossy().replace('\\', "/")).unwrap_or(f);
        let r = b.add("videoStill", &k.name);
        r.text("filename", &f).text("colorspace", "(default)").text("format", "PNG");
        pics.push(r.id);
    }
    let tree = Tree { s, mats: &mats, ids: &ids, pics, render };
    for (root, up) in [(RENDER, tree.render), (ENV, env)] {
        for (k, l) in s.kids(root).enumerate() {
            tree.layer(&mut b, l, up, k as u32);
        }
    }
    debug_assert!(LIBRARY > ENV);
    let mut items = Out::default();
    b.write_items(&mut items);

    let mut o = Out::default();
    o.raw(b"FORM").u32(0).raw(b"LXOB");
    o.chunk(b"VRSN", |o| _ = o.u32(4).u32(0).text(&format!("{} {}", crate::io::APP, env!("CARGO_PKG_VERSION"))));
    o.chunk(b"ENCO", |o| _ = o.u32(2));
    o.chunk(b"TAGS", |o| tags.0.iter().for_each(|t| _ = o.text(t)));
    o.chunk(b"CHNM", |o| {
        o.u32(b.names.len() as u32);
        b.names.iter().for_each(|n| _ = o.text(n));
    });
    o.raw(&meshes.0).raw(&items.0);
    let all = serde_json::to_vec(s).map_err(|e| e.to_string())?;
    crate::io::readable::<Scene>(&all)?;
    let m = mark(&o.0[12..]);
    o.chunk(OWN, |o| _ = o.u32(1).u32(m).raw(&all));
    let n = u32::try_from(o.0.len() - 8).map_err(|_| "The scene is too large for this kind of file")?;
    o.0[4..8].copy_from_slice(&n.to_be_bytes());
    Ok(o.0)
}
