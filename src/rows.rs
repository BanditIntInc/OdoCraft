//! The Edit, Vertex, Edge, Polygon and Curve tabs: which rows they have, what the rows are called
//! there, and which rows hold more tools behind their corner.
use crate::app::*;
use crate::cmds::Ext;
use crate::deform::Row;
use crate::forms::Form as F;
use crate::shelf::LeftTab;
use crate::subdiv::How;
use crate::tools::Kind as K;

/// Curve conversions: from, to, name.
pub const RECAST: [(usize, usize, &str); 6] = [
    (0, 2, "Curve to B-Spline"), (0, 1, "Curve to Bezier"), (1, 0, "Bezier to Curve"), (1, 2, "Bezier to B-Spline"), (2, 1, "B-Spline to Bezier"), (2, 0, "B-Spline to Curve"),
];
/// Sides of the box around a mesh that its centre can go to.
pub const SIDES: [&str; 7] = ["Center", "Top", "Bottom", "Left", "Right", "Front", "Back"];

/// Tools that share a row, in the order of the corner menus.
pub fn shared() -> Vec<Vec<Cmd>> {
    use Cmd::{Tool as T, X};
    let p = Cmd::preset;
    vec![
        vec![T(K::Pen), T(K::TopoPen)],
        vec![T(K::PolyBevel), p("Shift"), p("Inset")],
        vec![T(K::Reduction), X(Ext::Detri)],
        vec![Cmd::Triple, X(Ext::Fan)],
        vec![Cmd::Collapse, X(Ext::CollapseAll)],
        vec![T(K::ScaleOffset), p("Scale Offset Detach")],
        vec![p("Open Curve Offset"), p("Open Curve Offset Trio")],
        vec![p("Closed Curve Offset"), p("Closed Curve Offset Trio")],
        (0..RECAST.len()).map(|i| X(Ext::Recast(i))).collect(),
    ]
}
/// Tabs that this file describes.
pub fn mine(t: LeftTab) -> bool {
    matches!(t, LeftTab::Edit | LeftTab::Vertex | LeftTab::Edge | LeftTab::Polygon | LeftTab::Curve)
}
/// The groups of a tab from top to bottom. A group without a name follows a plain line.
pub fn rows(t: LeftTab) -> Vec<(&'static str, Vec<Row>)> {
    use Row::*;
    // The first eleven or twelve shared rows belong to the Deform and Duplicate tabs.
    let s = |i: usize| Some(crate::deform::shared().len() - 9 + i);
    let t_ = |k| One(Cmd::Tool(k));
    let p = |n| One(Cmd::preset(n));
    let x = |e| One(Cmd::X(e));
    let f = |f| One(Cmd::X(Ext::Ask(f)));
    let c = One;
    match t {
        LeftTab::Edit => vec![
            ("Slice", vec![t_(K::Slice), t_(K::CurveSlice), t_(K::EdgeSlice), t_(K::PenSlice), t_(K::LoopSlice), t_(K::PrimSlice)]),
            ("Axis Slice", vec![t_(K::Julienne), p("Dicer"), p("Julienne by Distance")]),
            ("Center", vec![c(Cmd::Center(0)), c(Cmd::Center(1)), c(Cmd::Center(2)), c(Cmd::CenterAll)]),
            ("Subdivide", vec![c(Cmd::Subdivide(How::Sds)), c(Cmd::Subdivide(How::Flat)), c(Cmd::Subdivide(How::Smooth)), f(F::Subdivide), f(F::UnSub)]),
            ("", vec![f(F::Freeze)]),
            ("Booleans & Drill", vec![f(F::Boolean), f(F::Drill), f(F::AxisDrill), No("Curve Boolean...", "")]),
            ("Commands", vec![x(Ext::FixBlack), x(Ext::Zip), x(Ext::Redirect)]),
            ("", vec![f(F::Retopo), x(Ext::EdgeLock), x(Ext::EdgeFlow)]),
            ("", vec![No("Conditional Commands...", "")]),
        ],
        LeftTab::Vertex => vec![
            ("Tools", vec![t_(K::MakeVert)]),
            ("", vec![t_(K::VertBevel), t_(K::VertExtrude)]),
            ("", vec![t_(K::VertMerge), t_(K::Weld), t_(K::Tear)]),
            ("", vec![t_(K::Slide)]),
            ("Commands", vec![f(F::NewVert), c(Cmd::MakePoly)]),
            ("~", vec![x(Ext::ShowVerts)]),
            ("", vec![c(Cmd::SplitOff), f(F::SplitEdge), c(Cmd::Connect)]),
            ("", vec![f(F::SetPos), f(F::Align)]),
            ("", vec![f(F::Merge), f(F::JoinVert), c(Cmd::JoinAvg), c(Cmd::Collapse), c(Cmd::Remove), f(F::RemoveEdge)]),
            ("", vec![f(F::Reorder), No("Sync Index Order", "")]),
        ],
        LeftTab::Edge => vec![
            ("Tools", vec![t_(K::EdgeBevel), t_(K::EdgeExtrude), t_(K::EdgeExtend)]),
            ("", vec![t_(K::Bridge), t_(K::Slide), t_(K::EdgeRelax), p("Edge Chamfer")]),
            ("", vec![p("Add Loop"), c(Cmd::AddPoint)]),
            ("", vec![t_(K::Crease)]),
            ("Commands", vec![f(F::GrowQuads), f(F::FillQuads)]),
            ("", vec![f(F::SetPos)]),
            ("", vec![f(F::SplitEdge), No("Split Normals...", "")]),
            ("", vec![c(Cmd::Spin)]),
            ("", vec![f(F::JoinEdge), c(Cmd::JoinAvg), c(Cmd::Collapse), f(F::RemoveEdge)]),
            ("", vec![f(F::ToCurves), x(Ext::Unbevel), t_(K::SubdivEdges)]),
        ],
        LeftTab::Polygon => vec![
            ("Tools", vec![s(0)]),
            ("", vec![s(1), t_(K::Extrude), No("Chamfer Edit", "Edge Chamfer")]),
            ("", vec![t_(K::SmoothShift), t_(K::Thicken), t_(K::Spike), p("Poly Haul")]),
            ("", vec![t_(K::SketchExtrude), t_(K::Bridge)]),
            ("", vec![s(2)]),
            ("Commands", vec![c(Cmd::MakePoly)]),
            ("", vec![f(F::SetPos)]),
            ("", vec![c(Cmd::Connect), s(3), c(Cmd::Quadruple)]),
            ("", vec![x(Ext::SpinQuad), c(Cmd::Flip), c(Cmd::Unify)]),
            ("", vec![c(Cmd::MergePolys), c(Cmd::Remove), s(4), f(F::Unify)]),
            ("", vec![s(5), x(Ext::FlattenNgons)]),
            ("", vec![c(Cmd::Material), f(F::Part)]),
        ],
        LeftTab::Curve => vec![
            ("Tools", vec![t_(K::Bezier), t_(K::Curve), t_(K::BSpline), t_(K::Sketch), p("Retopo Sketch")]),
            ("", vec![t_(K::SolidSketch), t_(K::Tube), t_(K::Loft)]),
            ("", vec![t_(K::GuideMake)]),
            ("Commands", vec![No("Set Curves Color", ""), f(F::Freeze), x(Ext::Winding)]),
            ("", vec![x(Ext::CurveOpen), x(Ext::CurveClose), x(Ext::CurveFill), x(Ext::EdgesToCurves)]),
            ("", vec![s(6), s(7)]),
            ("", vec![s(8), No("Bezier Tangent", "")]),
        ],
        _ => vec![],
    }
}
/// Groups whose rows are low and mostly without a picture.
pub fn low(name: &str) -> bool {
    matches!(name, "Subdivide" | "Booleans & Drill" | "Commands")
}
/// Low rows that show a picture all the same.
pub fn pictured(c: Cmd) -> bool {
    use Ext::{Ask, FixBlack, FlattenNgons, Redirect, Zip};
    matches!(
        c,
        Cmd::Subdivide(_) | Cmd::Triple | Cmd::Tool(K::ScaleOffset) | Cmd::X(FixBlack | Zip | Redirect | FlattenNgons | Ask(F::Subdivide | F::UnSub | F::Boolean | F::Drill | F::AxisDrill | F::Merge))
    ) || c == Cmd::preset("Scale Offset Detach")
        || c == Cmd::X(Ext::Fan)
}
/// What a command is called on this tab, when that is not its full name.
pub fn shown(t: LeftTab, c: Cmd) -> Option<&'static str> {
    let ask = if let Cmd::X(Ext::Ask(f)) = c { Some(f) } else { None };
    Some(match (t, c) {
        (LeftTab::Edit, _) => match c {
            Cmd::Tool(K::Slice) => "Polygon Slice",
            Cmd::Tool(K::Julienne) => "Polygon Axis Slice",
            c if c == Cmd::preset("Julienne by Distance") => "Julienne",
            Cmd::Center(k) => ["X", "Y", "Z"][k.min(2)],
            Cmd::CenterAll => "All",
            Cmd::Subdivide(How::Sds) => "SDS Subdivide",
            Cmd::Subdivide(How::Flat) => "Faceted",
            Cmd::Subdivide(How::Smooth) => "Smooth",
            _ => match ask? {
                F::Subdivide => "Options...",
                F::UnSub => "UnSubdivide",
                F::Freeze => "Freeze...",
                F::Boolean => "Boolean...",
                F::Retopo => "Automatic Retopology",
                _ => return None,
            },
        },
        (LeftTab::Vertex, _) => match c {
            Cmd::Tool(K::MakeVert) => "Create",
            Cmd::Tool(K::VertBevel) => "Bevel",
            Cmd::Tool(K::VertExtrude) => "Extrude",
            Cmd::Tool(K::VertMerge) => "Merge",
            Cmd::SplitOff => "Split",
            _ => match ask? {
                F::NewVert => "New Vertex...",
                F::SplitEdge => "Split Edge...",
                F::SetPos => "Set Position...",
                F::Align => "Align...",
                F::Merge => "Merge...",
                F::JoinVert => "Join...",
                F::RemoveEdge => "Remove Edge...",
                F::Reorder => "Reorder Index",
                _ => return None,
            },
        },
        (LeftTab::Edge, _) => match c {
            Cmd::Tool(K::EdgeBevel) => "Bevel",
            Cmd::Tool(K::EdgeExtrude) => "Extrude",
            Cmd::Tool(K::EdgeExtend) => "Extend",
            Cmd::Tool(K::SubdivEdges) => "Edge Subdivide",
            Cmd::Spin => "Spin",
            _ => match ask? {
                F::SetPos => "Set Position...",
                F::SplitEdge => "Split...",
                F::JoinEdge => "Join...",
                F::RemoveEdge => "Remove...",
                F::ToCurves => "Edges To Curves",
                _ => return None,
            },
        },
        (LeftTab::Polygon, _) => match c {
            Cmd::Tool(K::PolyBevel) => "Bevel",
            Cmd::Tool(K::Reduction) => "Polygon Reduction",
            Cmd::Tool(K::ScaleOffset) => "Scale Offset...",
            Cmd::MakePoly => "Make",
            Cmd::Connect => "Split",
            Cmd::Unify => "Align",
            Cmd::MergePolys => "Merge",
            c if c == Cmd::preset("Scale Offset Detach") => "Scale Offset Detach...",
            _ => match ask? {
                F::SetPos => "Set Position...",
                F::Unify => "Unify...",
                F::Part => "Set Part...",
                _ => return None,
            },
        },
        (LeftTab::Curve, _) => match c {
            Cmd::Tool(K::GuideMake) => "Hair Guide",
            Cmd::X(Ext::CurveOpen) => "Make Open Curve",
            Cmd::X(Ext::CurveClose) => "Make Closed Curves",
            Cmd::X(Ext::CurveFill) => "Make Curve Fill",
            _ => match ask? {
                F::Freeze => "Freeze",
                _ => return None,
            },
        },
        _ => return None,
    })
}
