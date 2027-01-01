//! Tools: their settings, their falloffs, and how settings turn a mesh into its edited version.
use crate::mesh::*;
use crate::{extra, ops, prims, subdiv};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Val {
    F(f32),
    I(i32),
    B(bool),
    C(usize),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Unit {
    Dist,
    Angle,
    Pct,
    Num,
    /// Light given off by a surface.
    Glow,
    /// A count, without a part after the point.
    Whole,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Attr {
    pub key: &'static str,
    pub label: &'static str,
    pub val: Val,
    pub unit: Unit,
    pub min: f32,
    pub max: f32,
    pub choices: &'static [&'static str],
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Params(pub Vec<Attr>);
impl Params {
    fn at(&self, k: &str) -> Option<&Attr> {
        self.0.iter().find(|a| a.key == k)
    }
    pub fn has(&self, k: &str) -> bool {
        self.at(k).is_some()
    }
    pub fn f(&self, k: &str) -> f32 {
        match self.at(k).map(|a| a.val) {
            Some(Val::F(x)) => x,
            Some(Val::I(x)) => x as f32,
            _ => 0.0,
        }
    }
    pub fn u(&self, k: &str) -> usize {
        match self.at(k).map(|a| a.val) {
            Some(Val::I(x)) => x.max(0) as usize,
            Some(Val::C(x)) => x,
            _ => 0,
        }
    }
    pub fn i(&self, k: &str) -> i32 {
        if let Some(Val::I(x)) = self.at(k).map(|a| a.val) { x } else { 0 }
    }
    pub fn b(&self, k: &str) -> bool {
        matches!(self.at(k).map(|a| a.val), Some(Val::B(true)))
    }
    pub fn set(&mut self, k: &str, v: f32) {
        // Dragging towards the horizon can give no answer at all; keep the last good one.
        if !v.is_finite() {
            return;
        }
        if let Some(a) = self.0.iter_mut().find(|a| a.key == k) {
            let v = v.clamp(a.min, a.max);
            a.val = match a.val {
                Val::F(_) => Val::F(v),
                Val::I(_) => Val::I(v.round() as i32),
                Val::B(_) => Val::B(v != 0.0),
                Val::C(_) => Val::C(v.max(0.0) as usize),
            };
        }
    }
    pub fn v3(&self, k: [&str; 3]) -> Vec3 {
        Vec3::new(self.f(k[0]), self.f(k[1]), self.f(k[2]))
    }
    pub fn set3(&mut self, k: [&str; 3], v: Vec3) {
        (0..3).for_each(|i| self.set(k[i], v[i]));
    }
}
pub const POS: [&str; 3] = ["px", "py", "pz"];
pub const ROT: [&str; 3] = ["rx", "ry", "rz"];
pub const SCL: [&str; 3] = ["sx", "sy", "sz"];
pub const CEN: [&str; 3] = ["cx", "cy", "cz"];
pub const END: [&str; 3] = ["ex", "ey", "ez"];
pub const DIR: [&str; 3] = ["vx", "vy", "vz"];

const BIG: f32 = 1e6;
pub fn dist(key: &'static str, label: &'static str, v: f32) -> Attr {
    Attr { key, label, val: Val::F(v), unit: Unit::Dist, min: -BIG, max: BIG, choices: &[] }
}
pub fn dmin(key: &'static str, label: &'static str, v: f32, min: f32) -> Attr {
    Attr { min, ..dist(key, label, v) }
}
pub fn ang(key: &'static str, label: &'static str, v: f32) -> Attr {
    Attr { unit: Unit::Angle, ..dist(key, label, v) }
}
pub fn pct(key: &'static str, label: &'static str, v: f32) -> Attr {
    Attr { unit: Unit::Pct, ..dist(key, label, v) }
}
pub fn num(key: &'static str, label: &'static str, v: f32, min: f32, max: f32) -> Attr {
    Attr { key, label, val: Val::F(v), unit: Unit::Num, min, max, choices: &[] }
}
pub fn int(key: &'static str, label: &'static str, v: i32, min: i32, max: i32) -> Attr {
    Attr { key, label, val: Val::I(v), unit: Unit::Num, min: min as f32, max: max as f32, choices: &[] }
}
pub fn yes(key: &'static str, label: &'static str, v: bool) -> Attr {
    Attr { key, label, val: Val::B(v), unit: Unit::Num, min: 0.0, max: 1.0, choices: &[] }
}
pub fn pick(key: &'static str, label: &'static str, v: usize, choices: &'static [&'static str]) -> Attr {
    Attr { key, label, val: Val::C(v), unit: Unit::Num, min: 0.0, max: choices.len() as f32 - 1.0, choices }
}
pub const AXES: &[&str] = &["X", "Y", "Z"];

macro_rules! kinds {
    ($($id:ident $label:literal,)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
        pub enum Kind { $($id,)* }
        impl Kind {
            pub const ALL: &'static [Kind] = &[$(Kind::$id,)*];
            pub fn label(self) -> &'static str { match self { $(Kind::$id => $label,)* } }
        }
    };
}
kinds! {
    Cube "Cube", Sphere "Sphere", Cylinder "Cylinder", Cone "Cone", Capsule "Capsule", Torus "Toroid",
    Move "Move", Rotate "Rotate", Scale "Scale", UScale "Uniform Scale", Transform "Transform",
    ElementMove "Element Move", SoftDrag "Soft Drag",
    Push "Push", Smooth "Smooth", Jitter "Jitter", Quantize "Quantize",
    Bend "Bend",
    Mirror "Mirror", Array "Array", RadialArray "Radial Array", RadialSweep "Radial Sweep",
    LoopSlice "Loop Slice", Slice "Slice", Julienne "Julienne",
    VertBevel "Vertex Bevel", VertExtrude "Vertex Extrude", VertMerge "Merge Vertices",
    EdgeBevel "Edge Bevel", EdgeExtend "Edge Extend", Slide "Slide",
    PolyBevel "Polygon Bevel", Extrude "Extrude", SmoothShift "Smooth Shift", Thicken "Thicken", Bridge "Bridge",
    Ellipsoid "Ellipsoid", Arc "Arc", Text "Text",
    Relax "Relax", RadialAlign "Radial Align", LinearAlign "Linear Align", Flatten "Flatten", SetPos "Set Position", ElementPush "Element Push",
    QuickAlign "Quick Align", GroundAlign "Ground Align",
    Pen "Pen", Curve "Curve", Bezier "Bezier", BSpline "B-Spline", Sketch "Sketch", Tube "Tube", MakeVert "Create Vertex",
    PenSlice "Pen Slice", EdgeSlice "Edge Slice", PenExtrude "Pen Extrude", SketchExtrude "Sketch Extrude", SolidSketch "Solid Sketch",
    Ruler "Ruler", Protractor "Protractor", TopoPen "Topology Pen", Weld "Weld", MeshPaint "Mesh Paint", Tack "Tack Tool", Skeleton "Skeleton",
    CurveExtrude "Curve Extrude", Clone "Clone", CurveClone "Curve Clone", Scatter "Scatter Clone", Symmetrize "Symmetrize",
    Boolean "Boolean", SolidDrill "Solid Drill", AxisDrill "Axis Drill", CurveSlice "Curve Slice", PrimSlice "Primitive Slice", Fusion "Fusion",
    EdgeExtrude "Edge Extrude", EdgeRelax "Edge Relax", Tear "Tear", Spike "Spike", ScaleOffset "Scale Offset", Reduction "Reduction",
    FillQuads "Fill Quads", GrowQuads "Grow Quads", SubdivEdges "Subdivide Edges", CurveOffset "Offset Curve", Loft "Patch", Retopo "Automatic Retopology",
    Paste "Paste Tool", Crease "Edge Crease Tool",
    GuideMake "Create Guides", GuideEdit "Edit Guides", GuideTack "Tack Guides",
}

/// Which handles a tool shows in the view.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Giz {
    None,
    Move,
    Rotate,
    Scale,
    All,
    Prim,
    /// An arrow along the surface, and optionally a second one across it.
    Normal(&'static str, Option<&'static str>),
    Line,
    Center,
}

impl Kind {
    pub fn is_prim(self) -> bool {
        (self as usize) <= Kind::Torus as usize || matches!(self, Kind::Ellipsoid | Kind::Arc)
    }
    /// Tools that work with clicked or drawn points.
    pub fn is_pen(self) -> bool {
        (Kind::Pen as usize..=Kind::Skeleton as usize).contains(&(self as usize)) || matches!(self, Kind::CurveExtrude | Kind::CurveClone)
    }
    /// These take a whole stroke instead of single clicks.
    pub fn is_sketch(self) -> bool {
        matches!(self, Kind::Sketch | Kind::SketchExtrude | Kind::SolidSketch | Kind::MeshPaint | Kind::Tack)
    }
    pub fn is_measure(self) -> bool {
        matches!(self, Kind::Ruler | Kind::Protractor)
    }
    /// Tools whose points belong on a surface.
    pub fn on_surface(self) -> bool {
        matches!(self, Kind::EdgeSlice | Kind::TopoPen | Kind::Weld | Kind::MeshPaint | Kind::Tack)
    }
    /// Tools that use up the other mesh.
    pub fn eats_other(self) -> bool {
        matches!(self, Kind::Boolean | Kind::SolidDrill | Kind::AxisDrill | Kind::Fusion)
    }
    /// Tools that only move points; these follow falloffs and symmetry.
    pub fn is_deform(self) -> bool {
        (Kind::Move as usize..=Kind::Bend as usize).contains(&(self as usize)) || (Kind::Relax as usize..=Kind::GroundAlign as usize).contains(&(self as usize))
    }
    pub fn is_xform(self) -> bool {
        matches!(self, Kind::Move | Kind::Rotate | Kind::Scale | Kind::UScale | Kind::Transform | Kind::ElementMove)
    }
    pub fn giz(self) -> Giz {
        use Kind::*;
        match self {
            Cube | Sphere | Cylinder | Cone | Capsule | Torus | Ellipsoid | Arc | PrimSlice => Giz::Prim,
            Move | ElementMove | EdgeExtend | Clone => Giz::Move,
            Spike => Giz::Normal("shift", None),
            Text | Paste => Giz::Center,
            Rotate => Giz::Rotate,
            Scale | UScale => Giz::Scale,
            Transform => Giz::All,
            PolyBevel => Giz::Normal("shift", Some("inset")),
            SmoothShift | Thicken => Giz::Normal("shift", None),
            Extrude => Giz::Move,
            VertExtrude => Giz::Normal("shift", Some("inset")),
            Slice => Giz::Line,
            RadialSweep | RadialArray | Mirror => Giz::Center,
            _ => Giz::None,
        }
    }
    /// What dragging sideways and dragging up change when no handle is hit.
    pub fn haul(self) -> (Option<&'static str>, Option<&'static str>) {
        use Kind::*;
        match self {
            PolyBevel | VertExtrude => (Some("inset"), Some("shift")),
            EdgeBevel | VertBevel => (Some("inset"), None),
            SmoothShift | Thicken => (Some("shift"), None),
            LoopSlice | Slide => (Some("at"), None),
            Push => (Some("amount"), None),
            Smooth => (Some("strength"), None),
            Jitter => (Some("all"), None),
            Quantize => (Some("all"), None),
            Bend => (Some("angle"), None),
            Array => (Some("ox"), Some("oy")),
            RadialSweep | RadialArray => (Some("end"), None),
            Bridge => (Some("segs"), None),
            ElementPush | Crease => (Some("amount"), None),
            Relax | EdgeRelax => (Some("iter"), None),
            EdgeExtrude => (Some("width"), Some("shift")),
            Tear => (Some("inset"), None),
            Spike | CurveOffset => (Some("shift"), None),
            ScaleOffset => (Some("scale"), Some("shift")),
            Reduction => (Some("keep"), None),
            Fusion => (Some("round"), None),
            FillQuads => (Some("turn"), None),
            GrowQuads => (Some("width"), None),
            SubdivEdges | CurveClone | Scatter => (Some("count"), None),
            GuideMake => (Some("len"), Some("mix")),
            GuideEdit => (Some("strength"), None),
            GuideTack => (Some("angle"), None),
            Text => (Some("size"), Some("depth")),
            Paste => (Some("cx"), Some("cy")),
            _ => (None, None),
        }
    }
    pub fn defaults(self) -> Params {
        use Kind::*;
        let cen = |s: &'static [&'static str; 3], v: Vec3| (0..3).map(|i| dist(CEN[i], s[i], v[i])).collect::<Vec<_>>();
        const P: [&str; 3] = ["Position X", "Position Y", "Position Z"];
        const C: [&str; 3] = ["Center X", "Center Y", "Center Z"];
        const S: [&str; 3] = ["Size X", "Size Y", "Size Z"];
        const R: [&str; 3] = ["Radius X", "Radius Y", "Radius Z"];
        const O: [&str; 3] = ["Offset X", "Offset Y", "Offset Z"];
        const A: [&str; 3] = ["Angle X", "Angle Y", "Angle Z"];
        const F: [&str; 3] = ["Scale X", "Scale Y", "Scale Z"];
        let size = |l: &'static [&'static str; 3], v: Vec3| (0..3).map(|i| dmin(SCL[i], l[i], v[i], 0.0)).collect::<Vec<_>>();
        let pos = |l: &'static [&'static str; 3]| (0..3).map(|i| dist(POS[i], l[i], 0.0)).collect::<Vec<_>>();
        let rot = || (0..3).map(|i| ang(ROT[i], A[i], 0.0)).collect::<Vec<_>>();
        let scl = || (0..3).map(|i| pct(SCL[i], F[i], 1.0)).collect::<Vec<_>>();
        let sides = |n| int("sides", "Sides", n, 3, 1024);
        let segs = |n| int("segs", "Segments", n, 1, 1024);
        let axis = |a| pick("axis", "Axis", a, AXES);
        let mut v: Vec<Attr> = vec![];
        match self {
            Cube => {
                v.extend(cen(&P, Vec3::ZERO));
                v.extend(size(&S, Vec3::ONE));
                v.extend([int("nx", "Segments X", 1, 1, 1024), int("ny", "Segments Y", 1, 1, 1024), int("nz", "Segments Z", 1, 1, 1024)]);
                v.extend([dmin("radius", "Radius", 0.0, 0.0), int("rsegs", "Radius Segments", 3, 1, 64)]);
            }
            Sphere => {
                v.push(pick("mode", "Sphere Mode", 0, &["Globe", "QuadBall", "Tessellation"]));
                v.extend(cen(&P, Vec3::ZERO));
                v.extend(size(&R, Vec3::splat(0.5)));
                v.extend([sides(24), segs(12), int("order", "Subdivision Level", 4, 1, 32), axis(1)]);
            }
            Cylinder | Cone => {
                v.extend(cen(&P, Vec3::ZERO));
                v.extend(size(&R, Vec3::new(0.5, 0.75, 0.5)));
                v.extend([sides(24), segs(1), axis(1), yes("bottom", "Cap Bottom", true)]);
                if self == Cylinder {
                    v.push(yes("top", "Cap Top", true));
                }
                v.push(Attr { min: 0.0, max: 1.0, ..pct("weight", "Edge Weight", 1.0) });
            }
            Capsule => {
                v.extend(cen(&P, Vec3::ZERO));
                v.extend(size(&R, Vec3::new(0.25, 0.75, 0.25)));
                v.extend([sides(24), segs(1), int("esegs", "End Segments", 5, 1, 256), dmin("esize", "End Size", 0.25, 0.0), axis(1)]);
            }
            Torus => {
                v.extend(cen(&P, Vec3::ZERO));
                v.extend(size(&R, Vec3::splat(0.25)));
                v.extend([sides(24), segs(12), Attr { min: 1.0, ..pct("hole", "Hole Size", 2.0) }]);
                v.extend([Attr { min: -1.5, ..pct("btop", "Bulge Top", 0.0) }, Attr { min: -1.5, ..pct("bside", "Bulge Side", 0.0) }, axis(1)]);
            }
            Move | ElementMove => v.extend(pos(&O)),
            Rotate => {
                v.extend(cen(&C, Vec3::ZERO));
                v.extend(rot());
            }
            Scale => {
                v.extend(cen(&C, Vec3::ZERO));
                v.extend(scl());
            }
            UScale => {
                v.extend(cen(&C, Vec3::ZERO));
                v.push(pct("factor", "Factor", 1.0));
            }
            Transform => {
                v.extend(cen(&C, Vec3::ZERO));
                v.extend(pos(&P));
                v.extend(rot());
                v.extend(scl());
            }
            SoftDrag => {
                v.push(dmin("size", "Radius", 0.5, 0.0));
                v.extend(cen(&C, Vec3::ZERO));
                v.extend(pos(&O));
            }
            Push => v.push(dist("amount", "Distance", 0.0)),
            Smooth => v.extend([
                Attr { min: 0.0, max: 10.0, ..pct("strength", "Strength", 1.0) },
                int("iter", "Iterations", 1, 1, 256),
                yes("lock", "Lock Boundary", false), yes("corner", "Lock Corner", true),
            ]),
            Jitter => v.extend([
                dmin("all", "Range", 0.0, 0.0), pct("jx", "Amount X", 1.0), pct("jy", "Amount Y", 1.0), pct("jz", "Amount Z", 1.0),
                yes("normal", "Along Normals", false), int("seed", "Seed", 1, 0, 99999),
            ]),
            Quantize => v.extend([dmin("all", "Step", 0.0, 0.0), yes("qx", "X", true), yes("qy", "Y", true), yes("qz", "Z", true)]),
            Bend => {
                v.push(ang("angle", "Angle", 0.0));
                v.extend(cen(&C, Vec3::ZERO));
                (0..3).for_each(|i| v.push(dist(crate::align::SPINE[i], ["Spine X", "Spine Y", "Spine Z"][i], Vec3::Y[i])));
                v.push(axis(2));
            }
            Mirror => {
                v.push(axis(0));
                v.extend(cen(&C, Vec3::ZERO));
                v.extend([yes("merge", "Merge Vertices", true), dmin("dist", "Distance", 0.001, 0.0), pick("as", "Make", 0, &crate::dup::MAKE[..3])]);
            }
            Array => v.extend([
                int("nx", "Count X", 2, 1, 256), int("ny", "Count Y", 1, 1, 256), int("nz", "Count Z", 2, 1, 256),
                dist("ox", "Offset X", 1.0), dist("oy", "Offset Y", 1.0), dist("oz", "Offset Z", 1.0), yes("between", "Between", false),
                dmin("jx", "Jitter X", 0.0, 0.0), dmin("jy", "Jitter Y", 0.0, 0.0), dmin("jz", "Jitter Z", 0.0, 0.0),
                ang("rx", "Rotate X", 0.0), ang("ry", "Rotate Y", 0.0), ang("rz", "Rotate Z", 0.0), pct("sx", "Scale X", 1.0), pct("sy", "Scale Y", 1.0), pct("sz", "Scale Z", 1.0),
                pick("as", "Make", 0, crate::dup::MAKE),
            ]),
            RadialArray => {
                v.extend([int("count", "Count", 8, 2, 1024), axis(1)]);
                v.extend(cen(&C, Vec3::ZERO));
                v.extend([ang("start", "Start Angle", 0.0), ang("end", "End Angle", 360.0), dist("offset", "Offset", 0.0), pick("as", "Make", 0, crate::dup::MAKE)]);
            }
            RadialSweep => {
                v.extend([sides(8), axis(1)]);
                v.extend(cen(&C, Vec3::ZERO));
                v.extend([ang("start", "Start Angle", 0.0), ang("end", "End Angle", 360.0), dist("offset", "Offset", 0.0)]);
            }
            LoopSlice => v.extend([
                pick("mode", "Mode", 0, &["Free", "Symmetric", "Uniform"]),
                int("count", "Count", 1, 1, 256),
                Attr { min: 0.0, max: 1.0, ..pct("at", "Position", 0.5) },
            ]),
            Slice => {
                const L: [&str; 3] = ["Start X", "Start Y", "Start Z"];
                const E: [&str; 3] = ["End X", "End Y", "End Z"];
                const V: [&str; 3] = ["Vector X", "Vector Y", "Vector Z"];
                v.extend(cen(&L, Vec3::ZERO));
                (0..3).for_each(|i| v.push(dist(END[i], E[i], 0.0)));
                (0..3).for_each(|i| v.push(num(DIR[i], V[i], 0.0, -1.0, 1.0)));
            }
            Julienne => {
                v.extend([pick("mode", "Mode", 0, &["Number", "Size"]), int("nx", "Number X", 8, 0, 512), int("ny", "Number Y", 0, 0, 512), int("nz", "Number Z", 0, 0, 512)]);
                v.extend([dmin("wx", "Size X", 0.25, 0.0), dmin("wy", "Size Y", 0.0, 0.0), dmin("wz", "Size Z", 0.0, 0.0)]);
                v.extend((0..3).map(|i| dist(POS[i], O[i], 0.0)));
            }
            VertBevel => v.push(dmin("inset", "Inset", 0.0, 0.0)),
            VertExtrude => v.extend([dist("shift", "Extrude", 0.0), dmin("inset", "Width", 0.0, 0.0)]),
            VertMerge => v.extend([dmin("dist", "Distance", 0.001, 0.0), yes("keep", "Keep 1-Vertex Polygons", true)]),
            EdgeBevel => v.extend([
                dmin("inset", "Value", 0.0, 0.0), int("level", "Round Level", 0, 0, 32), pct("depth", "Round Depth", 1.0),
            ]),
            EdgeExtend => v.extend(pos(&O)),
            Slide => v.push(Attr { min: -1.0, max: 1.0, ..pct("at", "Distance", 0.0) }),
            PolyBevel => v.extend([
                dist("shift", "Shift", 0.0), dist("inset", "Inset", 0.0), int("segs", "Segments", 1, 1, 256), yes("group", "Group Polygons", false),
            ]),
            Extrude => {
                const X: [&str; 3] = ["Extent X", "Extent Y", "Extent Z"];
                v.extend(pos(&X));
                v.extend([int("segs", "Sides", 1, 1, 256), yes("group", "Group Polygons", true)]);
            }
            SmoothShift => v.extend([
                dist("shift", "Offset", 0.0), pct("scale", "Scale", 1.0), ang("angle", "Max Smoothing Angle", 89.5), int("segs", "Segments", 1, 1, 256),
            ]),
            Thicken => v.extend([
                dist("shift", "Offset", 0.0), ang("angle", "Max Smoothing Angle", 90.1), int("segs", "Segments", 1, 1, 256), yes("both", "Both Sides", false),
            ]),
            Bridge => v.extend([int("segs", "Segments", 1, 1, 256), int("twist", "Twist", 0, -512, 512)]),
            _ => v = extra::defaults(self),
        }
        Params(v)
    }
    /// One line shown under the settings.
    pub fn hint(self) -> &'static str {
        use Kind::*;
        if self as usize > Bridge as usize && !self.is_prim() {
            return extra::hint(self);
        }
        match self {
            k if k.is_prim() => "Drag in the view to draw the shape, then pull the handles to size it.",
            Move | Rotate | Scale | UScale | Transform => "Drag a handle, or anywhere in the view.",
            ElementMove => "Drag any point, edge or polygon directly.",
            SoftDrag => "Drag the surface; the radius sets how much follows.",
            Slice => "Drag a line across the model to cut along it.",
            LoopSlice => "Select an edge, then click in the view. Drag to move the cut.",
            Mirror | Array | RadialArray | RadialSweep | Bridge | Julienne | VertMerge | Quantize => "Click in the view or press Apply.",
            PolyBevel | VertExtrude => "Drag up and down to shift, left and right to inset.",
            Extrude | EdgeExtend => "Drag a handle, or anywhere in the view.",
            _ => "Drag left and right in the view.",
        }
    }
}

// ---------------------------------------------------------------- falloffs

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fall {
    None,
    Linear,
    Cylinder,
    Radial,
    Screen,
    Noise,
    Selection,
    Soft,
}
impl Fall {
    pub const ALL: [(Fall, &'static str); 8] = [
        (Fall::None, "None"),
        (Fall::Linear, "Linear"),
        (Fall::Cylinder, "Cylinder"),
        (Fall::Radial, "Radial"),
        (Fall::Screen, "Screen"),
        (Fall::Noise, "Noise"),
        (Fall::Selection, "Selection"),
        (Fall::Soft, "Soft Selection"),
    ];
    pub fn label(self) -> &'static str {
        Fall::ALL.iter().find(|f| f.0 == self).unwrap().1
    }
}

pub const SHAPES: [&str; 5] = ["Linear", "Ease-In", "Ease-Out", "Smooth", "Custom"];

/// How strongly a tool acts at each point.
#[derive(Clone, PartialEq, Debug)]
pub struct Falloff {
    pub kind: Fall,
    pub shape: usize,
    pub fin: f32,
    pub fout: f32,
    pub start: Vec3,
    pub end: Vec3,
    pub center: Vec3,
    pub size: Vec3,
    pub axis: usize,
    pub spot: Vec2,
    pub radius: f32,
    pub noise: f32,
    pub steps: i32,
    pub reach: f32,
    pub symmetric: bool,
}
impl Default for Falloff {
    fn default() -> Self {
        Falloff {
            kind: Fall::None,
            shape: 0,
            fin: 0.0,
            fout: 0.0,
            start: Vec3::Y,
            end: Vec3::ZERO,
            center: Vec3::ZERO,
            size: Vec3::splat(0.5),
            axis: 1,
            spot: Vec2::ZERO,
            radius: 120.0,
            noise: 0.25,
            steps: 3,
            reach: 0.5,
            symmetric: false,
        }
    }
}

/// The curve between "no effect" and "full effect", steered by the slopes at both ends.
pub fn ease(t: f32, shape: usize, cin: f32, cout: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let (a, b) = match shape {
        0 => (1.0, 1.0),
        1 => (2.0, 0.0),
        2 => (0.0, 2.0),
        3 => (0.0, 0.0),
        _ => (cin + 1.0, cout + 1.0),
    };
    let (t2, t3) = (t * t, t * t * t);
    (t3 - 2.0 * t2 + t) * a + (3.0 * t2 - 2.0 * t3) + (t3 - t2) * b
}

pub fn hash(i: i32, j: i32, k: i32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x8da6_b343) ^ (j as u32).wrapping_mul(0xd816_3841) ^ (k as u32).wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 13)).wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h.wrapping_mul(0x2c1b_3c6d) >> 8) as f32 / 16_777_216.0
}
fn noise(p: Vec3) -> f32 {
    let f = p.floor();
    let (i, j, k) = (f.x as i32, f.y as i32, f.z as i32);
    let t = p - f;
    let s = t * t * (Vec3::splat(3.0) - 2.0 * t);
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let r = |y, z| l(hash(i, j + y, k + z), hash(i + 1, j + y, k + z), s.x);
    l(l(r(0, 0), r(1, 0), s.y), l(r(0, 1), r(1, 1), s.y), s.z)
}

/// What the view looked like when the tool was used (screen falloff needs it).
#[derive(Clone, Copy, Debug)]
pub struct ViewInfo {
    pub mvp: Mat4,
    pub size: Vec2,
}
impl Default for ViewInfo {
    fn default() -> Self {
        ViewInfo { mvp: Mat4::IDENTITY, size: Vec2::ONE }
    }
}
impl ViewInfo {
    /// Pixel position inside the view and the depth (behind the eye when not positive).
    pub fn project(&self, p: Vec3) -> (Vec2, f32) {
        let q = self.mvp * p.extend(1.0);
        (Vec2::new((q.x / q.w * 0.5 + 0.5) * self.size.x, (0.5 - q.y / q.w * 0.5) * self.size.y), q.w)
    }
    /// The way the view looks.
    pub fn dir(&self) -> Vec3 {
        let m = self.mvp.inverse();
        (m.project_point3(Vec3::new(0.0, 0.0, 0.9)) - m.project_point3(Vec3::new(0.0, 0.0, 0.1))).normalize_or(-Vec3::Z)
    }
}

impl Falloff {
    pub fn spreads(&self) -> bool {
        matches!(self.kind, Fall::Selection | Fall::Soft)
    }
    /// Strength at every point of `verts`.
    pub fn weights(&self, m: &Mesh, verts: &[u32], view: &ViewInfo) -> Vec<f32> {
        verts.iter().map(|v| self.at(m.pos[*v as usize], view)).collect()
    }
    fn at(&self, p: Vec3, view: &ViewInfo) -> f32 {
        let t = match self.kind {
            Fall::None | Fall::Selection | Fall::Soft => return 1.0,
            Fall::Linear => {
                let d = self.start - self.end;
                let t = (p - self.end).dot(d) / d.length_squared().max(1e-20);
                if self.symmetric { if t >= 1.0 { 2.0 - t } else { t } } else { t }
            }
            Fall::Radial | Fall::Cylinder => {
                let mut r = 0.0;
                for a in 0..3 {
                    if self.size[a].abs() > 1e-9 && !(self.kind == Fall::Cylinder && a == self.axis) {
                        r += ((p[a] - self.center[a]) / self.size[a]).powi(2);
                    }
                }
                1.0 - r.sqrt()
            }
            Fall::Screen => {
                let (q, w) = view.project(p);
                if w <= 0.0 { 0.0 } else { 1.0 - q.distance(self.spot) / self.radius.max(1e-3) }
            }
            Fall::Noise => noise(p / self.noise.max(1e-4)),
        };
        ease(t, self.shape, self.fin, self.fout)
    }
    /// Lets a selection fade out over its surroundings.
    fn spread(&self, m: &Mesh, seeds: &[u32]) -> (Vec<u32>, Vec<f32>) {
        let t = m.topo();
        let reach = if self.kind == Fall::Selection { self.steps.max(0) as f32 + 1.0 } else { self.reach.max(1e-9) };
        let mut d = vec![f32::INFINITY; m.pos.len()];
        let mut heap = std::collections::BinaryHeap::new();
        // Whole-number keys make the queue orderable.
        let key = |x: f32| std::cmp::Reverse((x / reach * 1e9) as u64);
        for s in seeds {
            d[*s as usize] = 0.0;
            heap.push((key(0.0), *s));
        }
        while let Some((k, v)) = heap.pop() {
            if k.0 > key(d[v as usize]).0 {
                continue;
            }
            for w in &t.vverts[v as usize] {
                let step = if self.kind == Fall::Selection { 1.0 } else { m.pos[v as usize].distance(m.pos[*w as usize]) };
                let n = d[v as usize] + step;
                if n < d[*w as usize] && n < reach {
                    d[*w as usize] = n;
                    heap.push((key(n), *w));
                }
            }
        }
        let v: Vec<u32> = (0..m.pos.len() as u32).filter(|v| d[*v as usize].is_finite()).collect();
        let w = v.iter().map(|v| ease(1.0 - d[*v as usize] / reach, self.shape, self.fin, self.fout)).collect();
        (v, w)
    }
}

// ---------------------------------------------------------------- applying tools

/// Points that move together around their own centre.
#[derive(Clone, Debug)]
pub struct Group {
    pub center: Vec3,
    pub frame: Mat3,
    pub verts: Vec<u32>,
}

#[derive(Clone)]
pub struct Cx {
    pub mode: Mode,
    pub falloff: Falloff,
    pub sym: Option<usize>,
    /// Which side the hand is on when symmetry is active.
    pub side: f32,
    pub frame: Mat3,
    pub groups: Vec<Group>,
    pub only: Option<Vec<u32>>,
    pub view: ViewInfo,
    pub like: Poly,
    /// Clicked or drawn points.
    pub pts: Vec<Vec3>,
    pub text: String,
    /// The other meshes, brought into the space of this one.
    pub back: Option<std::sync::Arc<Mesh>>,
    /// From the mesh into the scene.
    pub home: Mat4,
}
impl Default for Cx {
    fn default() -> Self {
        Cx {
            mode: Mode::Poly,
            falloff: Falloff::default(),
            sym: None,
            side: 1.0,
            frame: Mat3::IDENTITY,
            groups: vec![],
            only: None,
            view: ViewInfo::default(),
            like: Poly::default(),
            pts: vec![],
            text: "Text".into(),
            back: None,
            home: Mat4::IDENTITY,
        }
    }
}

pub fn euler(r: Vec3) -> Quat {
    let r = r * (std::f32::consts::PI / 180.0);
    // Turns about Z first, then X, then Y, which is the order the original stores ("zxy").
    Quat::from_rotation_y(r.y) * Quat::from_rotation_x(r.x) * Quat::from_rotation_z(r.z)
}
pub fn to_euler(q: Quat) -> Vec3 {
    let m = Mat3::from_quat(q);
    let sx = (-m.z_axis.y).clamp(-1.0, 1.0);
    let x = sx.asin();
    let (y, z) = if sx.abs() < 0.99999 {
        (m.z_axis.x.atan2(m.z_axis.z), m.x_axis.y.atan2(m.y_axis.y))
    } else {
        ((-m.x_axis.z).atan2(m.x_axis.x), 0.0)
    };
    Vec3::new(x, y, z) * (180.0 / std::f32::consts::PI)
}

/// Move, turn and size as one step: scale first, then rotation, then offset.
#[derive(Clone, Copy, Debug)]
pub struct Xf {
    pub pos: Vec3,
    pub rot: Vec3,
    pub scl: Vec3,
}
pub fn xform_of(p: &Params) -> Xf {
    let scl = if p.has("factor") { Vec3::splat(p.f("factor")) } else if p.has("sx") { p.v3(SCL) } else { Vec3::ONE };
    Xf { pos: p.v3(POS), rot: p.v3(ROT), scl }
}
impl Xf {
    fn apply(&self, at: Vec3, c: Vec3, frame: Mat3, w: f32) -> Vec3 {
        let d = frame.transpose() * (at - c);
        let s = Vec3::ONE.lerp(self.scl, w) * d;
        // A turn about one axis may exceed half a circle, so scale the angle itself.
        let r = if (self.rot != Vec3::ZERO) && w != 0.0 {
            let single = (0..3).filter(|i| self.rot[*i] != 0.0).count() == 1;
            let q = if single { euler(self.rot * w) } else { Quat::IDENTITY.slerp(euler(self.rot), w) };
            q * s
        } else {
            s
        };
        c + frame * (r + self.pos * w)
    }
}

pub fn prim_mesh(k: Kind, p: &Params) -> Mesh {
    let (c, s, axis) = (p.v3(CEN), p.v3(SCL), p.u("axis"));
    match k {
        Kind::Cube => prims::cube(c, s, [p.u("nx"), p.u("ny"), p.u("nz")], p.f("radius"), p.u("rsegs")),
        Kind::Sphere => match p.u("mode") {
            0 => prims::sphere(c, s, axis, p.u("sides"), p.u("segs")),
            1 => prims::quad_ball(c, s, p.u("order")),
            _ => prims::tri_ball(c, s, p.u("order")),
        },
        Kind::Cylinder => prims::cylinder(c, s, axis, p.u("sides"), p.u("segs"), (p.b("bottom"), p.b("top")), p.f("weight")),
        Kind::Cone => prims::cone(c, s, axis, p.u("sides"), p.u("segs"), p.b("bottom"), p.f("weight")),
        Kind::Capsule => prims::capsule(c, s, axis, p.u("sides"), p.u("segs"), p.u("esegs"), p.f("esize")),
        Kind::Torus => prims::torus(c, s, axis, p.u("sides"), p.u("segs"), p.f("hole"), (p.f("btop"), p.f("bside"))),
        _ => extra::shape(k, p, ""),
    }
}

/// The edge a loop slice starts from: the selected edges, or where selected polygons meet.
fn slice_edges(m: &Mesh, mode: Mode) -> Vec<E> {
    if mode.comp() != Mode::Poly {
        return m.sel_e.clone();
    }
    let f = m.poly_flags(&m.sel_p);
    let t = m.topo();
    t.edges
        .iter()
        .enumerate()
        .filter(|(i, _)| matches!(t.epolys[*i][..], [a, b] if f[a as usize] && f[b as usize]))
        .map(|(_, e)| *e)
        .collect()
}

fn smooth(m: &Mesh, verts: &[u32], w: &[f32], strength: f32, iter: usize, lock: bool, corner: bool) -> Vec<Vec3> {
    let mut pos = m.pos.clone();
    let mut weight = vec![0f32; pos.len()];
    verts.iter().zip(w).for_each(|(v, w)| weight[*v as usize] = *w);
    let t = m.topo();
    // Points on an open border follow only their neighbours along that border.
    let mut border: Vec<Vec<u32>> = vec![vec![]; pos.len()];
    for (i, e) in t.edges.iter().enumerate() {
        if t.epolys[i].len() == 1 {
            border[e.0 as usize].push(e.1);
            border[e.1 as usize].push(e.0);
        }
    }
    let mut faces = vec![0u32; pos.len()];
    m.polys.iter().filter(|p| p.v.len() > 2).flat_map(|p| &p.v).for_each(|v| faces[*v as usize] += 1);
    for i in 0..pos.len() {
        if (lock && !border[i].is_empty()) || (corner && faces[i] == 1) {
            weight[i] = 0.0;
        }
    }
    // Large strengths are split up, since one oversized step would overshoot.
    let rounds = iter * (strength.ceil().max(1.0) as usize);
    let k = strength * iter as f32 / rounds as f32;
    for _ in 0..rounds {
        let mut add = vec![Vec3::ZERO; pos.len()];
        for &v in verts {
            let b = &border[v as usize];
            let nb = if b.is_empty() { &t.vverts[v as usize] } else { b };
            if nb.is_empty() || weight[v as usize] == 0.0 {
                continue;
            }
            let p = pos[v as usize];
            let lap: Vec3 = nb.iter().map(|n| (pos[*n as usize] - p) * (k / 20.0)).sum();
            let total: f32 = nb.iter().map(|n| pos[*n as usize].distance(p)).sum();
            if total <= 1e-12 {
                continue;
            }
            for n in nb {
                let d = pos[*n as usize] - p;
                let len = d.length();
                let u = d.normalize_or_zero();
                let side = lap - u * lap.dot(u);
                add[v as usize] += side * (len / total);
                add[*n as usize] -= side * (len / total);
            }
        }
        for i in 0..pos.len() {
            pos[i] += add[i] * weight[i];
        }
    }
    pos
}

/// Copies one half of an edit to the other half of the model.
fn mirror_edit(m: &Mesh, new: &mut [Vec3], axis: usize, side: f32) {
    let tol = m.bounds_all().map(|(a, b)| (b - a).length()).unwrap_or(1.0).max(1e-6) * 1e-4;
    let key = |p: Vec3| {
        let q = (p / tol / 4.0).round();
        (q.x as i32, q.y as i32, q.z as i32)
    };
    let mut at: Map<(i32, i32, i32), Vec<u32>> = Map::default();
    m.pos.iter().enumerate().for_each(|(i, p)| at.entry(key(*p)).or_default().push(i as u32));
    let turn = |mut p: Vec3| {
        p[axis] = -p[axis];
        p
    };
    for i in 0..m.pos.len() {
        let p = m.pos[i];
        if p[axis].abs() <= tol {
            if new[i] != p {
                new[i][axis] = p[axis];
            }
            continue;
        }
        if p[axis] * side < 0.0 {
            continue;
        }
        let q = turn(p);
        let k = key(q);
        'hit: for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    if let Some(l) = at.get(&(k.0 + x, k.1 + y, k.2 + z))
                        && let Some(j) = l.iter().find(|j| m.pos[**j as usize].distance(q) <= tol)
                    {
                        if new[i] != p || new[*j as usize] != m.pos[*j as usize] {
                            new[*j as usize] = turn(new[i]);
                        }
                        break 'hit;
                    }
                }
            }
        }
    }
}

fn deform(k: Kind, base: &Mesh, p: &Params, cx: &Cx) -> Mesh {
    let seeds = cx.only.clone().unwrap_or_else(|| base.work_verts(cx.mode));
    let (verts, w) = if cx.falloff.spreads() && k != Kind::SoftDrag {
        cx.falloff.spread(base, &seeds)
    } else {
        let w = cx.falloff.weights(base, &seeds, &cx.view);
        (seeds, w)
    };
    let mut new = base.pos.clone();
    let each = |new: &mut Vec<Vec3>, f: &dyn Fn(usize, Vec3, f32) -> Vec3| {
        for (i, v) in verts.iter().enumerate() {
            new[*v as usize] = f(*v as usize, base.pos[*v as usize], w[i]);
        }
    };
    let normals = || {
        let mut n = vec![Vec3::ZERO; base.pos.len()];
        for i in 0..base.polys.len() {
            let q = base.normal(i);
            base.polys[i].v.iter().for_each(|v| n[*v as usize] += q);
        }
        n.iter().map(|n| n.normalize_or_zero()).collect::<Vec<_>>()
    };
    match k {
        _ if k.is_xform() => {
            let x = xform_of(p);
            if cx.groups.is_empty() {
                let c = p.v3(CEN);
                each(&mut new, &|_, q, w| x.apply(q, c, cx.frame, w));
            } else {
                let mut wt = vec![0.0; base.pos.len()];
                verts.iter().zip(&w).for_each(|(v, w)| wt[*v as usize] = *w);
                for g in &cx.groups {
                    for v in &g.verts {
                        let v = *v as usize;
                        new[v] = x.apply(base.pos[v], g.center, g.frame, wt[v]);
                    }
                }
            }
        }
        Kind::SoftDrag => {
            let (c, d, r) = (p.v3(CEN), p.v3(POS), p.f("size").max(1e-9));
            let shape = if cx.falloff.kind == Fall::None { 3 } else { cx.falloff.shape };
            each(&mut new, &|_, q, _| q + d * ease(1.0 - q.distance(c) / r, shape, cx.falloff.fin, cx.falloff.fout));
        }
        Kind::Push => {
            let n = normals();
            let a = p.f("amount");
            each(&mut new, &|i, q, w| q + n[i] * a * w);
        }
        Kind::Smooth => new = smooth(base, &verts, &w, p.f("strength"), p.u("iter"), p.b("lock"), p.b("corner")),
        Kind::Jitter => {
            let n = normals();
            let (a, s) = (p.f("all"), p.i("seed"));
            let amt = Vec3::new(p.f("jx"), p.f("jy"), p.f("jz"));
            let along = p.b("normal");
            each(&mut new, &|i, q, w| {
                let r = |k: i32| hash(i as i32, k, s) * 2.0 - 1.0;
                q + if along { n[i] * r(0) * a * w } else { Vec3::new(r(0), r(1), r(2)) * amt * a * w }
            });
        }
        Kind::Quantize => {
            let s = p.f("all");
            if s > 0.0 {
                each(&mut new, &|_, q, w| {
                    let r = (q / s).round() * s;
                    let on = Vec3::new(p.b("qx") as u8 as f32, p.b("qy") as u8 as f32, p.b("qz") as u8 as f32);
                    q + (r - q) * on * w
                });
            }
        }
        Kind::Bend => {
            let (c, s, x) = (p.v3(CEN), p.v3(crate::align::SPINE), Vec3::AXES[p.u("axis")]);
            let a = p.f("angle").to_radians();
            each(&mut new, &|_, q, w| crate::align::bend(q, w, c, s, x, a));
        }
        // These set parts in place, all or nothing.
        Kind::QuickAlign => crate::align::quick(base, &verts, cx.mode, p).into_iter().for_each(|(v, q)| new[v as usize] = q),
        Kind::GroundAlign => crate::align::ground(base, cx.mode, p, cx.home).into_iter().for_each(|(v, q)| new[v as usize] = q),
        Kind::ElementPush => {
            let n = normals();
            let a = p.f("amount");
            each(&mut new, &|i, q, w| q + n[i] * a * w);
        }
        _ => {
            // The aligning tools decide for all points at once; the falloff mixes the result in.
            let mut wt = vec![0.0; base.pos.len()];
            verts.iter().zip(&w).for_each(|(v, w)| wt[*v as usize] = *w);
            for (v, q) in extra::aligned(k, base, &verts, p, cx.mode) {
                new[v as usize] = base.pos[v as usize].lerp(q, wt[v as usize]);
            }
        }
    }
    if let Some(a) = cx.sym {
        mirror_edit(base, &mut new, a, cx.side);
    }
    Mesh { pos: new, ..base.clone() }
}

/// Runs a tool on `base` and returns the result.
pub fn evaluate(k: Kind, base: &Mesh, p: &Params, cx: &Cx) -> Result<Mesh, String> {
    if k.is_deform() {
        return Ok(deform(k, base, p, cx));
    }
    let mut m = base.clone();
    if k.is_prim() {
        let mut s = prim_mesh(k, p);
        s.polys.iter_mut().for_each(|q| {
            q.mat = cx.like.mat;
            q.subd = cx.like.subd;
        });
        let (_, bp) = m.append(&s);
        // The new shape is what the next tool should work on when something was selected before.
        if !m.sel_p.is_empty() {
            m.sel_p = (bp..m.polys.len() as u32).collect();
        }
        m.sel_v.clear();
        m.sel_e.clear();
        return Ok(m);
    }
    let polys = m.work_polys();
    let ax = Vec3::AXES[p.u("axis").min(2)];
    match k {
        Kind::PolyBevel => {
            let (sh, ins) = (p.f("shift"), p.f("inset"));
            if sh != 0.0 || ins != 0.0 {
                let g = p.b("group");
                ops::shift_polys(&mut m, &polys, &ops::Shift {
                    along: ops::Along::Normal(sh), inset: ins, scale: 1.0, segs: p.u("segs"), keep_base: false, joined: &|_, _| g,
                });
            }
        }
        Kind::Extrude => {
            let v = p.v3(POS);
            if v != Vec3::ZERO {
                let g = p.b("group");
                ops::shift_polys(&mut m, &polys, &ops::Shift {
                    along: ops::Along::Fixed(v), inset: 0.0, scale: 1.0, segs: p.u("segs"), keep_base: false, joined: &|_, _| g,
                });
            }
        }
        Kind::SmoothShift | Kind::Thicken => {
            let (mut d, scale) = (p.f("shift"), if p.has("scale") { p.f("scale") } else { 1.0 });
            if d == 0.0 && scale == 1.0 {
                return Ok(m);
            }
            let c = p.f("angle").to_radians().min(std::f32::consts::PI).cos() - 1e-6;
            let thick = k == Kind::Thicken;
            if thick && p.b("both") {
                // Half to each side of the original surface.
                d *= 0.5;
                let all: Vec<bool> = m.vert_flags(&polys.iter().flat_map(|q| m.polys[*q as usize].v.clone()).collect::<Vec<_>>());
                let mut n = vec![Vec3::ZERO; m.pos.len()];
                polys.iter().for_each(|q| m.polys[*q as usize].v.iter().for_each(|v| n[*v as usize] += m.normal(*q as usize)));
                (0..n.len()).filter(|i| all[*i]).for_each(|i| m.pos[i] -= n[i].normalize_or_zero() * d);
                d *= 2.0;
            }
            let nrm: Vec<Vec3> = (0..m.polys.len()).map(|i| m.normal(i)).collect();
            let outward = d >= 0.0;
            ops::shift_polys(&mut m, &polys, &ops::Shift {
                along: ops::Along::Normal(d),
                inset: 0.0,
                scale,
                segs: p.u("segs"),
                keep_base: thick,
                joined: &|a, b| nrm[a as usize].dot(nrm[b as usize]) >= c,
            });
            if thick && !outward {
                // Growing inward turns the shell inside out, so turn it back.
                let old: Vec<u32> = m.sel_p.clone();
                let n0 = base.polys.len() as u32;
                let mut l: Vec<u32> = polys.clone();
                l.extend(n0..m.polys.len() as u32);
                ops::flip(&mut m, &l);
                m.sel_p = old;
            }
        }
        Kind::EdgeBevel => {
            if m.sel_e.is_empty() {
                return Err("Select one or more edges first".into());
            }
            let e = m.sel_e.clone();
            ops::bevel_edges(&mut m, &e, p.f("inset"), p.u("level"), p.f("depth"));
        }
        Kind::VertBevel | Kind::VertExtrude => {
            if m.sel_v.is_empty() {
                return Err("Select one or more vertices first".into());
            }
            let v = m.sel_v.clone();
            if k == Kind::VertBevel {
                ops::bevel_verts(&mut m, &v, p.f("inset"));
            } else if p.f("inset") > 0.0 {
                ops::extrude_verts(&mut m, &v, p.f("inset"), p.f("shift"));
            }
        }
        Kind::VertMerge => {
            let v = m.work_verts(cx.mode);
            ops::merge_verts(&mut m, &v, p.f("dist"), p.b("keep"));
        }
        Kind::EdgeExtend => {
            if m.sel_e.is_empty() {
                return Err("Select one or more edges first".into());
            }
            let v = p.v3(POS);
            if v != Vec3::ZERO {
                let e = m.sel_e.clone();
                ops::extend_edges(&mut m, &e, |q| q + v);
            }
        }
        Kind::Slide => {
            if m.sel_count(if cx.mode == Mode::Edge { Mode::Edge } else { Mode::Vert }) == 0 {
                return Err("Select edges or vertices first".into());
            }
            ops::slide(&mut m, if cx.mode == Mode::Edge { Mode::Edge } else { Mode::Vert }, p.f("at"));
        }
        Kind::LoopSlice => {
            let e = slice_edges(&m, cx.mode);
            if e.is_empty() {
                return Err("Select an edge that crosses the loop you want to cut".into());
            }
            let (n, at) = (p.u("count").max(1), p.f("at"));
            let uniform = |i: usize| (i + 1) as f32 / (n + 1) as f32;
            let l: Vec<f32> = match p.u("mode") {
                2 => (0..n).map(uniform).collect(),
                1 if n == 1 => vec![at, 1.0 - at],
                // One cut goes where you put it; several keep their spacing and move together.
                1 => (0..n).map(|i| 0.5 + (uniform(i) - 0.5) * (at * 2.0).max(0.01)).collect(),
                _ => (0..n).map(|i| uniform(i) + at - 0.5).collect(),
            };
            let mut l: Vec<f32> = l.into_iter().map(|x| x.clamp(0.0005, 0.9995)).collect();
            l.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
            ops::loop_slice(&mut m, &e, &l);
        }
        Kind::Slice => {
            let (a, b, v) = (p.v3(CEN), p.v3(END), p.v3(DIR));
            ops::plane_slice(&mut m, &polys, a, (b - a).cross(v));
        }
        Kind::Julienne => {
            let verts: Vec<u32> = polys.iter().flat_map(|q| m.polys[*q as usize].v.clone()).collect();
            let (lo, hi) = m.bounds(&verts).unwrap_or_default();
            let whole = m.sel_p.is_empty();
            for a in 0..3 {
                let long = hi[a] - lo[a];
                let step = p.f(["wx", "wy", "wz"][a]);
                let at: Vec<f32> = if p.u("mode") == 0 {
                    let n = p.u(["nx", "ny", "nz"][a]);
                    (1..=n).map(|i| long * i as f32 / (n + 1) as f32).collect()
                } else if step > 0.0 {
                    // More than 512 cuts would only be a slip of the hand.
                    (1..=((long / step) as usize).min(512)).map(|i| step * i as f32).collect()
                } else {
                    vec![]
                };
                for x in at {
                    let mut o = lo;
                    o[a] = lo[a] + x + p.f(POS[a]);
                    if o[a] <= lo[a] || o[a] >= hi[a] {
                        continue;
                    }
                    let l = if whole { (0..m.polys.len() as u32).filter(|q| !m.polys[*q as usize].hidden).collect() } else { m.sel_p.clone() };
                    ops::plane_slice(&mut m, &l, o, Vec3::AXES[a]);
                }
            }
            m.sel_e.clear();
        }
        Kind::Mirror | Kind::Array | Kind::RadialArray => crate::dup::build(k, &mut m, p, cx)?,
        Kind::RadialSweep => {
            if m.sel_e.is_empty() && m.sel_p.is_empty() {
                return Err("Select edges or polygons to sweep first".into());
            }
            ops::radial_sweep(&mut m, cx.mode, p.u("sides"), ax, p.v3(CEN), p.f("start"), p.f("end"), p.f("offset"));
        }
        Kind::Bridge => ops::bridge(&mut m, cx.mode, p.u("segs"), p.i("twist"))?,
        _ => extra::run(k, &mut m, p, cx)?,
    }
    Ok(m)
}

/// Keeps the compiler honest about the module being used from commands too.
pub fn subdivide(m: &mut Mesh, how: subdiv::How) {
    let l = m.work_polys();
    subdiv::subdivide_mesh(m, &l, how);
}
