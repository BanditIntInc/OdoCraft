//! The shader tree: layers that are laid over each other from bottom to top
//! and together say what a surface looks like.
use crate::mesh::Mesh;
use crate::render::decode;
use crate::scene::*;
use glam::{Mat4, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// The fixed branches of the tree. Layers count from ten.
pub const RENDER: u32 = 0;
pub const ENV: u32 = 1;
pub const LIBRARY: u32 = 2;
const FIRST: u32 = 10;

pub const BLENDS: [&str; 15] = [
    "Normal", "Add", "Subtract", "Difference", "Normal Multiply", "Divide", "Multiply", "Screen", "Overlay", "Soft Light", "Hard Light", "Darken", "Lighten", "Color Dodge", "Color Burn",
];
/// The words the original's files use for the same list.
pub const BLEND_WORDS: [&str; 15] = [
    "normal", "add", "subtract", "difference", "normalmult", "divide", "multiply", "screen", "overlay", "softlight", "hardlight", "darken", "lighten", "colordodge", "colorburn",
];

/// Which polygons a group is for.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub enum By {
    All,
    Material(u16),
    Part(u16),
    /// A stored selection of polygons, by name.
    Set(String),
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Shader {
    pub direct: f32,
    pub indirect: f32,
    pub saturation: f32,
    /// Cast shadows, receive shadows, seen by the camera, by indirect light, in reflections, through refractions.
    pub flags: [bool; 6],
    /// 0 opacity, 1 constant, 2 shadow catcher
    pub alpha: u8,
    pub alpha_val: f32,
    /// 0 none, 1 linear, 2 exponential
    pub fog: u8,
    pub fog_col: [f32; 3],
    pub fog_env: bool,
    pub fog_start: f32,
    pub fog_end: f32,
    pub fog_density: f32,
}
impl Default for Shader {
    fn default() -> Self {
        Shader { direct: 1.0, indirect: 1.0, saturation: 1.0, flags: [true; 6], alpha: 0, alpha_val: 1.0, fog: 0, fog_col: [0.5; 3], fog_env: false, fog_start: 0.0, fog_end: 10.0, fog_density: 0.1 }
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Output {
    pub gamma: f32,
    pub white: f32,
    pub black: f32,
    pub saturation: f32,
    /// Distance that is shown as white in a depth picture.
    pub depth: f32,
}
impl Default for Output {
    fn default() -> Self {
        Output { gamma: 2.2, white: 1.0, black: 0.0, saturation: 1.0, depth: 10.0 }
    }
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub enum Pat {
    Checker,
    Noise,
    Cellular,
    Grid,
    Dots,
    Wood,
    Weave,
    Ripples,
}
/// What the settings of a pattern are called.
pub struct Words {
    pub name: &'static str,
    /// Names of the two sides.
    pub sides: [&'static str; 2],
    pub forms: &'static [&'static str],
    /// (name, starting value, smallest, largest)
    pub more: &'static [(&'static str, f32, f32, f32)],
}
impl Pat {
    pub const ALL: [Pat; 8] = [Pat::Cellular, Pat::Checker, Pat::Dots, Pat::Grid, Pat::Noise, Pat::Ripples, Pat::Weave, Pat::Wood];
    pub fn words(self) -> Words {
        let w = |name, sides, forms, more| Words { name, sides, forms, more };
        match self {
            Pat::Checker => w("Checker", ["1", "2"], &["Square", "Cube"], &[("Transition Width", 0.0, 0.0, 1.0)]),
            Pat::Noise => w(
                "Noise",
                ["1", "2"],
                &["Simple", "Fractal", "Turbulence"],
                &[("Frequencies", 3.0, 1.0, 10.0), ("Frequency Ratio", 2.0, 0.1, 10.0), ("Amplitude Ratio", 0.5, 0.0, 1.0)],
            ),
            Pat::Cellular => w(
                "Cellular",
                ["Cell", "Filler"],
                &["Round", "Angular"],
                &[
                    ("Cell Width", 0.75, 0.0, 2.0), ("Transition Width", 0.5, 0.0, 1.0), ("Frequencies", 1.0, 1.0, 10.0), ("Frequency Ratio", 2.0, 0.1, 10.0), ("Amplitude Ratio", 0.5, 0.0, 1.0),
                    ("Value Variation", 0.0, 0.0, 1.0),
                ],
            ),
            Pat::Grid => w("Grid", ["Line", "Filler"], &["Line", "Triangle", "Square", "Hexagon", "Cube"], &[("Line Width", 0.1, 0.0, 1.0), ("Transition Width", 0.0, 0.0, 1.0)]),
            Pat::Dots => w("Dots", ["Dot", "Filler"], &["Triangle", "Square", "Hexagon", "Cube"], &[("Dot Width", 0.5, 0.0, 2.0), ("Transition Width", 0.0, 0.0, 1.0)]),
            Pat::Wood => w(
                "Wood",
                ["Ring", "Filler"],
                &[],
                &[("Ring Scale", 0.2, 0.001, 10.0), ("Waviness", 0.2, 0.0, 1.0), ("Wave Scale", 0.2, 0.001, 10.0), ("Graininess", 0.2, 0.0, 1.0), ("Grain Scale", 0.02, 0.001, 1.0)],
            ),
            Pat::Weave => w("Weave", ["Yarn", "Gap"], &[], &[("Yarn Width", 0.75, 0.0, 1.0), ("Roundness", 1.0, 0.0, 1.0)]),
            Pat::Ripples => w("Ripples", ["Crest", "Trough"], &[], &[("Sources", 3.0, 1.0, 32.0), ("Wavelength", 0.2, 0.001, 10.0), ("Phase", 0.0, -100.0, 100.0)]),
        }
    }
}
/// Two sides, each with a value, a colour and an opacity, and what divides them.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Pattern {
    pub pat: Pat,
    pub form: u8,
    pub val: [f32; 2],
    pub col: [[f32; 3]; 2],
    pub alpha: [f32; 2],
    pub bias: f32,
    pub gain: f32,
    pub more: [f32; 6],
}
impl Pattern {
    pub fn new(pat: Pat) -> Pattern {
        let mut more = [0.0; 6];
        pat.words().more.iter().zip(&mut more).for_each(|(w, m)| *m = w.1);
        Pattern { pat, form: 0, val: [1.0, 0.0], col: [[1.0; 3], [0.0; 3]], alpha: [1.0; 2], bias: 0.5, gain: 0.5, more }
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Key {
    pub at: f32,
    pub color: [f32; 3],
    pub value: f32,
}
/// What a gradient can follow: name, and the word files use.
pub const INPUTS: [(&str, &str); 10] = [
    ("Incidence", "incidenceAngle"), ("Slope", "slope"), ("Distance to Camera", "cameraDistance"), ("Texture U", "textureU"), ("Texture V", "textureV"), ("Height", "locatorY"),
    ("Driver A", "driverA"), ("Driver B", "driverB"), ("Driver C", "driverC"), ("Driver D", "driverD"),
];
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub enum Kind {
    /// Limits the layers inside to some polygons, and to one item if wanted.
    Group { by: By, item: Option<u32> },
    /// The values of a material in the list, or its own when there is no number.
    Material { of: Option<u16>, own: Box<Material> },
    Shader(Shader),
    Output(Output),
    /// The colours of the surroundings.
    Env,
    /// `alpha`: 0 use, 1 ignore, 2 only
    Image { pic: Option<usize>, low: f32, high: f32, alpha: u8 },
    Constant { value: f32, color: [f32; 3] },
    Gradient { input: u8, keys: Vec<Key> },
    Pattern(Pattern),
    /// Hair grows from the polygons this layer reaches.
    Fur(Box<crate::hair::Fur>),
}

pub const PROJECTIONS: [&str; 6] = ["Solid", "Planar", "Cylindrical", "Spherical", "Cubic", "UV Map"];
pub const PROJECTION_WORDS: [&str; 6] = ["none", "planar", "cylindrical", "spherical", "cubic", "uv"];
pub const TILES: [&str; 4] = ["Repeat", "Mirror", "Edge", "Reset"];
/// Where and how a texture lies on the surface.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Place {
    pub proj: u8,
    pub axis: u8,
    pub pos: Vec3,
    pub rot: Vec3,
    pub size: Vec3,
    pub world: bool,
    pub wrap: [f32; 2],
    pub tile: [u8; 2],
    /// Degrees.
    pub turn: f32,
}
impl Default for Place {
    fn default() -> Self {
        Place { proj: 0, axis: 1, pos: Vec3::ZERO, rot: Vec3::ZERO, size: Vec3::ONE, world: false, wrap: [1.0; 2], tile: [0; 2], turn: 0.0 }
    }
}
impl Place {
    pub fn uv() -> Place {
        Place { proj: 5, ..Place::default() }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Layer {
    pub id: u32,
    /// Empty: the name follows from what the layer does.
    #[serde(default)]
    pub name: String,
    pub kind: Kind,
    /// The group it is in, or one of the fixed branches.
    pub up: u32,
    pub on: bool,
    pub opacity: f32,
    pub blend: u8,
    pub invert: bool,
    /// Word of the thing it changes; see `EFFECTS`.
    pub effect: String,
    #[serde(default)]
    pub place: Place,
}

// ---------------------------------------------------------------- effects

// Every number that describes a surface has its place in one list, so layers can mix all of them alike.
pub const DC: usize = 0;
pub const DA: usize = 3;
pub const DR: usize = 4;
pub const SC: usize = 5;
pub const SA: usize = 8;
pub const SF: usize = 9;
pub const RO: usize = 10;
pub const RC: usize = 11;
pub const RA: usize = 14;
pub const RF: usize = 15;
pub const TC: usize = 16;
pub const TA: usize = 19;
pub const TR: usize = 20;
pub const LC: usize = 21;
pub const LU: usize = 24;
pub const CO: usize = 25;
pub const DI: usize = 26;
pub const ST: usize = 27;
pub const IOR: usize = 28;
pub const RB: usize = 29;
pub const BA: usize = 30;
pub const BU: usize = 31;
pub const NO: usize = 32;
pub const DV: usize = 35;
/// The shader's own numbers begin here.
pub const SH: usize = 39;
pub const S_DIR: usize = 39;
pub const S_IND: usize = 40;
pub const S_SAT: usize = 41;
pub const S_FLAG: usize = 42;
pub const S_ALPHA: usize = 48;
pub const S_AVAL: usize = 49;
pub const S_FOG: usize = 50;
pub const S_FCOL: usize = 51;
pub const S_FENV: usize = 54;
pub const S_FBEG: usize = 55;
pub const S_FEND: usize = 56;
pub const S_FDEN: usize = 57;
/// How long and how close hairs grow, and the way they lie, in directions of the texture.
pub const FL: usize = 58;
pub const FD: usize = 59;
pub const FT: usize = 60;
pub const FV: usize = 63;
pub const N: usize = 66;

/// (word in files, shown name, place in the list, how many numbers, group in the menu)
pub const EFFECTS: [(&str, &str, usize, usize, u8); 30] = [
    ("diffAmount", "Diffuse Amount", DA, 1, 0),
    ("diffColor", "Diffuse Color", DC, 3, 0),
    ("diffRough", "Diffuse Roughness", DR, 1, 0),
    ("dissolve", "Dissolve", DI, 1, 0),
    ("lumiAmount", "Luminous Amount", LU, 1, 0),
    ("lumiColor", "Luminous Color", LC, 3, 0),
    ("reflAmount", "Reflection Amount", RA, 1, 0),
    ("reflColor", "Reflection Color", RC, 3, 0),
    ("reflFresnel", "Reflection Fresnel", RF, 1, 0),
    ("rough", "Roughness", RO, 1, 0),
    ("specAmount", "Specular Amount", SA, 1, 0),
    ("specColor", "Specular Color", SC, 3, 0),
    ("specFresnel", "Specular Fresnel", SF, 1, 0),
    ("tranAmount", "Transparent Amount", TA, 1, 0),
    ("tranColor", "Transparent Color", TC, 3, 0),
    ("tranRough", "Refraction Roughness", TR, 1, 0),
    ("coatAmount", "Clearcoat Amount", CO, 1, 0),
    ("bump", "Bump", BU, 1, 1),
    ("normal", "Normal", NO, 3, 1),
    ("stencil", "Stencil", ST, 1, 1),
    ("furLength", "Fur Length", FL, 1, 1),
    ("furDensity", "Fur Density", FD, 1, 1),
    ("furDirection", "Fur Direction", FT, 3, 1),
    ("furVector", "Fur Vector", FV, 3, 1),
    ("driverA", "Driver A", DV, 1, 2),
    ("driverB", "Driver B", DV + 1, 1, 2),
    ("driverC", "Driver C", DV + 2, 1, 2),
    ("driverD", "Driver D", DV + 3, 1, 2),
    ("groupMask", "Group Mask", N, 1, 2),
    ("layerMask", "Layer Mask", N + 1, 1, 2),
];
pub const EFFECT_GROUPS: [&str; 3] = ["Basic Channels", "Surface Shading", "Shader Control"];

/// (word, shown name, group in the menu)
pub const OUTPUTS: [(&str, &str, u8); 24] = [
    ("shade.color", "Final Color", 0),
    ("shade.alpha", "Alpha", 0),
    ("depth", "Depth", 0),
    ("mat.diffAmt", "Diffuse Amount", 1),
    ("mat.diffCol", "Diffuse Color", 1),
    ("mat.specAmt", "Specular Amount", 1),
    ("mat.specCol", "Specular Color", 1),
    ("mat.rough", "Roughness", 1),
    ("mat.reflAmt", "Reflection Amount", 1),
    ("mat.tranAmt", "Transparent Amount", 1),
    ("shadow", "Shadow Density", 2),
    ("occl.ambient", "Ambient Occlusion", 2),
    ("shade.diffuse", "Diffuse Shading (Total)", 3),
    ("shade.diffDir", "Diffuse Shading (Direct)", 3),
    ("shade.diffInd", "Diffuse Shading (Indirect)", 3),
    ("shade.specular", "Specular Shading", 3),
    ("shade.reflection", "Reflection Shading", 3),
    ("shade.transparency", "Transparent Shading", 3),
    ("shade.luminosity", "Luminous Shading", 3),
    ("shade.normal", "Shading Normal", 4),
    ("geo.normal", "Geometric Normal", 4),
    ("geo.surface", "Surface ID", 4),
    ("geo.uv", "UV Coordinates", 4),
    ("geo.world", "World Coordinates", 4),
];
pub const OUTPUT_GROUPS: [&str; 5] = ["Basic", "Material", "Lighting", "Shading", "Geometry"];

pub fn effect_name(e: &str) -> &str {
    let l = EFFECTS.iter().map(|x| (x.0, x.1)).chain(OUTPUTS.iter().map(|x| (x.0, x.1)));
    l.chain([("fullShade", "Full Shading"), ("envColor", "Environment Color"), ("displace", "Displacement"), ("subsAmount", "Subsurface Amount"), ("subsColor", "Subsurface Color"), ("", "(all)")])
        .find(|x| x.0 == e)
        .map(|x| x.1)
        .unwrap_or(e)
}

// ---------------------------------------------------------------- the tree in a scene

fn gone<T>(l: &mut Option<T>, bad: impl Fn(&T) -> bool) {
    if l.as_ref().is_some_and(bad) {
        *l = None;
    }
}
impl Scene {
    pub fn layer(&self, id: u32) -> Option<&Layer> {
        self.layers.iter().find(|l| l.id == id)
    }
    pub fn layer_mut(&mut self, id: u32) -> Option<&mut Layer> {
        self.layers.iter_mut().find(|l| l.id == id)
    }
    /// Layers of a group, the lowest first.
    pub fn kids(&self, up: u32) -> impl DoubleEndedIterator<Item = &Layer> {
        self.layers.iter().filter(move |l| l.up == up)
    }
    pub fn layer_under(&self, id: u32, top: u32) -> bool {
        let mut at = id;
        for _ in 0..64 {
            if at == top {
                return true;
            }
            match self.layer(at) {
                Some(l) => at = l.up,
                None => return false,
            }
        }
        true
    }
    /// Puts a new layer on top of a branch, or right above another layer.
    pub fn add_layer(&mut self, kind: Kind, up: u32, above: Option<u32>) -> u32 {
        let id = self.layers.iter().map(|l| l.id + 1).max().unwrap_or(FIRST).max(FIRST);
        let (effect, proj) = match &kind {
            Kind::Shader(_) => ("fullShade", 0),
            Kind::Output(_) => ("shade.color", 0),
            Kind::Env => ("envColor", 0),
            Kind::Group { .. } | Kind::Material { .. } | Kind::Fur(_) => ("", 0),
            _ if self.layer_under(up, ENV) => ("envColor", 3),
            Kind::Image { .. } => ("diffColor", 5),
            _ => ("diffColor", 0),
        };
        let place = Place { proj, ..Place::default() };
        let l = Layer { id, name: String::new(), kind, up, on: true, opacity: 1.0, blend: 0, invert: false, effect: effect.into(), place };
        let at = above.and_then(|a| self.layers.iter().position(|l| l.id == a && l.up == up)).map(|i| i + 1).unwrap_or(self.layers.len());
        self.layers.insert(at, l);
        id
    }
    /// The group that shows a material on its polygons.
    pub fn group_of(&self, k: usize) -> Option<u32> {
        self.layers.iter().find(|l| matches!(l.kind, Kind::Group { by: By::Material(m), .. } if m as usize == k) && l.up != LIBRARY).map(|l| l.id)
    }
    /// Highest layer below the shaders and outputs, where new groups go.
    pub fn below_shader(&self) -> Option<u32> {
        let l: Vec<&Layer> = self.kids(RENDER).collect();
        let n = l.iter().position(|l| matches!(l.kind, Kind::Shader(_) | Kind::Output(_))).unwrap_or(l.len());
        n.checked_sub(1).map(|n| l[n].id)
    }
    /// Makes sure a material has its group in the tree.
    pub fn need_group(&mut self, k: usize) -> u32 {
        if let Some(g) = self.group_of(k) {
            return g;
        }
        let group = Kind::Group { by: By::Material(k as u16), item: None };
        let g = match self.below_shader() {
            Some(a) => self.add_layer(group, RENDER, Some(a)),
            None => {
                let g = self.add_layer(group, RENDER, None);
                let l = self.layers.pop().unwrap();
                self.layers.insert(0, l);
                g
            }
        };
        self.add_layer(Kind::Material { of: Some(k as u16), own: Default::default() }, g, None);
        g
    }
    /// Gives everything that has no layers yet its usual ones. Cheap when there is nothing to do.
    pub fn settle(&mut self) {
        if self.layered == self.materials.len() && self.materials.iter().all(|m| m.tex.is_none()) {
            return;
        }
        if self.layered == 0 {
            self.layers.clear();
            self.add_layer(Kind::Material { of: Some(0), own: Default::default() }, RENDER, None);
            let s = self.add_layer(Kind::Shader(Shader::default()), RENDER, None);
            self.add_layer(Kind::Output(Output::default()), RENDER, None);
            let a = self.add_layer(Kind::Output(Output { gamma: 1.0, ..Output::default() }), RENDER, None);
            let e = self.add_layer(Kind::Env, ENV, None);
            self.layer_mut(s).unwrap().name = "Base Shader".into();
            self.layer_mut(a).unwrap().effect = "shade.alpha".into();
            self.layer_mut(e).unwrap().name = "Environment Material".into();
            self.layered = 1;
        }
        for k in self.layered..self.materials.len() {
            self.need_group(k);
        }
        self.layered = self.materials.len();
        for k in 0..self.materials.len() {
            if let Some(t) = self.materials[k].tex.take() {
                self.set_tex(k, Some(t));
            }
        }
    }
    /// Repairs what a damaged or edited file may hold.
    pub fn check_layers(&mut self) {
        let mut seen = HashSet::new();
        self.layers.retain(|l| l.id >= FIRST && seen.insert(l.id));
        let (nm, ni) = (self.materials.len(), self.images.len());
        self.layered = self.layered.min(nm);
        let items: HashSet<u32> = self.items.iter().map(|i| i.id).collect();
        for l in &mut self.layers {
            l.opacity = if l.opacity.is_finite() { l.opacity.clamp(0.0, 1.0) } else { 1.0 };
            l.blend = l.blend.min(14);
            match &mut l.kind {
                Kind::Image { pic, .. } => gone(pic, |p| *p >= ni),
                Kind::Material { of, .. } => gone(of, |k| *k as usize >= nm),
                Kind::Group { by, item } => {
                    gone(item, |i| !items.contains(i));
                    if matches!(by, By::Material(k) if *k as usize >= nm) {
                        *by = By::Material(0);
                    }
                }
                _ => {}
            }
        }
        // Layers whose group is missing or goes round in circles move to the library.
        let lost: Vec<u32> = self.layers.iter().filter(|l| ![RENDER, ENV, LIBRARY].iter().any(|r| self.reaches(l.id, *r))).map(|l| l.id).collect();
        self.layers.iter_mut().filter(|l| lost.contains(&l.id)).for_each(|l| l.up = LIBRARY);
    }
    fn reaches(&self, id: u32, root: u32) -> bool {
        let mut at = id;
        for _ in 0..64 {
            if at == root {
                return true;
            }
            match self.layer(at) {
                Some(l) => at = l.up,
                None => return false,
            }
        }
        false
    }
    pub fn remove_layers(&mut self, ids: &[u32]) {
        let gone: Vec<u32> = self.layers.iter().map(|l| l.id).filter(|l| ids.iter().any(|i| self.layer_under(*l, *i))).collect();
        self.layers.retain(|l| !gone.contains(&l.id));
    }
    /// Copies a layer with everything in it, right above the first one.
    pub fn copy_layer(&mut self, id: u32) -> Option<u32> {
        let l = self.layer(id)?.clone();
        let own = |s: &Scene, k: Kind| match k {
            // A copy of a material can be changed on its own.
            Kind::Material { of: Some(m), .. } => Kind::Material { of: None, own: Box::new(s.materials[m as usize].clone()) },
            k => k,
        };
        let inside: Vec<Layer> = self.layers.iter().filter(|x| x.id != id && self.layer_under(x.id, id)).cloned().collect();
        let kind = own(self, l.kind.clone());
        let new = self.add_layer(kind, l.up, Some(id));
        let mut to = HashMap::from([(id, new)]);
        let dress = |s: &mut Scene, n: u32, l: &Layer| {
            let t = s.layer_mut(n).unwrap();
            *t = Layer { id: n, up: t.up, kind: t.kind.clone(), ..l.clone() };
        };
        dress(self, new, &l);
        // Parents may come after their children in the list, so names go first.
        for x in &inside {
            let kind = own(self, x.kind.clone());
            let n = self.add_layer(kind, l.up, None);
            dress(self, n, x);
            to.insert(x.id, n);
        }
        for x in &inside {
            let up = to[&x.up];
            self.layer_mut(to[&x.id]).unwrap().up = up;
        }
        Some(new)
    }
    /// Moves layers into a group, right above or below another layer, or on top.
    pub fn move_layers(&mut self, ids: &[u32], up: u32, near: Option<(u32, bool)>) -> bool {
        if ids.iter().any(|i| self.layer_under(up, *i) || near.is_some_and(|n| n.0 == *i)) {
            return false;
        }
        let (mut out, rest): (Vec<Layer>, Vec<Layer>) = std::mem::take(&mut self.layers).into_iter().partition(|l| ids.contains(&l.id));
        self.layers = rest;
        out.iter_mut().for_each(|l| l.up = up);
        let at = near.and_then(|(n, above)| Some(self.layers.iter().position(|l| l.id == n)? + above as usize)).unwrap_or(self.layers.len());
        self.layers.splice(at..at, out);
        true
    }
    pub fn layer_name(&self, l: &Layer) -> String {
        if !l.name.is_empty() {
            return l.name.clone();
        }
        let word = |t: &str| format!("{t} ({})", effect_name(&l.effect));
        match &l.kind {
            Kind::Group { by, item } => {
                let on = item.and_then(|i| self.get(i)).map(|i| i.name.clone());
                match by {
                    By::All => on.map(|n| format!("{n} (Item)")).unwrap_or("Group".into()),
                    By::Material(k) => format!("{} (Material)", self.materials.get(*k as usize).map(|m| m.name.as_str()).unwrap_or("?")),
                    By::Part(p) => format!("Part {p} (Part)"),
                    By::Set(n) => format!("{n} (Selection Set)"),
                }
            }
            Kind::Material { of: Some(0), .. } => "Base Material".into(),
            Kind::Material { .. } => "Material".into(),
            Kind::Shader(_) => "Shader".into(),
            Kind::Output(_) => format!("{} Output", effect_name(&l.effect)),
            Kind::Env => "Environment Material".into(),
            Kind::Image { pic, .. } => format!("{} (Image)", pic.and_then(|p| self.images.get(p)).map(|p| p.name.as_str()).unwrap_or("No picture")),
            Kind::Constant { .. } => word("Constant"),
            Kind::Gradient { .. } => word("Gradient"),
            Kind::Pattern(p) => word(p.pat.words().name),
            Kind::Fur(_) => "Fur Material".into(),
        }
    }
    /// The material a layer belongs to.
    pub fn layer_mat(&self, id: u32) -> Option<usize> {
        let mut at = id;
        for _ in 0..64 {
            let l = self.layer(at)?;
            match l.kind {
                Kind::Group { by: By::Material(k), .. } => return Some(k as usize),
                Kind::Material { of: Some(k), .. } => return Some(k as usize),
                _ if l.up == RENDER => return matches!(l.kind, Kind::Image { .. }).then_some(0),
                _ => at = l.up,
            }
        }
        None
    }
    fn tex_layer(&self, k: usize) -> Option<u32> {
        let up = if k == 0 { RENDER } else { self.group_of(k)? };
        self.kids(up).rev().find(|l| matches!(l.kind, Kind::Image { .. }) && l.effect == "diffColor").map(|l| l.id)
    }
    /// The picture that colours a material.
    pub fn tex_of(&self, k: usize) -> Option<usize> {
        match self.layer(self.tex_layer(k)?)?.kind {
            Kind::Image { pic, .. } => pic,
            _ => None,
        }
    }
    pub fn set_tex(&mut self, k: usize, to: Option<usize>) {
        match (self.tex_layer(k), to) {
            (Some(l), None) => self.remove_layers(&[l]),
            (Some(l), Some(t)) => {
                let l = self.layer_mut(l).unwrap();
                l.on = true;
                if let Kind::Image { pic, .. } = &mut l.kind {
                    *pic = Some(t);
                }
            }
            (None, Some(t)) => {
                let kind = Kind::Image { pic: Some(t), low: 0.0, high: 1.0, alpha: 0 };
                if k == 0 {
                    // Right above the lowest material, so that the groups above it stay as they are.
                    let base = self.kids(RENDER).find(|l| matches!(l.kind, Kind::Material { of: Some(0), .. })).map(|l| l.id);
                    self.add_layer(kind, RENDER, base);
                } else {
                    let g = self.need_group(k);
                    self.add_layer(kind, g, None);
                }
            }
            _ => {}
        }
    }
    /// Takes over the layers of another scene whose materials and pictures were added to this one.
    pub fn join_layers(&mut self, o: &Scene, materials: usize, images: usize, items: &HashMap<u32, u32>) {
        let mut to = HashMap::from([(ENV, LIBRARY), (LIBRARY, LIBRARY)]);
        // Its lowest material turns into a group of its own.
        let base = self.need_group(materials);
        self.remove_layers(&self.kids(base).map(|l| l.id).collect::<Vec<_>>());
        for l in &o.layers {
            if matches!(l.kind, Kind::Shader(_) | Kind::Output(_) | Kind::Env) || l.up == ENV {
                continue;
            }
            let mut kind = l.kind.clone();
            match &mut kind {
                Kind::Group { by, item } => {
                    if let By::Material(k) = by {
                        *k += materials as u16;
                    }
                    *item = item.and_then(|i| items.get(&i).copied());
                }
                Kind::Material { of: Some(k), .. } => *k += materials as u16,
                Kind::Image { pic: Some(p), .. } => *p += images,
                _ => {}
            }
            let group = matches!(kind, Kind::Group { .. });
            let above = self.below_shader();
            let id = if l.up == RENDER && group { self.add_layer(kind, RENDER, above) } else { self.add_layer(kind, if l.up == RENDER { base } else { LIBRARY }, None) };
            let t = self.layer_mut(id).unwrap();
            *t = Layer { id, up: t.up, kind: t.kind.clone(), ..l.clone() };
            to.insert(l.id, id);
        }
        for l in o.layers.iter().filter(|l| l.up >= FIRST) {
            if let (Some(me), Some(up)) = (to.get(&l.id).copied(), to.get(&l.up).copied()) {
                self.layer_mut(me).unwrap().up = up;
            }
        }
        self.layered = self.materials.len();
    }
    pub fn outputs(&self) -> Vec<(String, String, Output)> {
        let l = self.kids(RENDER).filter(|l| l.on);
        l.filter_map(|l| if let Kind::Output(o) = &l.kind { Some((self.layer_name(l), l.effect.clone(), o.clone())) } else { None }).collect()
    }
}

// ---------------------------------------------------------------- working it out

/// Everything there is to know about one spot of a surface.
#[derive(Clone, PartialEq, Debug)]
pub struct Surf(pub [f32; N]);
impl Default for Surf {
    fn default() -> Self {
        let mut s = Surf([0.0; N]);
        s.material(&Material::default());
        s.shader(&Shader::default());
        s.0[NO..NO + 3].copy_from_slice(&[0.5, 0.5, 1.0]);
        s.0[FL..N].copy_from_slice(&[1.0, 1.0, 0.5, 0.5, 1.0, 0.5, 0.5, 1.0]);
        s
    }
}
impl Surf {
    pub fn v3(&self, i: usize) -> Vec3 {
        Vec3::new(self.0[i], self.0[i + 1], self.0[i + 2])
    }
    fn put3(&mut self, i: usize, c: [f32; 3]) {
        self.0[i..i + 3].copy_from_slice(&c);
    }
    pub fn material(&mut self, m: &Material) {
        self.put3(DC, m.diff_col);
        self.put3(SC, m.spec_col);
        self.put3(RC, m.refl_col);
        self.put3(TC, m.tran_col);
        self.put3(LC, m.lum_col);
        for (i, v) in [
            (DA, m.diff_amt), (DR, m.diff_rough), (SA, m.spec_amt), (SF, m.spec_fres), (RO, m.rough), (RA, m.refl_amt), (RF, m.fresnel), (TA, m.tran_amt), (TR, m.tran_rough), (LU, m.lum), (CO, m.coat),
            (DI, m.dissolve), (IOR, m.ior), (RB, m.blurry as u8 as f32), (BA, m.bump),
        ] {
            self.0[i] = v;
        }
    }
    fn shader(&mut self, s: &Shader) {
        for (i, v) in [
            (S_DIR, s.direct), (S_IND, s.indirect), (S_SAT, s.saturation), (S_ALPHA, s.alpha as f32), (S_AVAL, s.alpha_val), (S_FOG, s.fog as f32), (S_FENV, s.fog_env as u8 as f32), (S_FBEG, s.fog_start),
            (S_FEND, s.fog_end), (S_FDEN, s.fog_density),
        ] {
            self.0[i] = v;
        }
        self.put3(S_FCOL, s.fog_col);
        s.flags.iter().enumerate().for_each(|(i, f)| self.0[S_FLAG + i] = *f as u8 as f32);
    }
    /// Colour in the 3D view.
    pub fn plain(&self) -> Vec3 {
        self.v3(DC) * self.0[DA] + self.v3(LC) * self.0[LU]
    }
}

/// How one number lies on another.
pub fn blend(mode: u8, b: f32, l: f32) -> f32 {
    match mode {
        1 => b + l,
        2 => b - l,
        3 => (b - l).abs(),
        4 | 6 => b * l,
        5 => b / l.max(1e-4),
        7 => 1.0 - (1.0 - b) * (1.0 - l),
        8 => if b < 0.5 { 2.0 * b * l } else { 1.0 - 2.0 * (1.0 - b) * (1.0 - l) },
        9 => if l < 0.5 { b - (1.0 - 2.0 * l) * b * (1.0 - b) } else { b + (2.0 * l - 1.0) * (b.max(0.0).sqrt() - b) },
        10 => if l < 0.5 { 2.0 * b * l } else { 1.0 - 2.0 * (1.0 - b) * (1.0 - l) },
        11 => b.min(l),
        12 => b.max(l),
        13 => if b <= 0.0 { 0.0 } else { (b / (1.0 - l).max(1e-4)).min(1.0) },
        14 => if b >= 1.0 { 1.0 } else { 1.0 - ((1.0 - b) / l.max(1e-4)).min(1.0) },
        _ => l,
    }
}

/// A spot that textures are asked about.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub world: Vec3,
    pub local: Vec3,
    /// Direction the surface faces, seen from the item itself.
    pub n: Vec3,
    /// How far it faces up, from -1 to 1.
    pub up: f32,
    pub uv: Vec2,
    /// Cosine between the surface and the look at it.
    pub cos: f32,
    pub dist: f32,
}
/// A texture made ready for use.
#[derive(Clone, Debug)]
struct Tex {
    kind: Kind,
    to: Mat4,
    place: Place,
    turn: Vec2,
    opacity: f32,
    invert: bool,
    /// The colours are directions, not light.
    raw: bool,
}
impl Tex {
    fn new(l: &Layer) -> Tex {
        let p = &l.place;
        let size = Vec3::from_array(p.size.to_array().map(|x| if x.abs() < 1e-6 { 1e-6 } else { x }));
        let to = Mat4::from_scale_rotation_translation(size, crate::tools::euler(p.rot), p.pos).inverse();
        Tex { kind: l.kind.clone(), to, place: p.clone(), turn: Vec2::from_angle(-p.turn.to_radians()), opacity: l.opacity, invert: l.invert, raw: matches!(l.effect.as_str(), "normal" | "furDirection" | "furVector") }
    }
    /// Uses only the texture map, so it can be drawn as a picture.
    fn flat(&self) -> bool {
        match &self.kind {
            Kind::Constant { .. } => true,
            Kind::Gradient { input, .. } => matches!(input, 3 | 4),
            _ => self.place.proj == 5,
        }
    }
    /// Place in the pattern, or nothing where the texture does not reach.
    fn find(&self, s: &Spot) -> Option<(Vec3, Vec2)> {
        let p = &self.place;
        let q = self.to.transform_point3(if p.world { s.world } else { s.local });
        let face = |a: usize, q: Vec3| match a {
            0 => Vec2::new(-q.z, q.y),
            1 => Vec2::new(q.x, -q.z),
            _ => Vec2::new(q.x, q.y),
        };
        let a = p.axis.min(2) as usize;
        // Round shapes stand upright along the axis.
        let r = match a {
            0 => Vec3::new(-q.y, q.x, q.z),
            1 => q,
            _ => Vec3::new(q.x, q.z, -q.y),
        };
        let around = || r.x.atan2(-r.z) / std::f32::consts::TAU + 0.5;
        let uv = match p.proj {
            0 => {
                // A hair below the surface, so a face right between two cells belongs to one of them.
                let q = q - self.to.transform_vector3(s.n).normalize_or_zero() * 1e-4;
                return Some((q, face(a, q)));
            }
            1 => face(a, q) + 0.5,
            2 => Vec2::new(around(), r.y + 0.5),
            3 => Vec2::new(around(), r.normalize_or(Vec3::Y).y.clamp(-1.0, 1.0).asin() / std::f32::consts::PI + 0.5),
            4 => {
                let n = self.to.transform_vector3(s.n).abs();
                face(if n.x >= n.y && n.x >= n.z { 0 } else if n.y >= n.z { 1 } else { 2 }, q) + 0.5
            }
            _ => {
                if !s.uv.is_finite() {
                    return None;
                }
                s.uv
            }
        };
        let mut uv = if p.turn != 0.0 { self.turn.rotate(uv - 0.5) + 0.5 } else { uv } * Vec2::from(p.wrap);
        for i in 0..2 {
            let x = uv[i];
            uv[i] = match p.tile[i] {
                1 => if x.floor() as i64 & 1 == 0 { x } else { 1.0 - x.fract() },
                2 => x.clamp(0.0, 0.99999),
                3 if !(0.0..1.0).contains(&x) => return None,
                _ => x,
            };
        }
        Some((Vec3::new(uv.x, uv.y, 0.0), uv))
    }
    /// Value, colour and opacity at a spot.
    fn at(&self, s: &Spot, pics: &[Picture], drive: &[f32]) -> (f32, Vec3, f32) {
        let (v, c, a) = match &self.kind {
            Kind::Constant { value, color } => (*value, Vec3::from(*color), 1.0),
            Kind::Gradient { input, keys } => {
                let x = match input {
                    0 => s.cos.clamp(0.0, 1.0).acos().to_degrees(),
                    1 => (s.up * 0.5 + 0.5).clamp(0.0, 1.0),
                    2 => s.dist,
                    3 | 4 => {
                        if !s.uv.is_finite() {
                            return (0.0, Vec3::ZERO, 0.0);
                        }
                        s.uv[*input as usize - 3]
                    }
                    5 => self.to.transform_point3(if self.place.world { s.world } else { s.local }).y,
                    d => drive.get(*d as usize - 6).copied().unwrap_or(0.0),
                };
                let (v, c) = ramp(keys, x);
                (v, c, 1.0)
            }
            Kind::Image { pic, low, high, alpha } => {
                let Some(i) = pic.and_then(|p| pics.get(p)) else { return (0.0, Vec3::ZERO, 0.0) };
                let Some((_, uv)) = self.find(s) else { return (0.0, Vec3::ZERO, 0.0) };
                let (c, a) = i.dot(uv);
                let c = if *alpha == 2 { Vec3::splat(a) } else { c };
                let span = high - low;
                let v = low + (c.x * 0.299 + c.y * 0.587 + c.z * 0.114) * span;
                let c = c * span + *low;
                (v, Vec3::from_array(c.to_array().map(|c| if *alpha == 2 || self.raw { c } else { decode(c.max(0.0)) })), if *alpha == 0 { a } else { 1.0 })
            }
            Kind::Pattern(p) => {
                let Some((q, _)) = self.find(s) else { return (0.0, Vec3::ZERO, 0.0) };
                let t = shape(p, q);
                let l = |a: f32, b: f32| b + (a - b) * t;
                (l(p.val[0], p.val[1]), Vec3::from(p.col[1]).lerp(Vec3::from(p.col[0]), t), l(p.alpha[0], p.alpha[1]))
            }
            _ => (0.0, Vec3::ZERO, 0.0),
        };
        if self.invert { (1.0 - v, Vec3::ONE - c, a) } else { (v, c, a) }
    }
    fn mask(&self, s: &Spot, pics: &[Picture], drive: &[f32]) -> f32 {
        let (v, _, a) = self.at(s, pics, drive);
        1.0 + ((v * a).clamp(0.0, 1.0) - 1.0) * self.opacity
    }
}
pub fn ramp(k: &[Key], x: f32) -> (f32, Vec3) {
    let Some(i) = k.iter().position(|k| k.at >= x) else { return k.last().map(|k| (k.value, Vec3::from(k.color))).unwrap_or((0.0, Vec3::ZERO)) };
    let b = &k[i];
    let Some(a) = i.checked_sub(1).map(|i| &k[i]) else { return (b.value, Vec3::from(b.color)) };
    let t = (x - a.at) / (b.at - a.at).max(1e-9);
    (a.value + (b.value - a.value) * t, Vec3::from(a.color).lerp(Vec3::from(b.color), t))
}

// ---------------------------------------------------------------- patterns

fn mix(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^ h >> 16
}
fn chance(p: glam::IVec3, k: u32) -> f32 {
    let h = mix((p.x as u32).wrapping_mul(0x8da6_b343) ^ (p.y as u32).wrapping_mul(0xd816_3841) ^ (p.z as u32).wrapping_mul(0xcb1a_b31f) ^ k.wrapping_mul(0x9e37_79b9));
    (h >> 8) as f32 / 16_777_216.0
}
/// Smooth random hills between -1 and 1.
pub fn hills(p: Vec3) -> f32 {
    let f = p.floor();
    let (i, t) = (f.as_ivec3(), p - f);
    let w = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let mut sum = 0.0;
    for k in 0..8 {
        let o = glam::IVec3::new(k & 1, k >> 1 & 1, k >> 2 & 1);
        let g = {
            let z = chance(i + o, 1) * 2.0 - 1.0;
            let (s, c) = (chance(i + o, 2) * std::f32::consts::TAU).sin_cos();
            let r = (1.0 - z * z).max(0.0).sqrt();
            Vec3::new(c * r, s * r, z)
        };
        let of = o.as_vec3();
        let m = of * w + (1.0 - of) * (1.0 - w);
        sum += m.x * m.y * m.z * g.dot(t - of);
    }
    (sum * 1.7).clamp(-1.0, 1.0)
}
/// Distance to the nearest scattered point, and that point's own number.
fn cells(p: Vec3, angular: bool) -> (f32, f32) {
    let i = p.floor().as_ivec3();
    let mut best = (f32::MAX, 0.0);
    for k in 0..27 {
        let c = i + glam::IVec3::new(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1);
        let d = (c.as_vec3() + Vec3::new(chance(c, 3), chance(c, 4), chance(c, 5)) - p).abs();
        let d = if angular { d.max_element() } else { d.length() };
        if d < best.0 {
            best = (d, chance(c, 6));
        }
    }
    best
}
/// 1 inside a width, 0 outside, with a soft rim.
fn inside(d: f32, width: f32, soft: f32) -> f32 {
    let r = width * 0.5;
    let s = (soft * r).max(1e-5);
    let t = ((r - d) / s).clamp(0.0, 1.0);
    if soft <= 0.0 { (d < r) as u8 as f32 } else { t * t * (3.0 - 2.0 * t) }
}
/// Distance to the nearest point and nearest line of a honeycomb.
fn comb(u: Vec2) -> (f32, f32) {
    let r = Vec2::new(1.0, 3f32.sqrt());
    let near = |u: Vec2| u - r * (u / r).round();
    let (a, b) = (near(u), near(u - r * 0.5));
    let g = if a.length_squared() < b.length_squared() { a } else { b };
    let q = g.abs();
    (g.length(), 0.5 - q.x.max(q.dot(Vec2::new(0.5, 3f32.sqrt() * 0.5))))
}
/// How much a spot belongs to the first side of a pattern, from 0 to 1.
pub fn shape(p: &Pattern, q: Vec3) -> f32 {
    let m = &p.more;
    let line = |x: f32| (x - x.round()).abs();
    let t = match p.pat {
        Pat::Checker => {
            let s = q * 2.0;
            let n = if p.form == 1 { 3 } else { 2 };
            // Squares that lie on a surface along two axes still show on every side of a block.
            let s = if n == 2 && q.z != 0.0 { Vec3::new(s.x + s.z.floor(), s.y, 0.0) } else { s };
            let odd = (0..n).map(|i| (s[i] + 1e-5).floor() as i64).sum::<i64>() & 1;
            let edge = (0..n).map(|i| line(s[i] + 1e-5)).fold(1.0, f32::min);
            let hard = if odd == 0 { 1.0 } else { 0.0 };
            if m[0] > 0.0 { 0.5 + (hard - 0.5) * (edge / (m[0] * 0.5)).min(1.0) } else { hard }
        }
        Pat::Noise => {
            let n = if p.form == 0 { 1 } else { m[0].round().clamp(1.0, 10.0) as usize };
            let (mut f, mut a, mut sum, mut all) = (2.0, 1.0, 0.0, 0.0);
            for i in 0..n {
                let h = hills(q * f + i as f32 * 17.3);
                sum += a * if p.form == 2 { h.abs() * 2.0 - 1.0 } else { h };
                all += a;
                f *= m[1];
                a *= m[2];
            }
            sum / all * 0.5 + 0.5
        }
        Pat::Cellular => {
            let n = m[2].round().clamp(1.0, 10.0) as usize;
            let (mut f, mut a, mut sum, mut all) = (4.0, 1.0, 0.0, 0.0);
            for i in 0..n {
                let (d, r) = cells(q * f + i as f32 * 7.7, p.form == 1);
                sum += a * inside(d, m[0] * 1.6, m[1]) * (1.0 - m[5] * r);
                all += a;
                f *= m[3];
                a *= m[4];
            }
            sum / all
        }
        Pat::Grid => {
            let s = q * 4.0;
            let d = match p.form {
                0 => line(s.x),
                1 => {
                    let k = 3f32.sqrt();
                    line(s.y * 2.0 / k).min(line(s.x + s.y / k)).min(line(s.x - s.y / k)) * k * 0.5
                }
                3 => comb(Vec2::new(s.x, s.y)).1,
                4 => line(s.x).min(line(s.y)).min(line(s.z)),
                _ => line(s.x).min(line(s.y)),
            };
            inside(d, m[0], m[1])
        }
        Pat::Dots => {
            let s = q * 4.0;
            let d = match p.form {
                1 => Vec2::new(line(s.x), line(s.y)).length(),
                3 => Vec3::new(line(s.x), line(s.y), line(s.z)).length(),
                0 => comb(Vec2::new(s.x, s.y)).0,
                _ => {
                    // The corners of a honeycomb.
                    let (u, o) = (Vec2::new(s.x, s.y), Vec2::new(0.0, 0.577_35));
                    comb(u + o).0.min(comb(u - o).0)
                }
            };
            inside(d, m[0], m[1])
        }
        Pat::Wood => {
            let wave = hills(q / (m[2] * 5.0).max(1e-3)) * m[1] * m[0] * 2.0;
            let r = (Vec2::new(q.x, q.z).length() + wave) / m[0].max(1e-3);
            let ring = (r.fract() * 1.15).min(1.0);
            let ring = if r.fract() > 0.87 { 1.0 - (r.fract() - 0.87) / 0.13 } else { ring };
            let g = m[4].max(1e-3);
            let grain = hills(Vec3::new(q.x / g, q.y / (g * 20.0), q.z / g)).abs();
            (ring * (1.0 - m[3] * grain)).clamp(0.0, 1.0)
        }
        Pat::Weave => {
            let s = q * 4.0;
            let (x, y) = (s.x.rem_euclid(1.0) - 0.5, s.y.rem_euclid(1.0) - 0.5);
            let odd = (s.x.floor() as i64 + s.y.floor() as i64) & 1 == 0;
            let w = m[0].max(1e-3) * 0.5;
            // The yarn on top bends down at its ends, below the crossing one.
            let hill = |across: f32, along: f32, top: bool| {
                let c = across.abs() / w;
                let round = 1.0 - m[1] * c * c;
                let bend = if top { (along * std::f32::consts::PI).cos() } else { 0.45 * (1.0 - (along * std::f32::consts::PI).cos()) };
                if c > 1.0 { 0.0 } else { (round * (0.35 + 0.65 * bend)).max(0.02) }
            };
            hill(x, y, odd).max(hill(y, x, !odd)).clamp(0.0, 1.0)
        }
        Pat::Ripples => {
            let n = m[0].round().clamp(1.0, 32.0) as i32;
            let sum: f32 = (0..n)
                .map(|i| {
                    let k = glam::IVec3::new(i, 0, 0);
                    let c = (Vec3::new(chance(k, 11), chance(k, 12), chance(k, 13)) - 0.5) * 2.0;
                    let c = if q.z == 0.0 { Vec3::new(c.x, c.y, 0.0) } else { c };
                    ((q.distance(c) / m[1].max(1e-3) - m[2]) * std::f32::consts::TAU).cos()
                })
                .sum();
            sum / n as f32 * 0.5 + 0.5
        }
    };
    curve(t.clamp(0.0, 1.0), p.bias, p.gain)
}
/// Pushes a value up or down, and towards or away from the middle.
pub fn curve(t: f32, bias: f32, gain: f32) -> f32 {
    let b = |t: f32, b: f32| t.powf(b.clamp(0.001, 0.999).ln() / 0.5f32.ln());
    let t = if bias != 0.5 { b(t, bias) } else { t };
    if gain == 0.5 {
        t
    } else if t < 0.5 {
        b(t * 2.0, 1.0 - gain) * 0.5
    } else {
        1.0 - b(2.0 - t * 2.0, 1.0 - gain) * 0.5
    }
}

// ---------------------------------------------------------------- recipes

#[derive(Clone, Debug)]
enum Src {
    Whole(Box<Surf>),
    Tex(Box<Tex>),
}
#[derive(Clone, Debug)]
enum Op {
    Put { src: Src, from: usize, len: usize, t: f32, blend: u8, masks: Vec<Tex> },
    Group { ops: Vec<Op>, t: f32, blend: u8, masks: Vec<Tex> },
}
impl Op {
    fn fixed(&self) -> bool {
        match self {
            Op::Put { src, masks, .. } => masks.is_empty() && matches!(src, Src::Whole(_)),
            Op::Group { ops, masks, .. } => masks.is_empty() && ops.iter().all(Op::fixed),
        }
    }
    fn masks(&mut self) -> &mut Vec<Tex> {
        match self {
            Op::Put { masks, .. } | Op::Group { masks, .. } => masks,
        }
    }
    fn each(&self, f: &mut dyn FnMut(&Tex, usize)) {
        match self {
            Op::Put { src, from, masks, .. } => {
                masks.iter().for_each(|m| f(m, *from));
                if let Src::Tex(t) = src {
                    f(t, *from);
                }
            }
            Op::Group { ops, masks, .. } => {
                masks.iter().for_each(|m| f(m, DC));
                ops.iter().for_each(|o| o.each(f));
            }
        }
    }
    fn run(&self, s: &mut Surf, at: &Spot, pics: &[Picture]) {
        let seen = |masks: &[Tex], s: &Surf| masks.iter().fold(1.0, |t, m| t * m.mask(at, pics, &s.0[DV..DV + 4]));
        match self {
            Op::Put { src, from, len, t, blend: b, masks } => {
                let mut t = t * seen(masks, s);
                if t <= 0.0 {
                    return;
                }
                match src {
                    Src::Whole(w) => {
                        for i in *from..from + len {
                            // Only colours and amounts take part in the blending.
                            let v = if i < IOR { blend(*b, s.0[i], w.0[i]) } else { w.0[i] };
                            s.0[i] += (v - s.0[i]) * t;
                        }
                    }
                    Src::Tex(x) => {
                        let (v, c, a) = x.at(at, pics, &s.0[DV..DV + 4]);
                        t *= a;
                        for i in 0..*len {
                            let l = if *len == 3 { c[i] } else { v };
                            let o = &mut s.0[from + i];
                            *o += (blend(*b, *o, l) - *o) * t;
                        }
                    }
                }
            }
            Op::Group { ops, t, blend: b, masks } => {
                let t = t * seen(masks, s);
                if t <= 0.0 {
                    return;
                }
                let mut k = s.clone();
                ops.iter().for_each(|o| o.run(&mut k, at, pics));
                for i in 0..N {
                    let v = if i < IOR { blend(*b, s.0[i], k.0[i]) } else { k.0[i] };
                    s.0[i] += (v - s.0[i]) * t;
                }
            }
        }
    }
}
/// The layers that count for one kind of polygon, in the order they are worked through.
#[derive(Clone, Debug, Default)]
pub struct Recipe {
    pub base: Surf,
    ops: Vec<Op>,
    /// Light passes through some of it by stencil or dissolve.
    pub holes: bool,
    pub bump: bool,
    pub normal: bool,
    /// Textures change the length, density, direction or course of hairs.
    pub fur: [bool; 4],
}
impl Recipe {
    pub fn fixed(&self) -> bool {
        self.ops.is_empty()
    }
    pub fn at(&self, s: &Spot, pics: &[Picture]) -> Surf {
        let mut o = self.base.clone();
        self.ops.iter().for_each(|p| p.run(&mut o, s, pics));
        o
    }
    /// The same laid over a plain colour.
    pub fn over(&self, c: Vec3, s: &Spot, pics: &[Picture]) -> Vec3 {
        let mut o = self.base.clone();
        o.put3(DC, c.to_array());
        self.ops.iter().for_each(|p| p.run(&mut o, s, pics));
        o.v3(DC)
    }
    /// How the 3D view can show it: see `View`.
    pub fn view(&self, pics: &[Picture]) -> View {
        let shown = |i: usize| i < DR || (LC..CO).contains(&i);
        let (mut any, mut flat) = (false, true);
        self.ops.iter().for_each(|o| {
            o.each(&mut |t, i| {
                if shown(i) {
                    any = true;
                    flat &= t.flat();
                }
            })
        });
        if !any {
            return View::Plain;
        }
        // One picture without anything special goes to the graphics card as it is.
        if self.ops.iter().filter(|o| { let mut n = false; o.each(&mut |_, i| n |= shown(i)); n }).count() == 1
            && let Some(Op::Put { src: Src::Tex(x), from: DC, t, blend: 0, masks, .. }) = self.ops.iter().find(|o| matches!(o, Op::Put { from: DC, .. }))
            && *t == 1.0
            && masks.is_empty()
            && !x.invert
            && x.place == Place::uv()
            && let Kind::Image { pic: Some(p), low, high, alpha } = x.kind
            && (low, high) == (0.0, 1.0)
            && alpha != 2
            && let Some(i) = pics.get(p)
            && (alpha == 1 || i.px.chunks_exact(4).all(|c| c[3] == 255))
        {
            return View::Picture(p);
        }
        if flat { View::Baked } else { View::Spots }
    }
}
pub enum View {
    /// One colour all over.
    Plain,
    /// One of the scene's pictures.
    Picture(usize),
    /// Follows the texture map alone, so it can be painted into a picture first.
    Baked,
    /// Differs from place to place.
    Spots,
}

/// Finds the recipe for polygons, making each only once.
pub struct Book<'a> {
    s: &'a Scene,
    pub recipes: Vec<Recipe>,
    found: HashMap<(u32, u16, u16, u32), u16>,
    furry: HashMap<(u32, u16, u16, u32), Option<u32>>,
    uses: (bool, bool, bool),
}
impl<'a> Book<'a> {
    pub fn new(s: &'a Scene) -> Book<'a> {
        let has = |f: fn(&By) -> bool| s.layers.iter().any(|l| matches!(&l.kind, Kind::Group { by, .. } if f(by)));
        let items = s.layers.iter().any(|l| matches!(l.kind, Kind::Group { item: Some(_), .. }));
        Book { s, recipes: vec![], found: HashMap::new(), furry: HashMap::new(), uses: (items, has(|b| matches!(b, By::Part(_))), has(|b| matches!(b, By::Set(_)))) }
    }
    fn key(&self, item: u32, q: &crate::mesh::Poly) -> (u32, u16, u16, u32) {
        // Selection sets are numbered per mesh, so they only match within one item.
        (if self.uses.0 || self.uses.2 { item } else { 0 }, q.mat, if self.uses.1 { q.part } else { 0 }, if self.uses.2 { q.tag } else { 0 })
    }
    /// The uppermost fur layer that reaches a polygon.
    pub fn fur(&mut self, item: u32, m: &Mesh, p: usize) -> Option<u32> {
        let key = self.key(item, &m.polys[p]);
        if let Some(r) = self.furry.get(&key) {
            return *r;
        }
        let r = fur_of(self.s, RENDER, &who(item, m, p), 0);
        self.furry.insert(key, r);
        r
    }
    pub fn find(&mut self, item: u32, m: &Mesh, p: usize) -> u16 {
        let key = self.key(item, &m.polys[p]);
        if let Some(r) = self.found.get(&key) {
            return *r;
        }
        let who = who(item, m, p);
        self.recipes.push(recipe(self.s, &who));
        self.found.insert(key, self.recipes.len() as u16 - 1);
        self.recipes.len() as u16 - 1
    }
}
struct Who<'a> {
    item: u32,
    mat: u16,
    part: u16,
    sets: Vec<&'a str>,
}
fn who(item: u32, m: &Mesh, p: usize) -> Who<'_> {
    let q = &m.polys[p];
    Who { item, mat: q.mat, part: q.part, sets: m.sets.iter().filter(|s| s.mode == 2 && q.tag >> s.bit & 1 == 1).map(|s| s.name.as_str()).collect() }
}
/// Does a group reach this polygon?
fn fits(s: &Scene, by: &By, item: &Option<u32>, who: &Who) -> bool {
    item.is_none_or(|i| s.is_under(who.item, i))
        && match by {
            By::All => true,
            By::Material(k) => *k == who.mat,
            By::Part(k) => *k == who.part,
            By::Set(n) => who.sets.contains(&n.as_str()),
        }
}
fn fur_of(s: &Scene, up: u32, who: &Who, deep: u32) -> Option<u32> {
    if deep > 32 {
        return None;
    }
    s.kids(up).rev().filter(|l| l.on).find_map(|l| match &l.kind {
        Kind::Fur(_) => Some(l.id),
        Kind::Group { by, item } if fits(s, by, item, who) != l.invert => fur_of(s, l.id, who, deep + 1),
        _ => None,
    })
}
fn recipe(s: &Scene, who: &Who) -> Recipe {
    let (ops, _) = level(s, RENDER, who, 0);
    finish(ops)
}
/// The layers on top of the surroundings' own colours.
pub fn sky(s: &Scene) -> Recipe {
    finish(level(s, ENV, &Who { item: 0, mat: 0, part: 0, sets: vec![] }, 0).0)
}
fn finish(ops: Vec<Op>) -> Recipe {
    let mut r = Recipe::default();
    // Plain groups need no copy of the surface.
    fn open(l: Vec<Op>, out: &mut Vec<Op>) {
        for o in l {
            match o {
                Op::Group { ops, t, blend: 0, masks } if t == 1.0 && masks.is_empty() => open(ops, out),
                o => out.push(o),
            }
        }
    }
    let mut l = vec![];
    open(ops, &mut l);
    let n = l.iter().position(|o| !o.fixed()).unwrap_or(l.len());
    let spot = Spot { world: Vec3::ZERO, local: Vec3::ZERO, n: Vec3::Y, up: 1.0, uv: Vec2::NAN, cos: 1.0, dist: 0.0 };
    l.drain(..n).for_each(|o| o.run(&mut r.base, &spot, &[]));
    let mut to = HashSet::new();
    l.iter().for_each(|o| o.each(&mut |_, i| {
        to.insert(i);
    }));
    // A masked group may bring any change along.
    let wild = l.iter().any(|o| matches!(o, Op::Group { .. }) || matches!(o, Op::Put { src: Src::Whole(_), .. }));
    r.holes = r.base.0[DI] > 0.0 || to.contains(&DI) || to.contains(&ST) || wild;
    r.bump = to.contains(&BU);
    r.normal = to.contains(&NO);
    // Materials and shaders never touch these, so only textures count, in groups too.
    r.fur = [FL, FD, FT, FV].map(|k| to.contains(&k));
    r.ops = l;
    r
}
/// One level of the tree: what to do, and what hides the whole level.
fn level(s: &Scene, up: u32, who: &Who, deep: u32) -> (Vec<Op>, Vec<Tex>) {
    let (mut ops, mut hide): (Vec<Op>, Vec<Tex>) = (vec![], vec![]);
    if deep > 32 {
        return (ops, hide);
    }
    // Whether the layer right below gave the last entry; a layer mask belongs to that one alone.
    let mut below = false;
    for l in s.kids(up) {
        let effect = EFFECTS.iter().find(|e| e.0 == l.effect).map(|e| (e.2, e.3));
        let mask = effect.is_some_and(|e| e.0 >= N) && !matches!(l.kind, Kind::Material { .. } | Kind::Shader(_) | Kind::Group { .. });
        if mask {
            if l.on {
                match effect {
                    Some((N, _)) => hide.push(Tex::new(l)),
                    _ if below => ops.last_mut().unwrap().masks().push(Tex::new(l)),
                    _ => {}
                }
            }
            continue;
        }
        below = false;
        if !l.on {
            continue;
        }
        let whole = |s: Surf, from: usize, len: usize| Op::Put { src: Src::Whole(Box::new(s)), from, len, t: l.opacity, blend: l.blend, masks: vec![] };
        match &l.kind {
            Kind::Group { by, item } => {
                if fits(s, by, item, who) == l.invert {
                    continue;
                }
                let (inner, masks) = level(s, l.id, who, deep + 1);
                ops.push(Op::Group { ops: inner, t: l.opacity, blend: l.blend, masks });
            }
            Kind::Material { of, own } => {
                let m = of.and_then(|k| s.materials.get(k as usize)).unwrap_or(own);
                let mut v = Surf::default();
                v.material(m);
                let (from, len) = effect.filter(|e| e.0 < N).unwrap_or((0, BU));
                ops.push(whole(v, from, len));
            }
            Kind::Shader(x) => {
                let mut v = Surf::default();
                v.shader(x);
                ops.push(Op::Put { src: Src::Whole(Box::new(v)), from: SH, len: FL - SH, t: l.opacity, blend: 0, masks: vec![] });
            }
            Kind::Output(_) | Kind::Env | Kind::Fur(_) => continue,
            _ => {
                let to = if l.effect == "envColor" { Some((DC, 3)) } else { effect };
                let Some((from, len)) = to.filter(|_| (up == ENV || s.layer_under(up, ENV)) == (l.effect == "envColor")) else { continue };
                ops.push(Op::Put { src: Src::Tex(Box::new(Tex::new(l))), from, len, t: l.opacity, blend: l.blend, masks: vec![] });
            }
        }
        below = true;
    }
    (ops, hide)
}
