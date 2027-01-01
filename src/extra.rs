//! The second set of tools: drawing with points, cloning, cutting bodies, curves, repair.
use crate::mesh::*;
use crate::tools::*;
use crate::{curve, cut, more, ops, prims, sdf};
use glam::{Mat3, Vec3};

pub const PATHS: &[&str] = &["Straight", "Curve", "B-Spline", "Bezier"];
const SOLIDS: &[&str] = &["Cube", "Sphere", "Cylinder"];
const O: [&str; 3] = ["Offset X", "Offset Y", "Offset Z"];
const C: [&str; 3] = ["Center X", "Center Y", "Center Z"];
const P: [&str; 3] = ["Position X", "Position Y", "Position Z"];

/// Settings of the tools in this file.
pub fn defaults(k: Kind) -> Vec<Attr> {
    use Kind::*;
    let three = |key: [&'static str; 3], l: [&'static str; 3], v: Vec3| (0..3).map(|i| dist(key[i], l[i], v[i])).collect::<Vec<_>>();
    let size = |l: [&'static str; 3], v: Vec3| (0..3).map(|i| dmin(SCL[i], l[i], v[i], 0.0)).collect::<Vec<_>>();
    let make = || pick("as", "Make", 0, crate::dup::MAKE);
    let r = ["Radius X", "Radius Y", "Radius Z"];
    let mut v = vec![];
    match k {
        Ellipsoid => {
            v.extend(three(CEN, P, Vec3::ZERO));
            v.extend(size(r, Vec3::splat(0.5)));
            v.extend([int("sides", "Sides", 24, 3, 1024), int("segs", "Segments", 12, 2, 1024)]);
            v.extend([Attr { min: -0.9, max: 20.0, ..pct("btop", "Bulge Top", 1.0) }, Attr { min: -0.9, max: 20.0, ..pct("bside", "Bulge Side", 1.0) }, pick("axis", "Axis", 1, AXES)]);
        }
        Arc => {
            v.extend(three(CEN, P, Vec3::ZERO));
            v.extend(size(r, Vec3::splat(0.5)));
            v.extend([ang("start", "Start Angle", 0.0), ang("end", "End Angle", 270.0), int("sides", "Sides", 24, 2, 1024), pick("axis", "Axis", 1, AXES)]);
            v.push(pick("make", "Make", 0, &["Curve", "Polygon"]));
        }
        Text => {
            v.extend(three(CEN, P, Vec3::ZERO));
            v.extend([dmin("size", "Size", 1.0, 1e-4), dmin("depth", "Depth", 0.0, 0.0), pick("font", "Font", 0, curve::FONTS)]);
            v.extend([int("steps", "Curve Steps", 6, 1, 32), pick("axis", "Facing", 2, AXES)]);
        }
        Relax => v.extend([int("iter", "Iterations", 10, 0, 500), yes("lock", "Lock Boundary", true)]),
        RadialAlign => v.extend([
            pick("mode", "Mode", 0, &["Circle", "Arc", "N-Sided"]), int("side", "Side", 5, 3, 256), dmin("size", "Radius (0 = automatic)", 0.0, 0.0), ang("angle", "Start Angle", 0.0),
            Attr { min: 0.1, max: 359.0, ..ang("arc", "Central Angle", 90.0) }, yes("even", "Even Spacing", true), yes("flat", "Flatten", true), int("smooth", "Smoothing Iterations", 50, 0, 1000),
            Attr { min: 0.0, max: 1.0, ..pct("mix", "Weight", 1.0) },
        ]),
        QuickAlign => {
            v.extend([
                pick("tgt", "Target Mode", 0, &["Chosen Element", "Local Axis", "Origin"]), pick("sel", "Selection Mode", 0, &["Selection Island", "Mesh Island", "Total Selection"]),
                pick("mode", "Mode", 0, &["Position", "Orientation"]), pick("axis", "Along", 0, &["All Axes", "X", "Y", "Z"]), yes("conn", "Connected", false), yes("flat", "Flatten", false),
                yes("tcen", "Target as Center", false),
            ]);
            v.extend(three(CEN, ["Target X", "Target Y", "Target Z"], Vec3::ZERO));
            v.extend((0..3).map(|i| crate::tools::num(crate::align::NRM[i], ["Normal X", "Normal Y", "Normal Z"][i], Vec3::Y[i], -1.0, 1.0)));
        }
        GroundAlign => v.extend([
            pick("mode", "Mode", 0, &["Drop To Ground", "Drop To Origin", "Rotate To Ground"]), yes("conn", "Connected Geometry", true), yes("only", "By Selection", false),
        ]),
        LinearAlign => v.extend([
            pick("mode", "Mode", 0, &["Line", "Curve"]), yes("even", "Uniform", true), pct("len", "Align Length", 1.0), yes("flat", "Flatten", true), Attr { min: 0.0, max: 1.0, ..pct("mix", "Weight", 1.0) },
        ]),
        Flatten => v.push(Attr { min: 0.0, max: 1.0, ..pct("mix", "Strength", 1.0) }),
        SetPos => v.extend([pick("axis", "Axis", 1, AXES), dist("at", "Position", 0.0), yes("rel", "At Selection Center", false)]),
        ElementPush => v.push(dist("amount", "Distance", 0.0)),
        Pen => v.extend([
            pick("make", "Make", 0, &["Polygon", "Vertices", "Line Curve"]),
            dmin("width", "Wall Width (0 = off)", 0.0, 0.0),
            yes("flip", "Flip Polygon", false),
        ]),
        Curve | Bezier | BSpline => v.push(yes("closed", "Closed", false)),
        Sketch => v.extend([yes("closed", "Closed", false), int("every", "Points", 12, 2, 400), pick("make", "Make", 0, &["Curve", "B-Spline", "Bezier"])]),
        Tube | SolidSketch => v.extend([
            dmin("r0", "Start Radius", if k == Tube { 0.2 } else { 0.1 }, 1e-5),
            dmin("r1", "End Radius", if k == Tube { 0.2 } else { 0.1 }, 1e-5),
            int("sides", "Sides", if k == Tube { 12 } else { 4 }, 3, 256),
            int("segs", "Segments", if k == Tube { 10 } else { 8 }, 1, 1024),
            pick("path", "Path", if k == Tube { 1 } else { 2 }, PATHS),
            yes("closed", "Closed", false),
            yes("cap", "Cap Ends", true),
        ]),
        MakeVert | Weld | Ruler | Protractor => {}
        PenSlice => v.push(yes("closed", "Closed", false)),
        EdgeSlice => {}
        PenExtrude | SketchExtrude | CurveExtrude => {
            if k != CurveExtrude {
                v.push(pick("path", "Path", if k == PenExtrude { 0 } else { 2 }, PATHS));
            } else {
                v.push(pick("path", "Path", 1, PATHS));
            }
            v.extend([int("segs", "Steps", if k == PenExtrude { 1 } else if k == CurveExtrude { 24 } else { 12 }, 1, 1024), ang("twist", "Twist", 0.0), dmin("scale", "End Scale", 1.0, 0.0)]);
            v.last_mut().unwrap().unit = Unit::Pct;
        }
        TopoPen => v.push(yes("flip", "Flip Polygon", false)),
        MeshPaint => v.extend([
            dmin("width", "Spacing", 0.25, 1e-4), Attr { min: 0.0, ..pct("size", "Size", 1.0) }, Attr { min: 0.0, max: 1.0, ..pct("rand", "Random Size", 0.3) },
            yes("align", "Follow Surface", true), int("seed", "Seed", 1, 0, 99999), pick("as", "Make", 0, &crate::dup::MAKE[..3]),
        ]),
        Tack => {
            v.extend([yes("align", "Align", true), dist("offset", "Offset", 0.0)]);
            v.extend((0..3).map(|i| ang(ROT[i], ["Rotate X", "Rotate Y", "Rotate Z"][i], 0.0)));
            v.extend([Attr { min: 0.0, ..pct("size", "Size", 1.0) }, yes("conn", "Move Connected Vertices", true), yes("copy", "Copy Geometry", false)]);
        }
        Paste => {
            v.extend(three(CEN, C, Vec3::ZERO));
            v.extend((0..3).map(|i| pct(SCL[i], ["Size X", "Size Y", "Size Z"][i], 1.0)));
            v.extend((0..3).map(|i| Attr { min: -1.0, max: 1.0, ..pct(crate::dup::BIAS[i], ["Bias X", "Bias Y", "Bias Z"][i], if i == 1 { -1.0 } else { 0.0 }) }));
        }
        Skeleton => {}
        Clone => {
            v.push(int("count", "Count", 1, 0, 2048));
            v.extend(three(CEN, C, Vec3::ZERO));
            v.extend(three(POS, O, Vec3::ZERO));
            v.extend((0..3).map(|i| ang(ROT[i], ["Angle X", "Angle Y", "Angle Z"][i], 0.0)));
            v.extend([pct("scale", "Scale", 1.0), yes("between", "Between", false), make()]);
        }
        CurveClone => v.extend([pick("path", "Path", 1, PATHS), int("count", "Steps", 24, 1, 4096), yes("align", "Align to Path", true), yes("closed", "Closed", false), make()]),
        Scatter => {
            v.extend([int("count", "Count", 8, 1, 20000), int("seed", "Seed", 1, 0, 99999), pick("on", "Spread", 0, &["In a Box", "On the Surface"])]);
            v.extend(["jx", "jy", "jz"].into_iter().zip(["Range X", "Range Y", "Range Z"]).map(|(k, n)| dmin(k, n, 1.0, 0.0)));
            v.extend((0..3).map(|i| ang(ROT[i], ["Rotate X", "Rotate Y", "Rotate Z"][i], 0.0)));
            v.extend(three(CEN, C, Vec3::ZERO));
            v.extend([Attr { min: 0.0, max: 1.0, ..pct("rand", "Random Size", 0.0) }, yes("align", "Follow Surface", true), make()]);
        }
        Symmetrize => {
            v.push(pick("axis", "Axis", 0, AXES));
            v.extend([dist("at", "Center", 0.0), pick("side", "Keep Side", 0, &["Positive", "Negative"])]);
        }
        Boolean => v.push(pick("op", "Operation", 1, cut::OPS)),
        SolidDrill => v.push(pick("op", "Operation", 1, cut::DRILLS)),
        AxisDrill => v.extend([pick("op", "Operation", 1, cut::DRILLS), pick("axis", "Axis", 1, AXES)]),
        CurveSlice => v.push(pick("axis", "Axis", 1, AXES)),
        PrimSlice => {
            v.push(pick("shape", "Shape", 1, SOLIDS));
            v.extend(three(CEN, P, Vec3::ZERO));
            v.extend(size(r, Vec3::splat(0.5)));
            v.extend([int("sides", "Sides", 24, 3, 256), pick("axis", "Axis", 1, AXES)]);
        }
        Fusion => v.extend([
            pick("op", "Operation", 0, &["Union", "Subtract", "Intersect"]), dmin("round", "Strip Width", 0.05, 0.0), int("detail", "Mesh Density", 48, 8, 160),
        ]),
        EdgeExtrude => v.extend([dist("shift", "Extrude", 0.0), dmin("width", "Width", 0.05, 0.0)]),
        EdgeRelax => v.extend([Attr { min: 0.0, max: 1.0, ..pct("strength", "Strength", 0.5) }, int("iter", "Iterations", 10, 1, 500)]),
        Tear => v.push(dmin("inset", "Distance", 0.0, 0.0)),
        Spike => v.push(dist("shift", "Height", 0.0)),
        ScaleOffset => v.extend([pct("scale", "Scale", 1.0), dist("shift", "Offset", 0.0), yes("group", "Group Polygons", false), yes("detach", "Detach", false)]),
        Reduction => v.push(Attr { min: 0.001, max: 1.0, ..pct("keep", "Keep", 0.5) }),
        FillQuads => v.push(int("turn", "Rotate", 0, -512, 512)),
        GrowQuads => v.push(dmin("width", "Width (0 = automatic)", 0.0, 0.0)),
        SubdivEdges => v.push(int("count", "Parts", 2, 2, 512)),
        CurveOffset => v.extend([dist("shift", "Distance", 0.0), pick("of", "Curves", 0, &["All", "Open", "Closed"]), yes("trio", "Both Sides", false)]),
        Crease => v.push(Attr { min: -1.0, max: 1.0, ..pct("amount", "Weight", 0.0) }),
        GuideMake | GuideEdit | GuideTack => v = crate::hair::defaults(k),
        Loft => v.extend([int("across", "Points Along Curves", 12, 2, 512), int("segs", "Segments Between", 1, 1, 256)]),
        Retopo => v.extend([int("count", "Polygon Count", 2000, 24, 60000), ang("angle", "Keep Edges Above", 40.0)]),
        _ => {}
    }
    v
}

pub fn hint(k: Kind) -> &'static str {
    use Kind::*;
    match k {
        Text => "Click in the view to place the text; type the words above.",
        ElementPush => "Drag any point, edge or polygon to push it along its normal.",
        Pen => "Click to add points. Drag a point to move it. Shift+click starts the next polygon.",
        Curve | Bezier | BSpline => "Click to add points; click the first point to close the curve. Shift+click starts a new one.",
        Sketch | SolidSketch => "Draw freely with the left button. Shift+drag starts a new stroke.",
        Tube => "Click a path; the tube follows it. Click the first point to close it.",
        MakeVert => "Click to create vertices.",
        PenSlice => "Click a line across the model; it cuts along the view direction.",
        EdgeSlice => "Click from edge to edge on the model to cut between the points.",
        PenExtrude => "Select polygons or edges, then click the path they should follow.",
        SketchExtrude => "Select polygons or edges, then draw the path they should follow.",
        CurveExtrude => "Select polygons or edges, then click a path. Apply without a path follows a curve that is there already.",
        Ruler => "Click two points to measure the distance.",
        Protractor => "Click three points to measure the angle at the second one.",
        TopoPen => "Click four points on the background surface for each polygon. Drag a vertex to move it.",
        Weld => "Click a vertex, then the vertex it should join.",
        MeshPaint => "Drag over the surface: copies of the other mesh are painted onto it.",
        Tack => "Select the side to stick on, then click a surface: the part is set down there. Drag to slide it along.",
        Paste => "Click where the copied geometry should go; drag the middle to move it.",
        Skeleton => "Click to add joints, one after the other. Shift+click starts a new chain.",
        Clone => "Drag a handle to place the copies; raise Count for more.",
        CurveClone => "Click a path; the copies follow it. Apply without a path follows a curve that is there already.",
        Scatter => "Click in the view or press Apply: copies are strewn about, in a box or on the surface.",
        Boolean | SolidDrill | AxisDrill | Fusion => "Works with the other mesh, or with the selected separate part of this one. Press Apply.",
        CurveSlice => "Cuts along the curves of this mesh or another one. Press Apply.",
        PrimSlice => "Drag in the view to place the cutting shape.",
        GuideMake => "Click in the view: hairs to comb grow from the selected polygons. Drag sideways for the length, up for the bend.",
        GuideEdit => "Click in the view, drag sideways for the strength. Works on guides with selected points, or on all.",
        GuideTack => "Click in the view: the guides are set back onto the surface. Drag sideways to turn them.",
        Crease => "Drag sideways: the edges get a sharper or softer crease in the subdivision surface.",
        EdgeExtrude => "Drag left and right for the width, up and down for the height.",
        QuickAlign => "Click the part to align to; drag to choose one axis. Right button: turn to face the same way. Shift takes connected parts along, Ctrl flattens.",
        GroundAlign => "Click: set the mesh on the ground. Ctrl+click: on the origin. Right click: turn the selected side level first.",
        Relax | RadialAlign | LinearAlign | Flatten | SetPos | Symmetrize | FillQuads | GrowQuads | SubdivEdges | Loft | Retopo | EdgeRelax | Reduction => "Click in the view or press Apply.",
        _ => "Drag left and right in the view.",
    }
}

/// The path through clicked points, straight or curved.
pub fn path(p: &Params, pts: &[Vec3], closed: bool) -> Vec<Vec3> {
    if pts.len() < 2 {
        return pts.to_vec();
    }
    match p.u("path") {
        0 => {
            let mut l = pts.to_vec();
            if closed {
                l.push(l[0]);
            }
            l
        }
        1 => curve::line_points(pts, Line::Curve, closed, 16),
        3 => curve::line_points(&curve::handles(pts, closed), Line::Bezier, closed, 16),
        _ => curve::line_points(pts, Line::BSpline, closed, 16),
    }
}

/// First the curves of the mesh itself, then those of the other meshes.
pub fn rail(m: &Mesh, cx: &Cx) -> Result<Vec<Vec3>, String> {
    let own = m.work_curves().first().map(|c| curve::sample(m, &m.curves[*c], 24));
    own.or_else(|| cx.back.as_ref().and_then(|b| b.curves.first().map(|c| curve::sample(b, c, 24)))).ok_or("Click a path in the view, or draw a curve first".into())
}
/// The middle of the underside.
pub fn foot(m: &Mesh) -> Vec3 {
    let (a, b) = m.bounds_all().unwrap_or_default();
    Vec3::new((a.x + b.x) * 0.5, a.y, (a.z + b.z) * 0.5)
}
pub fn other(cx: &Cx) -> Result<Mesh, String> {
    match &cx.back {
        Some(b) if !b.polys.is_empty() => {
            let mut b = (**b).clone();
            solid(&mut b);
            Ok(b)
        }
        _ => Err("This needs a second mesh, or a selected separate part of this one".into()),
    }
}
fn solid(m: &mut Mesh) {
    if m.has_subd() {
        more::freeze(m, 2);
    }
}
/// The body being worked on and the body doing the work.
fn pair(m: &Mesh, cx: &Cx) -> Result<(Mesh, Mesh), String> {
    let mut m = m.clone();
    solid(&mut m);
    if !m.sel_p.is_empty() {
        let f = m.poly_flags(&m.sel_p);
        let (b, a): (Vec<_>, Vec<_>) = sdf::shells(&m).into_iter().partition(|s| s.iter().any(|p| f[*p as usize]));
        if !a.is_empty() {
            return Ok((ops::extract(&m, &a.concat()), ops::extract(&m, &b.concat())));
        }
    }
    Ok((m, other(cx)?))
}

/// New places for points, for the tools that align.
pub fn aligned(k: Kind, m: &Mesh, verts: &[u32], p: &Params, mode: Mode) -> Vec<(u32, Vec3)> {
    let l = match k {
        Kind::Relax => more::relax(m, verts, p.u("iter"), !p.b("lock"), true),
        Kind::RadialAlign => return crate::align::radial(m, verts, mode, p),
        Kind::LinearAlign => return crate::align::linear(m, verts, mode, p),
        Kind::Flatten => {
            let c = verts.iter().map(|v| m.pos[*v as usize]).sum::<Vec3>() / verts.len().max(1) as f32;
            let f = m.vert_flags(verts);
            let n: Vec3 = (0..m.polys.len()).filter(|q| m.polys[*q].v.iter().all(|v| f[*v as usize])).map(|q| m.normal(q) * m.area(q)).sum();
            // Points without polygons between them use the plane that fits them best.
            let n = n.try_normalize().unwrap_or_else(|| {
                let far = |o: Vec3| verts.iter().map(|v| m.pos[*v as usize]).max_by(|a, b| a.distance(o).total_cmp(&b.distance(o))).unwrap_or(o);
                let a = far(c);
                let side = verts.iter().map(|v| (a - c).cross(m.pos[*v as usize] - c)).max_by(|a, b| a.length().total_cmp(&b.length())).unwrap_or(Vec3::Y);
                side.normalize_or(Vec3::Y)
            });
            verts.iter().map(|v| (*v, m.pos[*v as usize] - n * (m.pos[*v as usize] - c).dot(n))).collect()
        }
        _ => {
            let a = p.u("axis");
            let mid = m.bounds(verts).map(|(a, b)| (a + b) * 0.5).unwrap_or_default()[a];
            verts
                .iter()
                .map(|v| {
                    let mut q = m.pos[*v as usize];
                    q[a] = if p.b("rel") { mid } else { p.f("at") };
                    (*v, q)
                })
                .collect()
        }
    };
    let mix = if p.has("mix") { p.f("mix") } else { 1.0 };
    l.into_iter().map(|(v, q)| (v, m.pos[v as usize].lerp(q, mix))).collect()
}

fn ellipsoid(p: &Params) -> Mesh {
    let (c, s, a) = (p.v3(CEN), p.v3(SCL), p.u("axis"));
    let mut m = prims::sphere(Vec3::ZERO, Vec3::ONE, a, p.u("sides"), p.u("segs"));
    let (et, es) = (1.0 / (1.0 + p.f("btop")), 1.0 / (1.0 + p.f("bside")));
    let pow = |x: f32, e: f32| x.signum() * x.abs().powf(e);
    let (u, w) = ((a + 1) % 3, (a + 2) % 3);
    for q in &mut m.pos {
        let h = q[a].clamp(-1.0, 1.0);
        let r = (1.0 - h * h).max(0.0).sqrt();
        let (x, y) = if r > 1e-6 { (q[u] / r, q[w] / r) } else { (0.0, 0.0) };
        let tidy = |v: f32| if v.abs() < 1e-6 { 0.0 } else { v };
        let r = pow(tidy(r), et);
        let mut o = Vec3::ZERO;
        o[a] = pow(tidy(h), et);
        o[u] = pow(tidy(x), es) * r;
        o[w] = pow(tidy(y), es) * r;
        *q = c + o * s;
    }
    m
}

/// Shapes that are drawn like primitives.
pub fn shape(k: Kind, p: &Params, text: &str) -> Mesh {
    let (c, s, a) = (p.v3(CEN), p.v3(SCL), p.u("axis"));
    match k {
        Kind::Ellipsoid => ellipsoid(p),
        Kind::Arc => {
            let n = p.u("sides");
            let (a0, a1) = (p.f("start").to_radians(), p.f("end").to_radians());
            let whole = ((a1 - a0).abs() - std::f32::consts::TAU).abs() < 1e-3;
            let (u, w) = ((a + 1) % 3, (a + 2) % 3);
            let mut pts: Vec<Vec3> = (0..if whole { n } else { n + 1 })
                .map(|i| a0 + (a1 - a0) * i as f32 / n as f32)
                .map(|t| {
                    let mut q = c;
                    // Counter-clockwise when looked at from the tip of the axis.
                    q[w] += s[w] * t.cos();
                    q[u] += s[u] * t.sin();
                    q
                })
                .collect();
            let mut m = Mesh::default();
            if p.u("make") == 0 {
                curve::add(&mut m, &pts, Line::Curve, whole);
            } else {
                if !whole {
                    pts.push(c);
                }
                let v: Vec<u32> = pts.iter().map(|q| m.add_vert(*q)).collect();
                m.add_poly(v, &Poly::default());
                if m.normal(0)[a] < 0.0 {
                    m.polys[0].v.reverse();
                }
            }
            m
        }
        Kind::Text => {
            let mut m = curve::text(text, p.u("font"), p.f("size"), p.f("depth"), p.u("steps"), Vec3::ZERO);
            let r = match a {
                0 => Mat3::from_rotation_y(std::f32::consts::FRAC_PI_2),
                1 => Mat3::from_rotation_x(-std::f32::consts::FRAC_PI_2),
                _ => Mat3::IDENTITY,
            };
            m.pos.iter_mut().for_each(|q| *q = r * *q + c);
            m
        }
        _ => Mesh::default(),
    }
}

/// The vertex at a place, or a new one.
fn vert_at(m: &mut Mesh, p: Vec3, tol: f32) -> u32 {
    match (0..m.pos.len()).min_by(|a, b| m.pos[*a].distance_squared(p).total_cmp(&m.pos[*b].distance_squared(p))) {
        Some(i) if m.pos[i].distance(p) <= tol => i as u32,
        _ => m.add_vert(p),
    }
}

fn pen(k: Kind, m: &mut Mesh, p: &Params, cx: &Cx) -> Result<(), String> {
    use Kind::*;
    let pts = &cx.pts;
    let n = pts.len();
    let closed = p.b("closed");
    let tol = m.bounds_all().map(|(a, b)| (b - a).length()).unwrap_or(1.0).max(1e-3) * 1e-5;
    let look = (Mat3::from_mat4(cx.view.mvp).transpose() * Vec3::Z).normalize_or(-Vec3::Y);
    match k {
        Pen => {
            if p.u("make") == 1 {
                pts.iter().for_each(|q| {
                    m.add_vert(*q);
                });
            } else if p.u("make") == 2 {
                if n > 1 {
                    let v: Vec<u32> = pts.iter().map(|q| m.add_vert(*q)).collect();
                    m.curves.push(crate::mesh::Curve { v, ..Default::default() });
                }
            } else if p.f("width") > 0.0 && n > 1 {
                // A wall: a strip of quads beside the drawn line.
                let up = newell(pts.iter().copied()).try_normalize().unwrap_or(look);
                let w = p.f("width");
                let side: Vec<Vec3> = (0..n)
                    .map(|i| {
                        let d = |a: usize, b: usize| (pts[b] - pts[a]).cross(up).normalize_or_zero();
                        let (a, b) = (d(i.max(1) - 1, i.max(1)), d(i.min(n - 2), i.min(n - 2) + 1));
                        let s = (a + b).normalize_or(a);
                        s * w / s.dot(a).max(0.25)
                    })
                    .collect();
                let v: Vec<(u32, u32)> = (0..n).map(|i| (m.add_vert(pts[i]), m.add_vert(pts[i] + side[i]))).collect();
                for q in v.windows(2) {
                    m.add_poly(vec![q[0].0, q[1].0, q[1].1, q[0].1], &cx.like);
                }
            } else {
                let v: Vec<u32> = pts.iter().map(|q| vert_at(m, *q, tol)).collect();
                let v = tidy_loop(&v);
                if v.len() > 2 {
                    let i = m.add_poly(v, &cx.like);
                    // Drawn polygons look at the person who draws them.
                    if (m.normal(i as usize).dot(look) > 0.0) != p.b("flip") {
                        m.polys[i as usize].v.reverse();
                    }
                }
            }
        }
        Curve | Bezier | BSpline if n > 1 => {
            let kind = if k == Curve { Line::Curve } else if k == Bezier { Line::Bezier } else { Line::BSpline };
            curve::add(m, pts, kind, closed && n > 2);
        }
        Sketch if n > 1 => {
            let l = curve::even(pts, p.u("every"));
            curve::add(m, &l, [Line::Curve, Line::BSpline, Line::Bezier][p.u("make")], closed);
        }
        Tube | SolidSketch if n > 1 => {
            let l = path(p, pts, closed && n > 2);
            let l = if p.u("path") == 0 && p.u("segs") < n { l } else { curve::even(&l, p.u("segs") + 1) };
            let shut = closed && n > 2;
            let l = if shut { l[..l.len() - 1].to_vec() } else { l };
            let mut t = curve::tube(&l, shut, (p.f("r0"), p.f("r1")), p.u("sides"), p.b("cap"));
            t.polys.iter_mut().for_each(|q| {
                q.mat = cx.like.mat;
                q.subd = k == SolidSketch;
            });
            m.append(&t);
        }
        MakeVert => pts.iter().for_each(|q| {
            m.add_vert(*q);
        }),
        PenSlice if n > 1 => {
            let mut l = pts.clone();
            if closed && n > 2 {
                l.push(l[0]);
            }
            let reach = m.bounds_all().map(|(a, b)| (b - a).length()).unwrap_or(1.0) * 4.0 + l[0].length();
            let list = m.work_polys();
            *m = cut::knife(m, &list, cut::curtain(&l, look, reach))?;
        }
        EdgeSlice if n > 1 => {
            for w in pts.windows(2) {
                let blade = cut::Blade::new(m);
                let near = |q: Vec3| blade.bvh.closest(q, f32::INFINITY).map(|c| blade.normal(c.1)).unwrap_or(Vec3::Y);
                let up = (near(w[0]) + near(w[1])).normalize_or(-look);
                let d = w[1] - w[0];
                let len = d.length();
                if len < tol {
                    continue;
                }
                // The cut reaches a hair past both points so that it surely meets the edges.
                let l = [w[0] - d * 1e-4, w[1] + d * 1e-4];
                let list: Vec<u32> = m.work_polys().into_iter().filter(|q| m.normal(*q as usize).dot(up) > 0.0).collect();
                *m = cut::knife(m, &list, cut::curtain(&l, up, len))?;
            }
        }
        PenExtrude | SketchExtrude | CurveExtrude if n > 0 => {
            let polys = m.work_polys();
            let start = if m.sel_p.is_empty() && m.sel_e.is_empty() {
                return Err("Select polygons or edges to extrude first".into());
            } else if cx.mode.comp() == Mode::Edge {
                m.bounds(&m.sel_as_verts(Mode::Edge)).map(|(a, b)| (a + b) * 0.5).unwrap_or_default()
            } else {
                polys.iter().map(|q| m.poly_center(*q as usize)).sum::<Vec3>() / polys.len().max(1) as f32
            };
            let mut l = vec![start];
            l.extend(pts);
            let l = path(p, &l, false);
            let l = if p.u("path") == 0 && p.u("segs") <= n { l } else { curve::even(&l, p.u("segs") + 1) };
            curve::path_extrude(m, cx.mode, &l, p.f("twist"), p.f("scale"))?;
        }
        TopoPen => {
            for q in pts.chunks(4).filter(|q| q.len() == 4) {
                let v: Vec<u32> = q.iter().map(|q| vert_at(m, *q, tol)).collect();
                let v = tidy_loop(&v);
                if v.len() > 2 {
                    let i = m.add_poly(v, &cx.like) as usize;
                    if (m.normal(i).dot(look) > 0.0) != p.b("flip") {
                        m.polys[i].v.reverse();
                    }
                }
            }
        }
        Weld => {
            for q in pts.chunks(2).filter(|q| q.len() == 2) {
                let near = |q: Vec3| (0..m.pos.len()).min_by(|a, b| m.pos[*a].distance_squared(q).total_cmp(&m.pos[*b].distance_squared(q)));
                let (Some(a), Some(b)) = (near(q[0]), near(q[1])) else { continue };
                if a != b {
                    let mut map: Vec<u32> = (0..m.pos.len() as u32).collect();
                    map[a] = b as u32;
                    m.weld(&map, false);
                }
            }
        }
        MeshPaint if n > 0 => crate::dup::build(k, m, p, cx)?,
        CurveClone => crate::dup::build(k, m, p, cx)?,
        Tack => crate::dup::tack(m, p, cx)?,
        CurveExtrude => {
            if m.sel_p.is_empty() && m.sel_e.is_empty() {
                return Err("Select polygons or edges to extrude first".into());
            }
            let l = curve::even(&rail(m, cx)?, p.u("segs") + 1);
            curve::path_extrude(m, cx.mode, &l, p.f("twist"), p.f("scale"))?;
        }
        _ => {}
    }
    Ok(())
}

/// Runs one of the tools of this file on `m`.
pub fn run(k: Kind, m: &mut Mesh, p: &Params, cx: &Cx) -> Result<(), String> {
    use Kind::*;
    if k.is_pen() {
        return pen(k, m, p, cx);
    }
    let polys = m.work_polys();
    let need_edges = |m: &Mesh| if m.sel_e.is_empty() { Err("Select one or more edges first".to_string()) } else { Ok(m.sel_e.clone()) };
    match k {
        Text => {
            let mut t = shape(k, p, &cx.text);
            if t.polys.is_empty() {
                return Err("Type some letters first".into());
            }
            t.polys.iter_mut().for_each(|q| q.mat = cx.like.mat);
            m.append(&t);
            m.clear_sel();
        }
        Clone | Scatter => crate::dup::build(k, m, p, cx)?,
        GuideMake | GuideEdit | GuideTack => crate::hair::run(k, m, p, cx)?,
        Paste => crate::dup::paste(m, p, cx)?,
        Symmetrize => more::symmetrize(m, p.u("axis"), p.f("at"), p.u("side") == 0),
        Boolean => {
            let (a, b) = pair(m, cx)?;
            *m = cut::boolean(&a, &b, p.u("op"))?;
        }
        SolidDrill | AxisDrill => {
            let (a, mut b) = pair(m, cx)?;
            if k == AxisDrill {
                let (lo, hi) = a.bounds_all().unwrap_or_default();
                let reach = ((hi - lo).length() + b.bounds_all().map(|(a, b)| a.abs().max(b.abs()).length()).unwrap_or(0.0)) * 2.0 + 1.0;
                let dir = Vec3::AXES[p.u("axis")];
                let l: Vec<u32> = (0..b.polys.len() as u32).filter(|q| b.normal(*q as usize).dot(dir) > 0.1).collect();
                let l = if l.is_empty() { (0..b.polys.len() as u32).collect() } else { l };
                b = cut::prism(&b, &l, dir, reach);
            }
            let l = a.work_polys();
            *m = cut::drill(&a, &l, &b, p.u("op"), cx.like.mat)?;
        }
        CurveSlice => {
            solid(m);
            let dir = Vec3::AXES[p.u("axis")];
            let mut lines: Vec<Vec<Vec3>> = m.work_curves().iter().map(|c| curve::sample(m, &m.curves[*c], 16)).collect();
            if lines.is_empty()
                && let Some(b) = &cx.back
            {
                lines = b.curves.iter().map(|c| curve::sample(b, c, 16)).collect();
            }
            if lines.is_empty() {
                return Err("Draw a curve first, in this mesh or another one".into());
            }
            let reach = m.bounds_all().map(|(a, b)| a.abs().max(b.abs()).length()).unwrap_or(1.0) * 2.0 + lines.iter().flatten().map(|q| q.length()).fold(0.0, f32::max) + 1.0;
            // Finely sampled curves are straight for most of their way; every piece less makes the cut much lighter.
            let fine = m.bounds_all().map_or(1.0, |(a, b)| a.distance(b)) * 1e-4;
            let sheets = lines.iter().flat_map(|l| cut::curtain(&cut::lean(l, fine), dir, reach)).collect();
            let l = m.work_polys();
            *m = cut::knife(m, &l, sheets)?;
        }
        PrimSlice => {
            solid(m);
            let (c, s, a) = (p.v3(CEN), p.v3(SCL), p.u("axis"));
            if s.min_element() <= 0.0 {
                return Ok(());
            }
            let b = match p.u("shape") {
                0 => prims::cube(c, s * 2.0, [1; 3], 0.0, 1),
                1 => prims::sphere(c, s, a, p.u("sides"), (p.u("sides") / 2).max(2)),
                _ => prims::cylinder(c, s, a, p.u("sides"), 1, (true, true), 0.0),
            };
            let l = m.work_polys();
            *m = cut::knife(m, &l, cut::Blade::new(&b).tris)?;
        }
        Fusion => {
            let (a, b) = pair(m, cx)?;
            *m = sdf::fuse(&a, &b, p.u("op"), p.f("round"), p.u("detail"))?;
        }
        EdgeExtrude => {
            let e = need_edges(m)?;
            if p.f("width") > 0.0 {
                more::edge_extrude(m, &e, p.f("width"), p.f("shift"));
            }
        }
        EdgeRelax => {
            let e = need_edges(m)?;
            more::edge_relax(m, &e, p.f("strength"), p.u("iter"));
        }
        SubdivEdges => {
            let e = need_edges(m)?;
            more::cut_edges(m, &e, p.u("count"));
        }
        Tear => {
            if m.sel_v.is_empty() {
                return Err("Select one or more vertices first".into());
            }
            let v = m.sel_v.clone();
            more::tear(m, &v, p.f("inset"));
        }
        Spike => {
            if p.f("shift") != 0.0 {
                more::spike(m, &polys, p.f("shift"));
            }
        }
        ScaleOffset => more::scale_offset(m, &polys, p.f("scale"), p.f("shift"), p.b("group"), p.b("detach")),
        Reduction => {
            solid(m);
            more::reduce(m, p.f("keep"))?;
        }
        FillQuads => more::fill_quads(m, cx.mode, p.i("turn"), false)?,
        GrowQuads => {
            let e = m.sel_e.clone();
            if more::grow_quads(m, &e, p.f("width")) == 0 {
                return Err("Select edges at an open border first".into());
            }
        }
        CurveOffset => {
            let of = p.u("of");
            let l: Vec<usize> = m.work_curves().into_iter().filter(|c| of == 0 || m.curves[*c].closed == (of == 2)).collect();
            if l.is_empty() {
                return Err(["There is no curve here yet", "There is no open curve here", "There is no closed curve here"][of.min(2)].into());
            }
            if p.f("shift") != 0.0 {
                curve::offset(m, &l, p.f("shift"));
                if p.b("trio") {
                    curve::offset(m, &l, -p.f("shift"));
                }
            }
        }
        Crease => {
            for e in need_edges(m)? {
                let w = (m.crease.get(&e).copied().unwrap_or(0.0) + p.f("amount")).clamp(0.0, 1.0);
                if w > 0.0 {
                    m.crease.insert(e, w);
                } else {
                    m.crease.remove(&e);
                }
            }
        }
        Loft => {
            let l = m.work_curves();
            if l.len() < 2 {
                return Err("Draw two or more curves first; the patch joins them in order".into());
            }
            curve::loft(m, &l, p.u("across"), p.u("segs"), &cx.like)?;
        }
        Retopo => {
            solid(m);
            *m = sdf::retopo(m, p.u("count"), p.f("angle"))?;
        }
        _ => {}
    }
    Ok(())
}

/// Ready-made settings of other tools, as the original offers them under their own names.
pub struct Preset {
    pub name: &'static str,
    pub kind: Kind,
    pub set: &'static [(&'static str, f32)],
    pub fall: Fall,
    pub about: &'static str,
}
const fn preset(name: &'static str, kind: Kind, set: &'static [(&'static str, f32)], fall: Fall, about: &'static str) -> Preset {
    Preset { name, kind, set, fall, about }
}
pub const PRESETS: &[Preset] = &[
    preset("Twist", Kind::Rotate, &[], Fall::Linear, "Turns more and more along a line"),
    preset("Shear", Kind::Move, &[], Fall::Linear, "Moves more and more along a line"),
    preset("Taper", Kind::Scale, &[], Fall::Linear, "Sizes more and more along a line"),
    preset("Bulge", Kind::Scale, &[], Fall::Radial, "Swells or pinches with a round, soft falloff"),
    preset("Vortex", Kind::Rotate, &[], Fall::Cylinder, "Turns with a cylinder falloff"),
    preset("Swirl", Kind::Rotate, &[], Fall::Radial, "Turns with a round falloff"),
    preset("Flare", Kind::Push, &[], Fall::Linear, "Pushes outward along a line"),
    preset("Soft Move", Kind::Move, &[], Fall::Radial, "Moves with a round falloff"),
    preset("Soft Selection Move", Kind::Move, &[], Fall::Soft, "The surroundings of the selection follow"),
    preset("Soft Selection Rotate", Kind::Rotate, &[], Fall::Soft, "The surroundings of the selection follow"),
    preset("Soft Selection Scale", Kind::Scale, &[], Fall::Soft, "The surroundings of the selection follow"),
    preset("Soft Selection Transform", Kind::Transform, &[], Fall::Soft, "The surroundings of the selection follow"),
    preset("Flex", Kind::Transform, &[], Fall::Selection, "Moves a selection; the next rows of points follow"),
    preset("Shift", Kind::PolyBevel, &[("group", 1.0)], Fall::None, "Bevel along the normal, polygons together"),
    preset("Inset", Kind::PolyBevel, &[("group", 1.0)], Fall::None, "Bevel sideways, polygons together"),
    preset("Poly Haul", Kind::Extrude, &[("group", 1.0)], Fall::None, "Pull polygons out of the surface"),
    preset("Edge Chamfer", Kind::EdgeBevel, &[("level", 0.0)], Fall::None, "Flat edge bevel"),
    preset("Rounded Edge", Kind::EdgeBevel, &[("level", 3.0)], Fall::None, "Edge bevel with a round profile"),
    preset("Add Loop", Kind::LoopSlice, &[], Fall::None, "One new loop across the picked edge"),
    preset("Uniform Loops", Kind::LoopSlice, &[("mode", 2.0), ("count", 3.0)], Fall::None, "Several evenly spaced loops"),
    preset("Bezier Extrude", Kind::PenExtrude, &[("path", 3.0), ("segs", 24.0)], Fall::None, "Extrude along a clicked path with handles"),
    preset("B-Spline Extrude", Kind::PenExtrude, &[("path", 2.0), ("segs", 24.0)], Fall::None, "Extrude along a soft clicked path"),
    preset("Instance Clone", Kind::Clone, &[("as", 1.0)], Fall::None, "Copies as instances: they follow every change of the original"),
    preset("Replica Clone", Kind::Clone, &[("as", 2.0)], Fall::None, "One replicator item that shows all the copies"),
    preset("Curve Instance", Kind::CurveClone, &[("as", 1.0)], Fall::None, "Copies as instances: they follow every change of the original"),
    preset("Curve Replica", Kind::CurveClone, &[("as", 2.0)], Fall::None, "One replicator item that shows all the copies"),
    preset("Curve Transform", Kind::CurveClone, &[("as", 3.0)], Fall::None, "Moves the separate parts or selected items to the places, instead of copying"),
    preset("Bezier Clone", Kind::CurveClone, &[("path", 3.0)], Fall::None, "Copies along a clicked path"),
    preset("Bezier Instance", Kind::CurveClone, &[("as", 1.0), ("path", 3.0)], Fall::None, "Copies as instances: they follow every change of the original"),
    preset("Bezier Replica", Kind::CurveClone, &[("as", 2.0), ("path", 3.0)], Fall::None, "One replicator item that shows all the copies"),
    preset("Bezier Transform", Kind::CurveClone, &[("as", 3.0), ("path", 3.0)], Fall::None, "Moves the separate parts or selected items to the places, instead of copying"),
    preset("B-Spline Clone", Kind::CurveClone, &[("path", 2.0)], Fall::None, "Copies along a clicked path"),
    preset("B-Spline Instance", Kind::CurveClone, &[("as", 1.0), ("path", 2.0)], Fall::None, "Copies as instances: they follow every change of the original"),
    preset("B-Spline Replica", Kind::CurveClone, &[("as", 2.0), ("path", 2.0)], Fall::None, "One replicator item that shows all the copies"),
    preset("B-Spline Transform", Kind::CurveClone, &[("as", 3.0), ("path", 2.0)], Fall::None, "Moves the separate parts or selected items to the places, instead of copying"),
    preset("Pen Clone", Kind::CurveClone, &[("path", 0.0)], Fall::None, "Copies along a clicked path"),
    preset("Pen Instance", Kind::CurveClone, &[("as", 1.0), ("path", 0.0)], Fall::None, "Copies as instances: they follow every change of the original"),
    preset("Pen Replicate", Kind::CurveClone, &[("as", 2.0), ("path", 0.0)], Fall::None, "One replicator item that shows all the copies"),
    preset("Transform Pen", Kind::CurveClone, &[("as", 3.0), ("path", 0.0)], Fall::None, "Moves the separate parts or selected items to the places, instead of copying"),
    preset("Instance Scatter", Kind::Scatter, &[("as", 1.0)], Fall::None, "Copies as instances: they follow every change of the original"),
    preset("Replica Scatter", Kind::Scatter, &[("as", 2.0)], Fall::None, "One replicator item that shows all the copies"),
    preset("Transform Scatter", Kind::Scatter, &[("as", 3.0)], Fall::None, "Moves the separate parts or selected items to the places, instead of copying"),
    preset("Instance Array", Kind::Array, &[("as", 1.0)], Fall::None, "Copies as instances: they follow every change of the original"),
    preset("Replica Array", Kind::Array, &[("as", 2.0)], Fall::None, "One replicator item that shows all the copies"),
    preset("Transform Array", Kind::Array, &[("as", 3.0)], Fall::None, "Moves the separate parts or selected items to the places, instead of copying"),
    preset("Instance Radial Array", Kind::RadialArray, &[("as", 1.0)], Fall::None, "Copies as instances: they follow every change of the original"),
    preset("Replica Radial Array", Kind::RadialArray, &[("as", 2.0)], Fall::None, "One replicator item that shows all the copies"),
    preset("Transform Radial Array", Kind::RadialArray, &[("as", 3.0)], Fall::None, "Moves the separate parts or selected items to the places, instead of copying"),
    preset("Instance Mirror", Kind::Mirror, &[("as", 1.0)], Fall::None, "Copies as instances: they follow every change of the original"),
    preset("Replica Mirror", Kind::Mirror, &[("as", 2.0)], Fall::None, "One replicator item that shows all the copies"),
    preset("Mesh Paint Instance", Kind::MeshPaint, &[("as", 1.0)], Fall::None, "Copies as instances: they follow every change of the original"),
    preset("Mesh Paint Replica", Kind::MeshPaint, &[("as", 2.0)], Fall::None, "One replicator item that shows all the copies"),
    preset("Fusion Union", Kind::Fusion, &[("op", 0.0)], Fall::None, "Melts two bodies together with a rounded seam"),
    preset("Fusion Subtract", Kind::Fusion, &[("op", 1.0)], Fall::None, "Cuts one body out of the other with a rounded seam"),
    preset("Fusion Intersect", Kind::Fusion, &[("op", 2.0)], Fall::None, "Keeps only what both bodies share, with a rounded seam"),
    preset("Boolean Union", Kind::Boolean, &[("op", 0.0)], Fall::None, "Joins two bodies with a sharp seam"),
    preset("Boolean Subtract", Kind::Boolean, &[("op", 1.0)], Fall::None, "Cuts one body out of the other"),
    preset("Boolean Intersect", Kind::Boolean, &[("op", 2.0)], Fall::None, "Keeps only what both bodies share"),
    preset("Boolean Add", Kind::Boolean, &[("op", 3.0)], Fall::None, "Both bodies stay and share the cut"),
    preset("Dicer", Kind::Julienne, &[("nx", 8.0), ("ny", 8.0), ("nz", 8.0)], Fall::None, "Cuts along all three axes, like dice"),
    preset("Julienne by Distance", Kind::Julienne, &[("mode", 1.0)], Fall::None, "Cuts at a fixed distance, as many times as fit"),
    preset("Scale Offset Detach", Kind::ScaleOffset, &[("detach", 1.0)], Fall::None, "Sizes and shifts polygons and cuts them off their neighbours"),
    preset("Open Curve Offset", Kind::CurveOffset, &[("of", 1.0)], Fall::None, "A second curve beside every open curve"),
    preset("Open Curve Offset Trio", Kind::CurveOffset, &[("of", 1.0), ("trio", 1.0)], Fall::None, "A new curve on both sides of every open curve"),
    preset("Closed Curve Offset", Kind::CurveOffset, &[("of", 2.0)], Fall::None, "A second curve inside or around every closed curve"),
    preset("Closed Curve Offset Trio", Kind::CurveOffset, &[("of", 2.0), ("trio", 1.0)], Fall::None, "A new curve inside and around every closed curve"),
    preset("Stencil", Kind::SolidDrill, &[("op", 3.0)], Fall::None, "Marks the shape of one body on the other"),
    preset("Retopo Sketch", Kind::Sketch, &[], Fall::None, "Draws a curve on the background surface"),
    preset("Align X", Kind::SetPos, &[("axis", 0.0), ("rel", 1.0)], Fall::None, "Puts the selection in one plane"),
    preset("Align Y", Kind::SetPos, &[("axis", 1.0), ("rel", 1.0)], Fall::None, "Puts the selection in one plane"),
    preset("Align Z", Kind::SetPos, &[("axis", 2.0), ("rel", 1.0)], Fall::None, "Puts the selection in one plane"),
];
