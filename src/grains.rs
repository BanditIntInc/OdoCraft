//! Particles: emitters, forces, colliders and the simulation that moves them, the modifiers that
//! rearrange them, and replicators that show a mesh at every one.
//!
//! Names, starting values and the rules for emitting, forces and flocking were read out of the
//! original. The order of a step, bouncing and the terminator are estimates.
use crate::bvh::Bvh;
use crate::disp::Disp;
use crate::hair::{Saved, chance, color, load, part, saved};
use crate::mesh::*;
use crate::scene::*;
use crate::shade::hills;
use crate::tools::*;
use glam::{IVec3, Mat3, Mat4, Quat, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

macro_rules! sorts {
    ($($id:ident $label:literal $word:literal,)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
        pub enum Sort { $($id,)* }
        impl Sort {
            pub const ALL: &'static [Sort] = &[$(Sort::$id,)*];
            pub fn label(self) -> &'static str { match self { $(Sort::$id => $label,)* } }
            /// What files of the original call it.
            pub fn word(self) -> &'static str { match self { $(Sort::$id => $word,)* } }
        }
    };
}
sorts! {
    Sim "Particle Simulation" "particleSim",
    Radial "Radial Emitter" "radialEmitter", Surface "Surface Emitter" "surfEmitter", Line "Curve Emitter" "curveEmitter", Source "Source Emitter" "sourceEmitter",
    Flock "Particle Flocking" "flockingOp", Collider "Dynamic Collider" "dynamicCollider", Killer "Terminator" "terminator", Cloud "Particle Cloud" "particleCloud",
    Wind "Wind Force" "force.wind", Linear "Linear Force" "force.linear", Pull "Radial Force" "force.radial", Drag "Drag Force" "force.drag",
    Turbulence "Turbulence Force" "force.turbulence", Vortex "Vortex Force" "force.vortex", Path "Curve Force" "force.curve", Newton "Newton Force" "force.newton",
    Generator "Particle Generator" "pMod.generator", Basic "Particle Modifier" "pMod.basic", Random "Particle Random Modifier" "pMod.random", Step "Particle Step Modifier" "pMod.step",
    Sieve "Particle Sieve Modifier" "pMod.sieve", Expression "Particle Expression Modifier" "pMod.expression", LookAt "Particle Look At Modifier" "pMod.lookat", Snap "Particle Snap Modifier" "pMod.snap",
}
impl Sort {
    pub fn emits(self) -> bool {
        matches!(self, Sort::Radial | Sort::Surface | Sort::Line | Sort::Source)
    }
    pub fn pushes(self) -> bool {
        (Sort::Wind as usize..=Sort::Newton as usize).contains(&(self as usize))
    }
    pub fn changes(self) -> bool {
        self as usize >= Sort::Basic as usize
    }
    /// Can a replicator or a modifier take its places from it?
    pub fn gives(self) -> bool {
        matches!(self, Sort::Sim | Sort::Cloud) || self as usize >= Sort::Generator as usize
    }
    /// It needs a mesh to work with.
    pub fn on_mesh(self) -> bool {
        matches!(self, Sort::Surface | Sort::Line | Sort::Collider | Sort::Cloud | Sort::Path | Sort::Snap)
    }
}

/// One of the items that particles are made with.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(from = "GrainFile", into = "GrainFile")]
pub struct Grain {
    pub sort: Sort,
    pub p: Params,
    /// The mesh it works on, or where a modifier and a source emitter get their particles.
    pub of: Option<u32>,
    /// Works in this simulation only; none is every one.
    pub sim: Option<u32>,
    /// A formula, or the name of a map.
    pub text: String,
}
#[derive(Serialize, Deserialize)]
struct GrainFile {
    sort: Sort,
    #[serde(default)]
    set: Saved,
    #[serde(default)]
    of: Option<u32>,
    #[serde(default)]
    sim: Option<u32>,
    #[serde(default)]
    text: String,
}
impl From<GrainFile> for Grain {
    fn from(f: GrainFile) -> Grain {
        let mut g = Grain { of: f.of, sim: f.sim, text: f.text, ..Grain::new(f.sort) };
        load(&mut g.p, &f.set);
        g
    }
}
impl From<Grain> for GrainFile {
    fn from(g: Grain) -> GrainFile {
        GrainFile { sort: g.sort, set: saved(&g.p), of: g.of, sim: g.sim, text: g.text }
    }
}
/// How a replicator lays its copies on particles.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Feed {
    pub from: u32,
    pub seed: u32,
    pub offset: Vec3,
    /// Degrees.
    pub twist: Vec3,
    pub scale: Vec3,
    pub uniform: bool,
    pub density: f32,
    pub base: f32,
    /// The copies look the way their particle flies.
    pub fly: bool,
}
impl Default for Feed {
    fn default() -> Feed {
        Feed { from: 0, seed: 401, offset: Vec3::ZERO, twist: Vec3::ZERO, scale: Vec3::ZERO, uniform: true, density: 1.0, base: 1.0, fly: false }
    }
}

const XP: [&str; 3] = ["pPos.X", "pPos.Y", "pPos.Z"];
const XR: [&str; 3] = ["pRot.X", "pRot.Y", "pRot.Z"];
const XS: [&str; 3] = ["pScl.X", "pScl.Y", "pScl.Z"];
pub const FEATURES: &[&str] = &["Particle ID", "Random", "Position X", "Position Y", "Position Z", "Age", "Speed", "Scale"];
pub const CONDITIONS: &[&str] = &["Less Than", "Greater Than", "Equal", "Inside Range", "Outside Range", "Every Nth"];

fn three(k: [&'static str; 3], l: &'static str, v: f32, unit: Unit) -> Vec<Attr> {
    (0..3).map(|i| Attr { unit, ..dist(k[i], if i == 0 { l } else { "" }, v) }).collect()
}
fn places(p: f32, r: f32, s: f32) -> Vec<Attr> {
    [three(XP, "Position", p, Unit::Dist), three(XR, "Rotation", r, Unit::Angle), three(XS, "Scale", s, Unit::Pct)].concat()
}
impl Grain {
    pub fn new(sort: Sort) -> Grain {
        use Sort::*;
        let on = |k: &'static str| yes(k, "Enable", true);
        let apply = || Attr { min: 0.0, max: 1.0, ..pct("apply", "Apply", 1.0) };
        let whole = |k: &'static str, l: &'static str, v: i32| int(k, l, v, 0, 1_000_000);
        let rate = |v: f32| num("rate", "Emission Rate", v, 0.0, 1e6);
        let angle = |k: &'static str, l: &'static str, v: f32, max: f32| Attr { min: -max, max, ..ang(k, l, v) };
        let speed = |v: f32, s: f32| [dist("velocity", "Initial Velocity", v), dist("velocitySpread", "Velocity Spread", s)];
        let inherit = || yes("velocityInherit", "Inherit Velocity", true);
        let mut v: Vec<Attr> = match sort {
            Sim => {
                let mut v = vec![
                    on("enable"),
                    int("samples", "Steps", 1, 1, 64),
                    yes("ageKill", "Cull By Age", false),
                    num("ageMax", "Maximum Age", 2.5, 0.0, 1e6),
                    num("ageExtend", "Extended Age", 0.0, 0.0, 1e6),
                    yes("gravEnable", "Use Gravity", false),
                    pick("gravAxis", "Gravity Axis", 1, AXES),
                    dist("gravity", "Acceleration", -9.8),
                    yes("dragEnable", "Use Drag", false),
                    part("drag", "Drag", 0.0, 1000.0),
                ];
                v.extend(color(["color.R", "color.G", "color.B"], "GL Color", [1.0; 3]));
                v
            }
            Radial => {
                let mut v = vec![
                    on("pfiltEnable"),
                    pick("type", "Emission Type", 0, &["Random", "Uniform"]),
                    whole("seed", "Random Seed", 2257),
                    rate(30.0),
                    angle("angle", "Cone Angle", 180.0, 180.0),
                    angle("angleSpread", "Angle Spread", 0.0, 180.0),
                ];
                v.extend(speed(0.75, 0.5));
                v.extend([inherit(), dist("radius", "Start Radius", 0.0), dist("radiusSpread", "Radius Spread", 0.0)]);
                v
            }
            Line => {
                let mut v = vec![on("pfiltEnable"), whole("seed", "Random Seed", 774), rate(300.0), yes("useAll", "Use All Curves", true), whole("curveIndex", "Curve Index", 0), dmin("radius0", "Inner Radius", 0.0, 0.0), dmin("radius1", "Outer Radius", 0.0, 0.0)];
                v.extend(speed(0.5, 0.25));
                v.push(inherit());
                v
            }
            Surface => {
                let mut v = vec![on("pfiltEnable"), whole("seed", "Random Seed", 774), rate(300.0)];
                v.extend(speed(0.5, 0.25));
                v.extend([inherit(), dist("offset0", "Minimum Offset", 0.0), dist("offset1", "Maximum Offset", 0.0)]);
                v
            }
            Source => {
                let mut v = vec![on("pfiltEnable"), whole("seed", "Random Seed", 774), pick("mode", "Emit Mode", 0, &["Fixed Total Rate", "Per-Particle Rate", "Pulse", "Fixed Average Rate"]), yes("pulse", "Pulse", false), rate(300.0)];
                v.extend(speed(0.5, 0.25));
                v
            }
            Flock => vec![
                on("pfiltEnable"),
                part("strength", "Strength", 1.0, 1000.0),
                int("neighbors", "Neighbors", 5, 1, 64),
                dmin("minRadius", "Minimum Distance", 0.1, 0.0),
                dmin("maxRadius", "Maximum Distance", 1.0, 1e-4),
                num("cohesion", "Cohesion", 1.0, -1e4, 1e4),
                num("alignment", "Alignment", 1.0, -1e4, 1e4),
                num("separation", "Separation", 1.0, -1e4, 1e4),
            ],
            Collider => vec![on("enable"), part("bounce", "Bounce", 0.3, 1.0), part("friction", "Friction", 0.2, 1.0), yes("stick", "Hold Particles", false)],
            Killer => vec![on("enable"), pick("shape", "Shape", 0, &["Sphere", "Box"]), dmin("radius", "Radius", 1.0, 0.0), yes("outside", "Outside", false)],
            Cloud => vec![on("enable")],
            k if k.pushes() => {
                let mut v = vec![on("enable"), pct("strength", "Strength", 1.0), yes("invert", "Invert", false)];
                match k {
                    Wind => v.extend([dist("velocity", "Velocity", 1.0), part("speed", "Speed", 0.5, 1000.0)]),
                    Turbulence => v.extend([int("octaves", "Octaves", 2, 1, 8), whole("seed", "Seed", 42), dmin("size", "Size", 1.0, 1e-4)]),
                    Vortex => v.push(Attr { min: -1.0, max: 1.0, ..pct("inward", "Inward", 0.0) }),
                    Path => v.extend([pct("along", "Along", 1.0), dmin("radius", "Radius", 1.0, 1e-4), dmin("maxRadius", "Max Radius", 2.0, 1e-4)]),
                    Newton => v.extend([num("gravConst", "Gravitational Constant", 10.0, -1e9, 1e9), dmin("gravRadius", "Gravitational Radius", 1.0, 1e-4)]),
                    _ => {}
                }
                v.extend([
                    pick("fall", "Falloff", 0, &["None", "Radial", "Linear"]),
                    dmin("range", "Range", 1.0, 1e-4),
                    part("core", "Solid Core", 0.0, 1.0),
                    pick("decayMode", "Decay Shape", 0, &["Linear", "Smooth", "Gaussian", "Inverse Power"]),
                ]);
                v
            }
            Generator => {
                let mut v = vec![pick("type", "Type", 0, &["Array", "Radial", "Linear"]), yes("centerOnOrigin", "Center", true), int("count", "Count", 4, 1, 100_000)];
                v.extend(["count.X", "count.Y", "count.Z"].map(|k| int(k, if k == "count.X" { "Count" } else { "" }, 4, 1, 1000)));
                v.push(whole("startAt", "Start At", 0));
                v.extend(three(["len.X", "len.Y", "len.Z"], "Length", 1.0, Unit::Dist));
                v.extend([yes("align", "Align", true), dist("radius", "Radius", 1.0), angle("startAngle", "Start Angle", 0.0, 36000.0), angle("endAngle", "End Angle", 360.0, 36000.0), dist("offset", "Offset", 0.0)]);
                v.extend(places(0.0, 0.0, 1.0));
                v.extend(three(["stepRot.X", "stepRot.Y", "stepRot.Z"], "Step Rotation", 0.0, Unit::Angle));
                v
            }
            Basic | Step => {
                let mut v = vec![apply()];
                v.extend(places(0.0, 0.0, 1.0));
                v
            }
            Random => {
                let mut v = vec![apply(), num("rangeMin", "Min Range", -1.0, -1e6, 1e6), num("rangeMax", "Max Range", 1.0, -1e6, 1e6), whole("seed", "Seed", 2113), yes("pID", "Particle ID", false)];
                v.extend(places(0.0, 0.0, 0.0));
                v.iter_mut().filter(|a| XP.contains(&a.key)).for_each(|a| a.val = Val::F(0.5));
                v.push(yes("sclUniform", "Scale Uniform", false));
                v
            }
            Expression => {
                let mut v = vec![apply(), num("rangeMin", "Min Range", -1.0, -1e6, 1e6), num("rangeMax", "Max Range", 1.0, -1e6, 1e6)];
                v.extend([("inA", "Input A"), ("inB", "Input B"), ("inC", "Input C"), ("inD", "Input D")].map(|(k, l)| num(k, l, 1.0, -1e6, 1e6)));
                v.extend(places(0.0, 0.0, 0.0));
                v
            }
            Sieve => vec![pick("feature", "If", 0, FEATURES), pick("condition", "Condition", 0, CONDITIONS), num("val", "Value", 10.0, -1e6, 1e6), num("rangeMin", "Min Range", 0.0, -1e6, 1e6), num("rangeMax", "Max Range", 1.0, -1e6, 1e6)],
            LookAt => {
                let mut v = vec![apply(), pick("target", "Target", 0, &["This Locator", "Next Particle", "Previous Particle", "Camera", "Direction"]), yes("planar", "Planar", false)];
                v.extend([("dirVector.X", 0.0), ("dirVector.Y", 1.0), ("dirVector.Z", 0.0)].map(|(k, d)| num(k, if k.ends_with('X') { "Direction" } else { "" }, d, -1e3, 1e3)));
                v.push(dist("push", "Push", 0.0));
                v
            }
            _ => vec![dmin("distance", "Max Distance", 1.0, 0.0), pick("snap", "Snap Type", 0, &["Ray Down", "Ray Up", "Bi-Directional Ray", "Closest"]), yes("align", "Align", false)],
        };
        // A few forces have names of their own for the same thing.
        if sort == Turbulence {
            v.iter_mut().filter(|a| a.key == "size").for_each(|a| a.label = "Noise Size");
        }
        Grain { sort, p: Params(v), of: None, sim: None, text: if sort == Expression { "A * sin(i * B)".into() } else { String::new() } }
    }
    pub fn on(&self) -> bool {
        !self.p.has("enable") && !self.p.has("pfiltEnable") || self.p.b("enable") || self.p.b("pfiltEnable")
    }
}

/// One particle as others see it, in the space of the scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    pub at: Vec3,
    pub vel: Vec3,
    pub turn: Quat,
    pub size: Vec3,
    pub id: u32,
    /// Seconds.
    pub age: f32,
    pub fade: f32,
}
impl Default for Dot {
    fn default() -> Dot {
        Dot { at: Vec3::ZERO, vel: Vec3::ZERO, turn: Quat::IDENTITY, size: Vec3::ONE, id: 0, age: 0.0, fade: 0.0 }
    }
}
type Dots = Arc<Vec<Dot>>;
/// Where all particles are right now. Worked out again only when something changed.
#[derive(Clone, Default, Debug)]
pub struct Dust {
    key: u64,
    map: HashMap<u32, Dots>,
}
impl Dust {
    pub fn of(&self, id: u32) -> Option<&Dots> {
        self.map.get(&id)
    }
}
/// Most particles of one simulation.
pub const MOST: usize = 100_000;

// ---------------------------------------------------------------- emitting

/// The random numbers of the original: every one follows from the one before.
#[derive(Clone)]
struct Lot(u64);
impl Lot {
    fn new(seed: u32) -> Lot {
        let mut l = Lot((seed as u64 + 1) % 2_147_483_647);
        l.f();
        l
    }
    fn f(&mut self) -> f32 {
        self.0 = (self.0 * 16807 % 2_147_483_647).max(1);
        (self.0 as f64 / 2_147_483_647.0) as f32
    }
    /// `base`, up to `spread` more or less.
    fn about(&mut self, base: f32, spread: f32) -> f32 {
        base + (2.0 * self.f() - 1.0) * spread
    }
    /// How many things happen when `mean` happen on average.
    fn count(&mut self, mean: f32) -> usize {
        if mean > 40.0 {
            // So many that the bell curve is as good.
            let (a, b) = (self.f().max(1e-9), self.f());
            return (mean + mean.sqrt() * (-2.0 * a.ln()).sqrt() * (TAU * b).cos()).round().max(0.0) as usize;
        }
        let (end, mut p, mut n) = ((-mean).exp(), self.f(), 0);
        while p > end && n < 1000 {
            p *= self.f();
            n += 1;
        }
        n
    }
    /// A direction within a cone around up.
    fn cone(&mut self, angle: f32) -> Vec3 {
        let a = angle.abs().min(PI);
        let w = if a >= PI * 0.5 { 1.0 } else { a.sin().max(1e-4) };
        for _ in 0..4000 {
            let v = Vec3::new((2.0 * self.f() - 1.0) * w, if a >= PI * 0.5 { 2.0 * self.f() - 1.0 } else { a.cos() + (1.0 - a.cos()) * self.f() }, (2.0 * self.f() - 1.0) * w);
            let l = v.length();
            if l <= 1.0 && l > 1e-4 && v.y / l >= a.cos() - 1e-5 {
                return v / l;
            }
        }
        Vec3::Y
    }
}

#[derive(Clone)]
struct Mote {
    at: Vec3,
    vel: Vec3,
    age: f32,
    id: u32,
    by: u32,
}
/// A mesh prepared for emitting from it or bouncing off it, in its own space.
struct Body {
    d: Disp,
    sum: Vec<f32>,
    lines: Vec<Vec<Vec3>>,
}
impl Body {
    fn new(m: &Mesh, level: u32) -> Body {
        let d = Disp::build(m, level.min(3), &vec![40.0; m.polys.iter().map(|p| p.mat as usize + 1).max().unwrap_or(1)]);
        let mut all = 0.0;
        let sum = d
            .tris
            .iter()
            .map(|t| {
                let q = t.map(|v| d.pos[v as usize]);
                all += (q[1] - q[0]).cross(q[2] - q[0]).length() * 0.5;
                all
            })
            .collect();
        let lines = m.curves.iter().map(|c| crate::curve::even(&crate::curve::sample(m, c, 12), 64)).collect();
        Body { d, sum, lines }
    }
    fn spot(&self, r: &mut Lot) -> Option<(Vec3, Vec3)> {
        let all = *self.sum.last()?;
        let x = r.f() * all;
        let t = self.sum.partition_point(|s| *s < x).min(self.sum.len() - 1);
        let (mut a, mut b) = (r.f(), r.f());
        if a + b > 1.0 {
            (a, b) = (1.0 - a, 1.0 - b);
        }
        let (q, n) = (self.d.tris[t].map(|v| self.d.pos[v as usize]), self.d.nrm[t]);
        Some((q[0] * (1.0 - a - b) + q[1] * a + q[2] * b, (n[0] * (1.0 - a - b) + n[1] * a + n[2] * b).normalize_or(Vec3::Y)))
    }
}

// ---------------------------------------------------------------- forces

/// A force made ready: its settings read once.
struct Push {
    sort: Sort,
    k: f32,
    a: f32,
    b: f32,
    n: i32,
    seed: f32,
    fall: (usize, f32, f32, usize),
    of: Option<u32>,
}
impl Push {
    fn new(g: &Grain) -> Push {
        let p = &g.p;
        let (a, b) = match g.sort {
            Sort::Wind => (p.f("velocity"), p.f("speed")),
            Sort::Turbulence => (p.f("size"), 0.0),
            Sort::Vortex => (p.f("inward"), 0.0),
            Sort::Path => (p.f("along"), p.f("maxRadius").max(p.f("radius"))),
            Sort::Newton => (p.f("gravConst"), p.f("gravRadius")),
            _ => (0.0, 0.0),
        };
        Push { sort: g.sort, k: p.f("strength") * if p.b("invert") { -1.0 } else { 1.0 }, a, b, n: p.i("octaves"), seed: p.i("seed") as f32, fall: (p.u("fall"), p.f("range"), p.f("core"), p.u("decayMode")), of: g.of }
    }
    /// How much of the force is left at a point, in the space of its item.
    fn share(&self, q: Vec3) -> f32 {
        let (kind, range, core, shape) = self.fall;
        let t = match kind {
            0 => return 1.0,
            1 => q.length() / range,
            _ => q.y / range,
        };
        let t = ((t.max(0.0) - core) / (1.0 - core).max(1e-4)).max(0.0);
        match shape {
            1 => { let u = (1.0 - t).clamp(0.0, 1.0); u * u * (3.0 - 2.0 * u) }
            2 => (-t * t * 4.0).exp(),
            3 => 1.0 / (1.0 + t * 3.0).powi(2),
            _ => (1.0 - t).clamp(0.0, 1.0),
        }
    }
    fn at(&self, w: &Mat4, back: &Mat4, lines: Option<&Body>, p: Vec3, v: Vec3) -> Vec3 {
        let q = back.transform_point3(p);
        let out = |d: Vec3| w.transform_vector3(d).normalize_or_zero();
        let c = w.w_axis.truncate();
        let f = match self.sort {
            // It pushes along its way until the particle is as fast as the wind.
            Sort::Wind => { let d = out(Vec3::Y); d * (self.a - v.dot(d)) * self.b }
            Sort::Linear => out(Vec3::Y),
            Sort::Pull => (c - p).normalize_or_zero(),
            Sort::Drag => -v,
            Sort::Turbulence => {
                let (mut s, mut a, mut f) = (Vec3::ZERO, 1.0, 1.0 / self.a.max(1e-4));
                for o in 0..self.n.max(1) {
                    let u = q * f + Vec3::splat(self.seed * 1.37 + o as f32 * 19.1);
                    s += Vec3::new(hills(u), hills(u + Vec3::new(31.4, 0.0, 7.7)), hills(u + Vec3::new(0.0, 53.2, 91.3))) * a;
                    a *= 0.5;
                    f *= 2.0;
                }
                w.transform_vector3(s)
            }
            Sort::Vortex => {
                let flat = Vec3::new(q.x, 0.0, q.z);
                out(Vec3::Y.cross(flat)) * (1.0 - self.a.abs()) - out(flat) * self.a
            }
            Sort::Path => {
                let mut best: Option<(f32, Vec3, Vec3)> = None;
                for l in lines.map(|b| &b.lines[..]).unwrap_or_default() {
                    for s in l.windows(2) {
                        let (a, b) = (w.transform_point3(s[0]), w.transform_point3(s[1]));
                        let d = b - a;
                        let n = a + d * ((p - a).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
                        let r = n.distance(p);
                        if best.is_none_or(|b| r < b.0) {
                            best = Some((r, n, d.normalize_or_zero()));
                        }
                    }
                }
                // Along the curve near it, back to the curve farther out.
                let Some((r, n, d)) = best.filter(|b| b.0 < self.b) else { return Vec3::ZERO };
                let t = r / self.b.max(1e-6);
                (d * self.a - v * 0.5) * (1.0 - t) + (n - p).normalize_or_zero() * t
            }
            _ => { let d = c - p; d.normalize_or_zero() * self.a / d.length().max(self.b).powi(2) }
        };
        f * self.k * self.share(q)
    }
}

// ---------------------------------------------------------------- the simulation

/// A simulation as far as it has been worked out, one list for every frame.
struct Run {
    of: u32,
    key: u64,
    /// Empty where a frame had to make room; it is worked out again when somebody asks for it.
    frames: Vec<Option<Arc<Vec<Mote>>>>,
    /// Particles in all kept frames, and the first frame that was not given up yet.
    held: usize,
    gone: usize,
    lots: HashMap<u32, (Lot, f32)>,
    next: u32,
    bodies: HashMap<u32, Arc<Body>>,
    stage: Scene,
}
/// Most particles kept for looking back, in all frames of all simulations together: about 300 MB.
const ROOM: usize = 8_000_000;
/// Gives up what is oldest until the rest fits: other simulations first, then early frames of this one. Returns where it is now.
fn slim(runs: &mut Vec<Run>, mut k: usize, room: usize) -> usize {
    while runs.len() > 1 && runs.iter().map(|r| r.held).sum::<usize>() > room {
        let old = usize::from(k == 0);
        runs.remove(old);
        k -= usize::from(old < k);
    }
    let r = &mut runs[k];
    // The last frame stays, the next one grows from it.
    while r.held > room && r.gone + 1 < r.frames.len() {
        r.held -= r.frames[r.gone].take().map_or(0, |f| f.len());
        r.gone += 1;
    }
    k
}
/// The last few simulations are kept, so that playing and looking back cost nothing.
static RUNS: Mutex<Vec<Run>> = Mutex::new(vec![]);

fn works(g: &Grain, sim: u32) -> bool {
    g.on() && g.sim.is_none_or(|s| s == sim)
}
impl Run {
    /// Back to the first frame.
    fn again(&mut self) {
        (self.frames, self.held, self.gone, self.next) = (vec![Some(Arc::new(vec![]))], 0, 0, 0);
        self.lots.clear();
    }
    fn body(&mut self, id: u32, pose: &Scene) -> Option<Arc<Body>> {
        let i = pose.get(id)?;
        // A mesh that bends is a new one every frame.
        if !i.skin.is_empty()
            && let Some(m) = pose.bent(id)
        {
            return Some(Arc::new(Body::new(&m, i.level)));
        }
        if let Some(b) = self.bodies.get(&id) {
            return Some(b.clone());
        }
        let (m, level) = pose.shape(id)?;
        let b = Arc::new(Body::new(&m, level));
        self.bodies.insert(id, b.clone());
        Some(b)
    }
    /// Works out the next frame from the last one.
    fn step(&mut self, sim: u32) {
        let t = self.stage.time;
        let n = self.frames.len();
        let mut old = self.stage.clone();
        old.pose(t.start + n as f32 - 1.0);
        let mut new = self.stage.clone();
        new.pose(t.start + n as f32);
        let Some(What::Grains(me)) = new.get(sim).map(|i| i.what.clone()) else { return };
        let p = &me.p;
        let steps = p.u("samples").max(1);
        let frame = 1.0 / t.fps.max(1e-3);
        let dt = frame / steps as f32;
        let items: Vec<(u32, Grain)> = new.items.iter().filter(|i| new.shown(i.id)).filter_map(|i| if let What::Grains(g) = &i.what { works(g, sim).then(|| (i.id, (**g).clone())) } else { None }).collect();
        let worlds: HashMap<u32, (Mat4, Mat4)> = new.items.iter().map(|i| (i.id, (old.world(i.id), new.world(i.id)))).collect();
        let bodies: HashMap<u32, Arc<Body>> = items.iter().filter_map(|(_, g)| g.of).filter_map(|o| Some((o, self.body(o, &new)?))).collect();
        let mix = |a: &Mat4, b: &Mat4, t: f32| Mat4::from_cols(a.x_axis.lerp(b.x_axis, t), a.y_axis.lerp(b.y_axis, t), a.z_axis.lerp(b.z_axis, t), a.w_axis.lerp(b.w_axis, t));
        let mut l: Vec<Mote> = self.frames.last().unwrap().as_ref().map(|f| f.to_vec()).unwrap_or_default();
        let mut g0 = Vec3::ZERO;
        if p.b("gravEnable") {
            g0[p.u("gravAxis").min(2)] = p.f("gravity");
        }
        let drag = if p.b("dragEnable") { p.f("drag") } else { 0.0 };
        let old_age = if p.b("ageKill") { p.f("ageMax") + p.f("ageExtend") } else { f32::MAX };
        for s in 0..steps {
            let (t0, t1) = (s as f32 / steps as f32, (s + 1) as f32 / steps as f32);
            // ---- new ones
            for (id, g) in items.iter().filter(|(_, g)| g.sort.emits()) {
                let (w0, w1) = worlds[id];
                // A surface or a curve moves with its own mesh, not with the emitter.
                let (w0, w1) = g.of.filter(|_| g.sort != Sort::Source).and_then(|o| worlds.get(&o).copied()).unwrap_or((w0, w1));
                let born = self.emit(*id, g, (mix(&w0, &w1, t0), mix(&w0, &w1, t1)), dt, &l, bodies.get(&g.of.unwrap_or(0)).cloned(), &new);
                let room = MOST.saturating_sub(l.len());
                l.extend(born.into_iter().take(room));
            }
            // ---- forces
            let forces: Vec<(Push, Mat4, Mat4)> = items.iter().filter(|(_, g)| g.sort.pushes()).map(|(id, g)| { let (a, b) = worlds[id]; let w = mix(&a, &b, t1); let w = g.of.and_then(|o| worlds.get(&o)).filter(|_| g.sort == Sort::Path).map_or(w, |(a, b)| mix(a, b, t1)); (Push::new(g), w, w.inverse()) }).collect();
            let flocks: Vec<&Grain> = items.iter().filter(|(_, g)| g.sort == Sort::Flock).map(|(_, g)| g).collect();
            let herd = flock(&l, &flocks);
            l.par_iter_mut().enumerate().for_each(|(k, m)| {
                // Those born in this step have gone only part of the way.
                let dt = if m.age < 0.0 { -m.age } else { dt };
                let mut f = g0 - m.vel * drag;
                for (q, w, b) in &forces {
                    f += q.at(w, b, q.of.and_then(|o| bodies.get(&o)).map(|b| &**b), m.at, m.vel);
                }
                if let Some(h) = herd.get(k) {
                    f += *h;
                }
                let v = m.vel + f * dt;
                if v.is_finite() {
                    m.vel = v;
                }
            });
            // ---- moving, and bouncing off meshes
            let walls: Vec<(&Grain, &Arc<Body>, Mat4, Mat4)> = items
                .iter()
                .filter(|(_, g)| g.sort == Sort::Collider)
                .filter_map(|(_, g)| { let o = g.of?; let (a, b) = worlds.get(&o)?; Some((g, bodies.get(&o)?, mix(a, b, t0), mix(a, b, t1))) })
                .collect();
            walls.iter().for_each(|w| _ = w.1.d.bvh());
            l.par_iter_mut().for_each(|m| {
                let h = if m.age < 0.0 { -m.age } else { dt };
                let mut to = m.at + m.vel * h;
                for (g, b, w0, w1) in &walls {
                    bounce(m, &mut to, h, g, &b.d, w0, w1);
                }
                m.at = to;
                m.age = if m.age < 0.0 { h } else { m.age + dt };
            });
            // ---- the end
            let kill: Vec<(&Grain, Mat4)> = items.iter().filter(|(_, g)| g.sort == Sort::Killer).map(|(id, g)| (g, mix(&worlds[id].0, &worlds[id].1, t1).inverse())).collect();
            l.retain(|m| {
                m.age <= old_age
                    && m.at.is_finite()
                    && !kill.iter().any(|(g, b)| {
                        let q = b.transform_point3(m.at);
                        let r = g.p.f("radius");
                        (if g.p.u("shape") == 0 { q.length() < r } else { q.abs().max_element() < r }) != g.p.b("outside")
                    })
            });
        }
        l.shrink_to_fit();
        self.held += l.len();
        self.frames.push(Some(Arc::new(l)));
    }
    #[allow(clippy::too_many_arguments)]
    fn emit(&mut self, id: u32, g: &Grain, w: (Mat4, Mat4), dt: f32, now: &[Mote], body: Option<Arc<Body>>, pose: &Scene) -> Vec<Mote> {
        let p = &g.p;
        let (mut r, mut left) = self.lots.get(&id).cloned().unwrap_or_else(|| (Lot::new(p.i("seed") as u32), 0.0));
        let rate = p.f("rate");
        // A source emitter sits on particles, or on the points of another item.
        let hosts: Vec<(Vec3, Vec3)> = if g.sort == Sort::Source {
            match g.of.and_then(|o| pose.get(o)).map(|i| &i.what) {
                Some(What::Mesh(m)) => { let w = pose.world(g.of.unwrap()); m.pos.iter().map(|q| (w.transform_point3(*q), Vec3::ZERO)).collect() }
                _ => now.iter().filter(|m| m.by != id).map(|m| (m.at, m.vel)).collect(),
            }
        } else {
            vec![]
        };
        let mode = p.u("mode");
        let even = g.sort == Sort::Radial && p.u("type") == 1 || g.sort == Sort::Source && mode == 3;
        let n = if g.sort == Sort::Source && hosts.is_empty() {
            0
        } else if g.sort == Sort::Source && mode == 2 {
            // One from every particle at the moment the pulse is switched on.
            let was = left;
            left = p.b("pulse") as u8 as f32;
            if was < 0.5 && left > 0.5 { hosts.len() } else { 0 }
        } else if even {
            left += rate * dt;
            let n = left.floor();
            left -= n;
            n as usize
        } else {
            r.count(rate * dt * if mode == 1 && g.sort == Sort::Source { hosts.len() as f32 } else { 1.0 })
        };
        let move_ = (w.1.w_axis - w.0.w_axis).truncate() / dt.max(1e-9);
        let mut out = vec![];
        for k in 0..n.min(MOST) {
            let u = if even { (k as f32 + 1.0) / n as f32 } else { r.f() };
            let at = Mat4::from_cols(w.0.x_axis.lerp(w.1.x_axis, u), w.0.y_axis.lerp(w.1.y_axis, u), w.0.z_axis.lerp(w.1.z_axis, u), w.0.w_axis.lerp(w.1.w_axis, u));
            let (spread, base) = (p.f("velocitySpread"), p.f("velocity"));
            let (q, d, own) = match g.sort {
                Sort::Radial => {
                    let a = r.about(p.f("angle"), p.f("angleSpread")).to_radians();
                    let d = r.cone(a);
                    let far = r.about(p.f("radius"), p.f("radiusSpread"));
                    (at.transform_point3(d * far), at.transform_vector3(d).normalize_or_zero(), move_)
                }
                Sort::Surface => {
                    let Some((q, n)) = body.as_ref().and_then(|b| b.spot(&mut r)) else { break };
                    let n = (Mat3::from_mat4(at).inverse().transpose() * n).normalize_or(Vec3::Y);
                    let (a, b) = (p.f("offset0"), p.f("offset1"));
                    (at.transform_point3(q) + n * (a + (b - a) * r.f()), n, (w.1.transform_point3(q) - w.0.transform_point3(q)) / dt.max(1e-9))
                }
                Sort::Line => {
                    let Some(b) = body.as_ref().filter(|b| !b.lines.is_empty()) else { break };
                    let l = if p.b("useAll") { &b.lines[((r.f() * b.lines.len() as f32) as usize).min(b.lines.len() - 1)] } else { &b.lines[p.u("curveIndex").min(b.lines.len() - 1)] };
                    let (q, d) = crate::curve::at(l, r.f());
                    let (x, y) = d.any_orthonormal_pair();
                    let a = r.f() * TAU;
                    let o = x * a.cos() + y * a.sin();
                    let (i, e) = (p.f("radius0"), p.f("radius1"));
                    let o2 = at.transform_vector3(o).normalize_or_zero();
                    (at.transform_point3(q) + o2 * (i + (e - i) * r.f().sqrt()), o2, (w.1.transform_point3(q) - w.0.transform_point3(q)) / dt.max(1e-9))
                }
                _ => {
                    let h = hosts[if mode == 2 { k.min(hosts.len() - 1) } else { ((r.f() * hosts.len() as f32) as usize).min(hosts.len() - 1) }];
                    (h.0 - h.1 * dt * (1.0 - u), r.cone(PI), Vec3::ZERO)
                }
            };
            let vel = d * r.about(base, spread) + if p.b("velocityInherit") { own } else { Vec3::ZERO };
            out.push(Mote { at: q, vel, age: -((1.0 - u) * dt).max(1e-9), id: self.next, by: id });
            self.next = self.next.wrapping_add(1);
        }
        self.lots.insert(id, (r, left));
        out
    }
}

/// Sends a particle back from a surface it would go through.
fn bounce(m: &mut Mote, to: &mut Vec3, dt: f32, g: &Grain, body: &Disp, w0: &Mat4, w1: &Mat4) {
    // Seen from the mesh, so that a moving mesh pushes as well.
    let (a, b) = (w0.inverse().transform_point3(m.at), w1.inverse().transform_point3(*to));
    let d = b - a;
    let l = d.length();
    if l < 1e-9 {
        return;
    }
    let bvh = body.bvh();
    let Some(h) = bvh.hit(a, d / l, 0.0, l, false) else { return };
    let q = a + d / l * h.t;
    let n3 = Mat3::from_mat4(*w1).inverse().transpose();
    // The side it came from counts.
    let n = {
        let t = body.tris[h.tri as usize].map(|v| body.pos[v as usize]);
        let n = (n3 * (t[1] - t[0]).cross(t[2] - t[0])).normalize_or(Vec3::Y);
        if n.dot(w1.transform_vector3(d)) > 0.0 { -n } else { n }
    };
    let hit = w1.transform_point3(q);
    let wall = (hit - w0.transform_point3(q)) / dt.max(1e-9);
    let size = l * 1e-3 + 1e-5;
    if g.p.b("stick") {
        *to = hit + n * size;
        m.vel = wall;
        return;
    }
    let v = m.vel - wall;
    let into = v.dot(n).min(0.0);
    let side = v - n * v.dot(n);
    m.vel = wall + side * (1.0 - g.p.f("friction")) - n * into * g.p.f("bounce");
    let rest = (1.0 - h.t / l) * dt;
    *to = hit + n * size + (m.vel - wall) * rest;
    // In a corner the rest of the way could lead through the next wall; it waits for the next step.
    let (a, b) = (w1.inverse().transform_point3(hit + n * size), w1.inverse().transform_point3(*to));
    let (d, l) = (b - a, (b - a).length());
    if l > 1e-9 && bvh.hit(a, d / l, 0.0, l, true).is_some() {
        *to = hit + n * size;
    }
}

/// What a flock adds to the force on every particle.
fn flock(l: &[Mote], all: &[&Grain]) -> Vec<Vec3> {
    if all.is_empty() || l.len() < 2 {
        return vec![];
    }
    let mut out = vec![Vec3::ZERO; l.len()];
    for g in all {
        let p = &g.p;
        let (most, min, max) = (p.u("neighbors").max(1), p.f("minRadius"), p.f("maxRadius").max(1e-4));
        let (k, c, a, s) = (p.f("strength"), p.f("cohesion"), p.f("alignment"), p.f("separation"));
        let cell = |q: Vec3| (q / max).floor().as_ivec3();
        let mut grid: HashMap<IVec3, Vec<u32>> = HashMap::new();
        l.iter().enumerate().for_each(|(i, m)| grid.entry(cell(m.at)).or_default().push(i as u32));
        out.par_iter_mut().enumerate().for_each(|(i, o)| {
            let m = &l[i];
            let b = cell(m.at);
            let mut near: Vec<(f32, u32)> = vec![];
            for n in 0..27 {
                let Some(v) = grid.get(&(b + IVec3::new(n % 3 - 1, n / 3 % 3 - 1, n / 9 - 1))) else { continue };
                for j in v.iter().filter(|j| **j as usize != i).take(400) {
                    let d = l[*j as usize].at.distance(m.at);
                    if d < max {
                        let at = near.partition_point(|x| x.0 < d);
                        if at < most {
                            near.insert(at, (d, *j));
                            near.truncate(most);
                        }
                    }
                }
            }
            if near.is_empty() {
                return;
            }
            let n = near.len() as f32;
            let mid = near.iter().map(|x| l[x.1 as usize].at).sum::<Vec3>() / n;
            let way = near.iter().map(|x| l[x.1 as usize].vel).sum::<Vec3>() / n;
            let apart: Vec3 = near.iter().filter(|x| x.0 < min && x.0 > 1e-9).map(|x| (m.at - l[x.1 as usize].at) * (min - x.0) / x.0).sum();
            *o += ((mid - m.at) * c + (way - m.vel) * a + apart * s) * k;
        });
    }
    out
}

// ---------------------------------------------------------------- where everything is now

/// Everything that an item depends on.
fn needs(s: &Scene, from: &[u32]) -> Vec<u32> {
    let mut l: Vec<u32> = from.to_vec();
    let mut k = 0;
    while k < l.len() && l.len() < 10_000 {
        if let Some(i) = s.get(l[k]) {
            let mut more: Vec<u32> = i.parent.into_iter().chain(i.cons.iter().map(|c| c.to)).chain(i.skin.iter().map(|s| s.0)).collect();
            match &i.what {
                What::Grains(g) => more.extend(g.of.into_iter().chain(g.sim)),
                What::Instance(o) | What::Replica(o, _) => more.push(*o),
                _ => {}
            }
            more.extend(i.feed.as_ref().map(|f| f.from));
            for m in more {
                if !l.contains(&m) && s.get(m).is_some() {
                    l.push(m);
                }
            }
        }
        k += 1;
    }
    l
}
/// A number for the state of some items. `still` leaves out what time alone changes.
fn mark(s: &Scene, ids: &[u32], still: bool) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    for i in ids.iter().filter_map(|i| s.get(*i)) {
        (i.id, i.parent, i.level, i.visible).hash(&mut h);
        for c in 0..10u8 {
            if !still || i.cons.is_empty() && !i.keys.iter().any(|k| k.chan == c && !k.keys.is_empty()) {
                (c, i.chan(c).to_bits()).hash(&mut h);
            }
        }
        if !i.keys.is_empty() || !i.cons.is_empty() {
            format!("{:?}{:?}", i.keys, i.cons).hash(&mut h);
        }
        match &i.what {
            // A mesh that follows particles is a result, not a cause.
            What::Mesh(m) if i.feed.is_none() => (Arc::as_ptr(m) as usize).hash(&mut h),
            What::Grains(g) => {
                let moving = still && i.keys.iter().any(|k| k.chan == 10 && !k.keys.is_empty());
                g.p.0.iter().filter(|a| !(moving && a.key == "rate")).for_each(|a| match a.val { Val::F(v) => v.to_bits().hash(&mut h), Val::I(v) => v.hash(&mut h), Val::B(v) => v.hash(&mut h), Val::C(v) => v.hash(&mut h) });
                (g.sort, g.of, g.sim, &g.text).hash(&mut h);
            }
            _ => {}
        }
        if let Some(f) = &i.feed {
            format!("{f:?}").hash(&mut h);
        }
    }
    (s.time.start.to_bits(), s.time.fps.to_bits()).hash(&mut h);
    h.finish() | 1
}
fn is_grain(i: &Item) -> bool {
    matches!(i.what, What::Grains(_))
}
impl Scene {
    pub fn grain(&self, id: u32) -> Option<&Grain> {
        if let What::Grains(g) = &self.get(id)?.what { Some(g) } else { None }
    }
    /// The first simulation.
    pub fn first_sim(&self) -> Option<u32> {
        self.items.iter().find(|i| matches!(&i.what, What::Grains(g) if g.sort == Sort::Sim)).map(|i| i.id)
    }
    /// Brings particles and the replicators on them up to date. Cheap when nothing changed.
    pub fn settle_dust(&mut self) {
        let have = self.items.iter().any(is_grain);
        if !have && self.items.iter().all(|i| i.feed.is_none()) {
            if !self.dust.map.is_empty() {
                self.dust = Dust::default();
            }
            return;
        }
        let all: Vec<u32> = self.items.iter().filter(|i| is_grain(i) || i.feed.is_some()).map(|i| i.id).collect();
        let deps = needs(self, &all);
        let key = mark(self, &deps, false) ^ (self.time.now.to_bits() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        if key == self.dust.key {
            return;
        }
        let mut map: HashMap<u32, Dots> = HashMap::new();
        for i in &all {
            self.dots(*i, &mut map, 0);
        }
        // ---- replicators
        let fed: Vec<(u32, Feed, u32)> = self.items.iter().filter_map(|i| if let (Some(f), What::Replica(of, _)) = (&i.feed, &i.what) { Some((i.id, f.clone(), *of)) } else { None }).collect();
        for (id, f, of) in fed {
            let l = match map.get(&f.from) {
                Some(l) => l.clone(),
                None => self.dots(f.from, &mut map, 0).unwrap_or_default(),
            };
            let home = self.world(id).inverse();
            let polys = self.get(of).and_then(|i| i.mesh()).map_or(0, |m| m.polys.len()).max(1);
            // The view and the picture can take only so much.
            let most = 600_000 / polys;
            let at: Vec<Mat4> = l.iter().filter(|d| f.density >= 1.0 || chance(d.id, f.seed, 77) < f.density).filter(|d| chance(d.id, f.seed, 78) >= d.fade).take(most).map(|d| home * place(d, &f)).collect();
            if let Some(i) = self.get_mut(id) {
                i.what = What::Replica(of, Arc::new(at));
            }
        }
        // ---- meshes that follow particles
        let follow: Vec<(u32, u32)> = self.items.iter().filter(|i| i.mesh().is_some()).filter_map(|i| Some((i.id, i.feed.as_ref()?.from))).collect();
        for (id, from) in follow {
            let Some(l) = map.get(&from).cloned() else { continue };
            let home = self.world(id).inverse();
            let mut m = points(&l);
            m.pos.iter_mut().for_each(|p| *p = home.transform_point3(*p));
            self.set_mesh(id, m);
        }
        self.dust = Dust { key, map };
    }
    /// The particles an item gives, in the space of the scene.
    fn dots(&self, id: u32, map: &mut HashMap<u32, Dots>, deep: u32) -> Option<Dots> {
        if let Some(l) = map.get(&id) {
            return Some(l.clone());
        }
        if deep > 24 {
            return None;
        }
        let i = self.get(id)?;
        let w = self.world(id);
        let l: Vec<Dot> = match &i.what {
            What::Mesh(m) => cloud(m, w),
            What::Grains(g) => match g.sort {
                Sort::Sim => self.simulated(id),
                Sort::Cloud => { let of = g.of?; cloud(self.get(of)?.mesh()?, self.world(of)) }
                Sort::Generator => generated(&g.p, w),
                k if k.changes() => {
                    let of = g.of.filter(|o| *o != id).or(self.first_sim())?;
                    let l = self.dots(of, map, deep + 1)?;
                    if g.on() { self.changed(g, id, w, &l) } else { (*l).clone() }
                }
                _ => return None,
            },
            _ => return None,
        };
        let l = Arc::new(l);
        map.insert(id, l.clone());
        Some(l)
    }
    /// The state of a simulation at the present time.
    fn simulated(&self, id: u32) -> Vec<Dot> {
        let t = self.time;
        let now = (t.now - t.start).max(0.0);
        let Some(g) = self.grain(id) else { return vec![] };
        if !g.on() {
            return vec![];
        }
        let (deps, key) = (self.run_needs(id), self.run_key(id));
        let mut runs = RUNS.lock().unwrap_or_else(|e| e.into_inner());
        let mut k = match runs.iter().position(|r| r.key == key) {
            Some(k) => k,
            None => {
                let mut stage = Scene::empty();
                stage.time = t;
                stage.items = self.items.iter().filter(|i| deps.contains(&i.id)).cloned().collect();
                if runs.len() >= 4 {
                    runs.remove(0);
                }
                runs.push(Run { of: id, key, frames: vec![Some(Arc::new(vec![]))], held: 0, gone: 0, lots: HashMap::new(), next: 0, bodies: HashMap::new(), stage });
                runs.len() - 1
            }
        };
        let want = (now.floor() as usize).min(20_000);
        let l = loop {
            match runs[k].frames.get(want) {
                Some(Some(l)) => break l.clone(),
                Some(None) => runs[k].again(),
                None => {
                    let n = runs[k].frames.len();
                    runs[k].step(id);
                    if runs[k].frames.len() == n {
                        return vec![];
                    }
                    k = slim(&mut runs, k, ROOM);
                }
            }
        };
        // Between two frames they keep flying.
        let more = now.fract() / t.fps.max(1e-3);
        l.iter().map(|m| Dot { at: m.at + m.vel * more, vel: m.vel, id: m.id, age: m.age + more, ..Dot::default() }).collect()
    }
    /// The way of every particle from the start until now. Call after `settle_dust`.
    pub fn trails(&self, id: u32) -> Vec<Vec<Vec3>> {
        self.simulated(id);
        let want = (self.time.now - self.time.start).max(0.0).floor() as usize;
        let runs = RUNS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(r) = runs.iter().find(|r| r.of == id && r.key == self.run_key(id)) else { return vec![] };
        let mut ways: std::collections::BTreeMap<u32, Vec<Vec3>> = Default::default();
        for f in r.frames.iter().take(want + 1).flatten() {
            f.iter().for_each(|m| ways.entry(m.id).or_default().push(m.at));
        }
        ways.into_values().filter(|w| w.len() > 1 && w[0].distance(*w.last().unwrap()) > 1e-7).take(3000).collect()
    }
    fn run_key(&self, id: u32) -> u64 {
        mark(self, &self.run_needs(id), true) ^ (id as u64).wrapping_mul(0x517c_c1b7_2722_0a95)
    }
    fn run_needs(&self, id: u32) -> Vec<u32> {
        let ids: Vec<u32> = self.items.iter().filter(|i| matches!(&i.what, What::Grains(g) if i.id == id || !g.sort.gives() && works(g, id))).map(|i| i.id).collect();
        needs(self, &ids)
    }
    /// What one of the modifiers makes of a list.
    fn changed(&self, g: &Grain, id: u32, w: Mat4, l: &[Dot]) -> Vec<Dot> {
        let p = &g.p;
        let apply = if p.has("apply") { p.f("apply") } else { 1.0 };
        let (mp, mr, ms) = (p.v3(XP), p.v3(XR), p.v3(XS));
        let moved = |d: &Dot, o: Vec3, r: Vec3, s: Vec3| Dot { at: d.at + o * apply, turn: euler(r * apply) * d.turn, size: d.size * Vec3::ONE.lerp(s, apply), ..*d };
        match g.sort {
            Sort::Basic => l.iter().map(|d| moved(d, mp, mr, ms)).collect(),
            Sort::Step => l.iter().enumerate().map(|(k, d)| { let k = k as f32; moved(d, mp * k, mr * k, Vec3::from_array(ms.to_array().map(|s| s.max(1e-4).powf(k)))) }).collect(),
            Sort::Random => {
                let (a, b, seed) = (p.f("rangeMin"), p.f("rangeMax"), p.i("seed") as u32);
                l.iter()
                    .enumerate()
                    .map(|(k, d)| {
                        let k = if p.b("pID") { d.id } else { k as u32 };
                        let r = |n: u32| a + (b - a) * chance(k, seed, n);
                        let v = |n: u32| Vec3::new(r(n), r(n + 1), r(n + 2));
                        let s = if p.b("sclUniform") { Vec3::splat(r(7)) } else { v(7) };
                        moved(d, v(1) * mp, v(4) * mr, (Vec3::ONE + s * ms).max(Vec3::splat(0.001)))
                    })
                    .collect()
            }
            Sort::Sieve => {
                let (v, a, b, f, c) = (p.f("val"), p.f("rangeMin"), p.f("rangeMax"), p.u("feature"), p.u("condition"));
                let keep = |k: usize, d: &Dot| {
                    let x = match f {
                        0 => k as f32,
                        1 => chance(d.id, 51, 9),
                        2..=4 => d.at[f - 2],
                        5 => d.age,
                        6 => d.vel.length(),
                        _ => d.size.max_element(),
                    };
                    match c {
                        0 => x < v,
                        1 => x > v,
                        2 => (x - v).abs() < 1e-4,
                        3 => x >= a && x <= b,
                        4 => x < a || x > b,
                        _ => (x / v.abs().max(1.0)).fract() < 1e-4 / v.abs().max(1.0),
                    }
                };
                l.iter().enumerate().filter(|(k, d)| keep(*k, d)).map(|(_, d)| *d).collect()
            }
            Sort::Expression => formula(g, l).into_iter().zip(l).map(|(x, d)| moved(d, mp * x, mr * x, (Vec3::ONE + ms * x).max(Vec3::splat(0.001)))).collect(),
            Sort::LookAt => {
                let eye = self.main_cam().map(|c| self.world(c).w_axis.truncate());
                let me = self.world(id).w_axis.truncate();
                (0..l.len())
                    .map(|k| {
                        let d = &l[k];
                        let to = match p.u("target") {
                            0 => me - d.at,
                            1 => l.get(k + 1).map_or(Vec3::ZERO, |n| n.at - d.at),
                            2 => k.checked_sub(1).map_or(Vec3::ZERO, |n| l[n].at - d.at),
                            3 => eye.map_or(Vec3::ZERO, |e| e - d.at),
                            _ => w.transform_vector3(Vec3::new(p.f("dirVector.X"), p.f("dirVector.Y"), p.f("dirVector.Z"))),
                        };
                        let to = if p.b("planar") { Vec3::new(to.x, 0.0, to.z) } else { to };
                        let Some(to) = to.try_normalize() else { return *d };
                        Dot { at: d.at + to * p.f("push") * apply, turn: d.turn.slerp(facing(to), apply), ..*d }
                    })
                    .collect()
            }
            _ => {
                let Some((m, level)) = p.has("distance").then(|| self.grain_mesh(id)).flatten().and_then(|o| self.shape(o)) else { return l.to_vec() };
                let b = Body::new(&m, level);
                let of = self.world(self.grain_mesh(id).unwrap());
                let tris: Vec<[Vec3; 3]> = b.d.tris.iter().map(|t| t.map(|v| of.transform_point3(b.d.pos[v as usize]))).collect();
                let bvh = Bvh::build(&tris);
                let most = p.f("distance");
                l.iter()
                    .map(|d| {
                        let ray = |v: Vec3| bvh.hit(d.at, v, 0.0, most, false).map(|h| (h.t, h.tri, d.at + v * h.t));
                        let h = match p.u("snap") {
                            0 => ray(-Vec3::Y),
                            1 => ray(Vec3::Y),
                            2 => [ray(-Vec3::Y), ray(Vec3::Y)].into_iter().flatten().min_by(|a, b| a.0.total_cmp(&b.0)),
                            _ => bvh.closest(d.at, most),
                        };
                        let Some((_, t, q)) = h else { return *d };
                        let t = tris[t as usize];
                        let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or(Vec3::Y);
                        Dot { at: q, turn: if p.b("align") { Quat::from_rotation_arc(Vec3::Y, n) * d.turn } else { d.turn }, ..*d }
                    })
                    .collect()
            }
        }
    }
    /// The mesh that Snap uses: every other kind keeps its source in the same place.
    fn grain_mesh(&self, id: u32) -> Option<u32> {
        self.grain(id)?.sim
    }
    /// Puts items where a moment wants them, without working out particles.
    fn pose(&mut self, t: f32) {
        self.key_to(t);
        self.follow();
    }
}
/// A mesh with a point for every particle.
pub fn points(l: &[Dot]) -> Mesh {
    let mut m = Mesh::default();
    l.iter().for_each(|d| _ = m.add_vert(d.at));
    if l.iter().any(|d| d.size != Vec3::ONE) {
        let k = m.map_mut(crate::comb::SIZE);
        l.iter().enumerate().for_each(|(i, d)| k.val[i] = d.size.max_element());
    }
    m
}
/// Works everything out anew next time.
pub fn forget() {
    RUNS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}
/// Turned so that forward, the item's own Z, points along a direction.
fn facing(d: Vec3) -> Quat {
    let x = Vec3::Y.cross(d).normalize_or(Vec3::X);
    Quat::from_mat3(&Mat3::from_cols(x, d.cross(x), d))
}
/// Where the copy on a particle stands.
fn place(d: &Dot, f: &Feed) -> Mat4 {
    let r = |n: u32| chance(d.id, f.seed, n) * 2.0 - 1.0;
    let v = |n: u32| Vec3::new(r(n), r(n + 1), r(n + 2));
    let s = if f.uniform { Vec3::splat(r(7)) } else { v(7) };
    let size = d.size * f.base * (Vec3::ONE + s * f.scale).max(Vec3::splat(0.001));
    let turn = if f.fly && d.vel.length() > 1e-6 { facing(d.vel.normalize()) * d.turn } else { d.turn };
    Mat4::from_scale_rotation_translation(size, turn * euler(v(4) * f.twist), d.at + v(1) * f.offset)
}
/// Points of a mesh as particles that stand on its surface.
fn cloud(m: &Mesh, w: Mat4) -> Vec<Dot> {
    let (size, fade) = (m.map(crate::comb::SIZE), m.map(crate::comb::FADE));
    let mut n = vec![Vec3::ZERO; m.pos.len()];
    (0..m.polys.len()).for_each(|p| m.polys[p].v.iter().for_each(|v| n[*v as usize] += m.normal(p) * m.area(p)));
    let n3 = Mat3::from_mat4(w).inverse().transpose();
    m.pos
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let s = size.and_then(|k| k.val.get(i)).copied().filter(|s| *s > 0.0).unwrap_or(1.0);
            let up = (n3 * n[i]).normalize_or(Vec3::Y);
            Dot { at: w.transform_point3(*p), turn: Quat::from_rotation_arc(Vec3::Y, up), size: Vec3::splat(s), id: i as u32, fade: fade.and_then(|k| k.val.get(i)).copied().unwrap_or(0.0), ..Dot::default() }
        })
        .collect()
}
/// The particles of a generator: a block, a ring or a row.
fn generated(p: &Params, w: Mat4) -> Vec<Dot> {
    let (mid, len, first) = (p.b("centerOnOrigin"), p.v3(["len.X", "len.Y", "len.Z"]), p.u("startAt"));
    let (mp, mr, ms, sr) = (p.v3(XP), p.v3(XR), p.v3(XS), p.v3(["stepRot.X", "stepRot.Y", "stepRot.Z"]));
    let (_, turn, _) = w.to_scale_rotation_translation();
    let base = turn * euler(mr);
    let mut out: Vec<(Vec3, Quat)> = vec![];
    match p.u("type") {
        0 => {
            let n = ["count.X", "count.Y", "count.Z"].map(|k| p.u(k).max(1));
            for z in 0..n[2] {
                for y in 0..n[1] {
                    for x in 0..n[0] {
                        let c = [x, y, z];
                        // `Length` is the distance from one to the next.
                        out.push((Vec3::from_array([0, 1, 2].map(|a| (c[a] as f32 - if mid { (n[a] - 1) as f32 * 0.5 } else { 0.0 }) * len[a])), Quat::IDENTITY));
                        if out.len() >= MOST {
                            break;
                        }
                    }
                }
            }
        }
        1 => {
            let n = p.u("count").max(1);
            let (a, b) = (p.f("startAngle").to_radians(), p.f("endAngle").to_radians());
            let full = ((b - a).abs() - TAU).abs() < 1e-3;
            for k in 0..n {
                let t = a + (b - a) * k as f32 / if full { n as f32 } else { (n - 1).max(1) as f32 };
                out.push((Vec3::new(t.sin() * p.f("radius"), p.f("offset") * k as f32, t.cos() * p.f("radius")), if p.b("align") { Quat::from_rotation_y(t) } else { Quat::IDENTITY }));
            }
        }
        _ => {
            let n = p.u("count").max(1);
            out.extend((0..n).map(|k| (len * (k as f32 - if mid { (n - 1) as f32 * 0.5 } else { 0.0 }) + Vec3::Y * p.f("offset") * k as f32, Quat::IDENTITY)));
        }
    }
    out.into_iter().enumerate().map(|(k, (q, t))| Dot { at: w.transform_point3(q + mp), turn: base * t * euler(sr * k as f32), size: ms, id: (k + first) as u32, ..Dot::default() }).collect()
}
/// One number for every particle, worked out by the formula of the person.
fn formula(g: &Grain, l: &[Dot]) -> Vec<f32> {
    let (a, b) = (g.p.f("rangeMin"), g.p.f("rangeMax"));
    let mut e = rhai::Engine::new();
    e.set_max_operations(10_000);
    let Ok(ast) = e.compile_expression(&g.text) else { return vec![0.0; l.len()] };
    let num = |v: rhai::Dynamic| v.as_float().ok().or_else(|| v.as_int().ok().map(|i| i as f32)).filter(|v| v.is_finite()).unwrap_or(0.0);
    let mut out = vec![];
    for (k, d) in l.iter().enumerate() {
        let mut s = rhai::Scope::new();
        for (n, v) in [("A", "inA"), ("B", "inB"), ("C", "inC"), ("D", "inD")] {
            s.push(n, g.p.f(v));
        }
        for (n, v) in [("i", k as f32), ("id", d.id as f32), ("n", l.len() as f32), ("x", d.at.x), ("y", d.at.y), ("z", d.at.z), ("age", d.age), ("speed", d.vel.length()), ("rand", chance(d.id, 9, 5))] {
            s.push(n, v);
        }
        out.push(e.eval_ast_with_scope::<rhai::Dynamic>(&mut s, &ast).map(num).unwrap_or(0.0).clamp(a.min(b), a.max(b)));
    }
    out
}
/// Is the formula one the program understands?
pub fn sound_formula(t: &str) -> bool {
    rhai::Engine::new().compile_expression(t).is_ok()
}

#[cfg(test)]
pub fn lot(seed: u32, n: usize) -> Vec<f32> {
    let mut l = Lot::new(seed);
    (0..n).map(|_| l.f()).collect()
}

#[test]
fn old_frames_make_room() {
    let run = |n: usize| Run {
        of: 1,
        key: n as u64,
        frames: std::iter::once(0).chain(std::iter::repeat_n(100, n)).map(|k| Some(Arc::new(vec![Mote { at: Vec3::ZERO, vel: Vec3::ZERO, age: 0.0, id: 0, by: 0 }; k]))).collect(),
        held: n * 100,
        gone: 0,
        lots: HashMap::new(),
        next: 0,
        bodies: HashMap::new(),
        stage: Scene::empty(),
    };
    // All fits: nothing happens.
    let mut l = vec![run(3), run(4)];
    assert_eq!((slim(&mut l, 1, 1000), l.len(), l[1].held), (1, 2, 400));
    // The other simulation goes first, then early frames; the last one always stays.
    assert_eq!((slim(&mut l, 1, 250), l.len(), l[0].held), (0, 1, 200));
    assert!(l[0].frames.len() == 5 && l[0].frames[2].is_none() && l[0].frames[3].is_some());
    slim(&mut l, 0, 0);
    assert!(l[0].frames[4].is_some() && l[0].held == 100);
}
