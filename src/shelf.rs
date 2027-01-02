//! The shelves along the top, the tabs down the side, and what each of them shows.
use crate::anim::{CHANS, LinkKind};
use crate::app::*;
use crate::cmds::Ext;
use crate::forms::Form;
use crate::mesh::Mode;
use crate::paint::Brush;
use crate::render::Job;
use crate::scene::*;
use crate::tools::*;
use crate::ui::*;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, vec2};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shelf {
    Odo,
    Model,
    Uv,
    Topology,
    Paint,
    Setup,
    Animate,
    Render,
    Scripting,
    Vr,
    Octane,
    /// These two are toolboxes without a shelf of their own.
    Game,
    Workbench,
}
impl Shelf {
    pub const ALL: [Shelf; 11] =
        [Shelf::Odo, Shelf::Model, Shelf::Uv, Shelf::Topology, Shelf::Paint, Shelf::Setup, Shelf::Animate, Shelf::Render, Shelf::Scripting, Shelf::Vr, Shelf::Octane];
    pub fn label(self) -> &'static str {
        match self {
            Shelf::Odo => "Odo",
            Shelf::Model => "Model",
            Shelf::Uv => "UV",
            Shelf::Topology => "Topology",
            Shelf::Paint => "Paint",
            Shelf::Setup => "Setup",
            Shelf::Animate => "Animate",
            Shelf::Render => "Render",
            Shelf::Scripting => "Scripting",
            Shelf::Vr => "VR",
            Shelf::Octane => "OctaneRender",
            Shelf::Game => "Game",
            Shelf::Workbench => "Workbench",
        }
    }
    /// The side tabs of its toolbox.
    pub fn tabs(self) -> &'static [LeftTab] {
        use LeftTab::*;
        match self {
            Shelf::Odo | Shelf::Model | Shelf::Render | Shelf::Scripting | Shelf::Vr => &LeftTab::TEN,
            Shelf::Uv => &[Uv],
            Shelf::Topology => &[Topology],
            Shelf::Paint => &[Sculpt, Paint, Hair, Weights, Particle, Utilities],
            Shelf::Setup => &[Setup, Constraints, Ik, Deformers, Weighting, Controls, Dynamics, Particles, Rename],
            Shelf::Animate => &[Animate],
            Shelf::Octane => &[Octane, Create, Select, Polygon],
            Shelf::Game => &[VertexMap, Baking, Presets],
            Shelf::Workbench => &[Workbench],
        }
    }
    /// These arrangements have no toolbox beside the view.
    pub fn boxless(self) -> bool {
        matches!(self, Shelf::Animate | Shelf::Render | Shelf::Scripting | Shelf::Vr)
    }
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum LeftTab {
    Create,
    Select,
    Deform,
    Duplicate,
    Edit,
    Vertex,
    Edge,
    Polygon,
    Curve,
    Fusion,
    Uv,
    Topology,
    Sculpt,
    Paint,
    Hair,
    Weights,
    Particle,
    Utilities,
    Setup,
    Constraints,
    Ik,
    Deformers,
    Weighting,
    Controls,
    Dynamics,
    Particles,
    Rename,
    Animate,
    VertexMap,
    Baking,
    Presets,
    Workbench,
    Octane,
}
impl LeftTab {
    const TEN: [LeftTab; 10] = {
        use LeftTab::*;
        [Create, Select, Deform, Duplicate, Edit, Vertex, Edge, Polygon, Curve, Fusion]
    };
    pub const ALL: [LeftTab; 33] = {
        use LeftTab::*;
        [
            Create, Select, Deform, Duplicate, Edit, Vertex, Edge, Polygon, Curve, Fusion, Uv, Topology, Sculpt, Paint, Hair, Weights, Particle, Utilities, Setup, Constraints, Ik, Deformers, Weighting, Controls, Dynamics,
            Particles, Rename, Animate, VertexMap, Baking, Presets, Workbench, Octane,
        ]
    };
    pub fn label(self) -> String {
        match self {
            LeftTab::Uv => "UV",
            LeftTab::Sculpt => "Sculpt Tools",
            LeftTab::Paint => "Paint Tools",
            LeftTab::Hair => "Hair Tools",
            LeftTab::Weights => "Vertex Map Tools",
            LeftTab::Particle => "Particle Tools",
            LeftTab::Ik => "Inverse Kinematics",
            LeftTab::Rename => "Rename Properties",
            LeftTab::Animate => "Animate Tools",
            LeftTab::VertexMap => "Vertex Map",
            t => return format!("{t:?}"),
        }
        .into()
    }
}

/// The buttons of one side tab, in groups.
pub fn buttons(t: LeftTab) -> Vec<(&'static str, Vec<Cmd>)> {
    use Cmd::{Tool as T, X};
    use Kind as K;
    match t {
        LeftTab::Create => vec![
            ("", vec![T(K::Transform), T(K::Move), T(K::Rotate), T(K::Scale), X(Ext::Ask(Form::Cleanup)), Cmd::NewMesh]),
            ("Primitives", vec![T(K::Cube), T(K::Sphere), T(K::Ellipsoid), T(K::Cone), T(K::Torus), T(K::Cylinder), T(K::Capsule), T(K::Text)]),
            ("Draw", vec![T(K::Tube), T(K::Arc), T(K::TopoPen), T(K::Pen), T(K::Curve), T(K::Bezier), T(K::BSpline), T(K::Sketch), T(K::Loft)]),
            ("Edit", vec![Cmd::Cut, Cmd::Copy, Cmd::Paste, Cmd::Duplicate, X(Ext::UnmergeMeshes), X(Ext::MergeMeshes)]),
            ("Align", vec![T(K::QuickAlign), T(K::GroundAlign)]),
            ("Place", vec![T(K::MeshPaint), T(K::Tack)]),
            ("Measure", vec![T(K::Ruler), T(K::Protractor), X(Ext::Dims), X(Ext::RulerSel)]),
        ],
        LeftTab::Select => crate::select::blocks().into_iter().map(|l| ("", l)).collect(),
        LeftTab::Deform => crate::deform::all(),
        LeftTab::Duplicate => crate::dup::rows().into_iter().map(|(n, l)| (n, crate::deform::flat(l))).collect(),
        LeftTab::Edit | LeftTab::Vertex | LeftTab::Edge | LeftTab::Polygon | LeftTab::Curve => {
            crate::rows::rows(t).into_iter().map(|(n, l)| (n, crate::deform::flat(l))).filter(|g| !g.1.is_empty()).collect()
        }
        t => vec![("", crate::kits::commands(t))],
    }
}

/// A picture that keeps up with the scene.
pub struct Live {
    pub key: u64,
    pub job: Job,
    pub tex: Option<(u32, egui::TextureHandle)>,
    pub secs: Option<u64>,
}
impl Live {
    /// Seconds it has been running, or ran until it was finished.
    pub fn took(&mut self, end: bool) -> u64 {
        let t = self.job.began.elapsed().as_secs();
        if end { *self.secs.get_or_insert(t) } else { t }
    }
}

impl App {
    pub fn go_shelf(&mut self, s: Shelf) {
        if s == self.shelf {
            if self.kit != s {
                self.old_kit = std::mem::replace(&mut self.kit, s);
                self.go_tab(s.tabs()[0]);
            }
            return;
        }
        self.shelf = s;
        if self.kit != s {
            self.old_kit = std::mem::replace(&mut self.kit, s);
        }
        self.show_uv = s == Shelf::Uv;
        self.preview = s == Shelf::Octane;
        // The preview of the Render layout waits until it is started.
        self.live_on = s != Shelf::Render;
        self.desk.deck.open[5] = false;
        if s == Shelf::Render {
            self.focus_view = crate::lay::CAMERA;
        } else if self.focus_view == crate::lay::CAMERA {
            self.focus_view = 1;
        }
        self.show_time = false;
        self.paint.brush = None;
        self.live = None;
        self.lasso = false;
        self.views[1].eye = 0.0;
        if !s.tabs().contains(&self.left) || !matches!(s, Shelf::Odo | Shelf::Model) {
            self.left = s.tabs()[0];
        }
        let mode = match s {
            Shelf::Setup | Shelf::Animate => Some(Mode::Item),
            _ if self.item_mode() && matches!(s, Shelf::Model | Shelf::Uv | Shelf::Topology | Shelf::Paint) => Some(Mode::Poly),
            _ => None,
        };
        match mode {
            Some(m) if m != self.mode => self.run(Cmd::Mode(m)),
            _ => self.drop_tool(),
        }
        match s {
            Shelf::Paint => {
                self.paint.brush = Some(Brush::Push);
                self.bring_pane(Pane::Shading);
            }
            Shelf::Topology => self.bring_pane(Pane::Shading),
            Shelf::Render | Shelf::Octane => {
                self.bring_pane(Pane::Items);
                self.bring_pane(Pane::Shading);
                self.focus = Focus::Render;
                self.bring_pane(Pane::Properties);
            }
            _ => {}
        }
        if s != Shelf::Topology {
            self.constrain = false;
        }
        self.say(match s {
            Shelf::Odo => "Everything together: tools, view, lists and time",
            Shelf::Model => "Build shapes; the tools are in the tabs on the left",
            Shelf::Uv => "Lay the surface flat on the left; the model is on the right",
            Shelf::Topology => "Draw a clean new mesh on top of the other meshes",
            Shelf::Paint => "Sculpt the shape, paint textures, or paint weights",
            Shelf::Setup => "Build skeletons and links between items",
            Shelf::Animate => "Move the time, place an item, and set a key",
            Shelf::Render => "Press the large triangle to start the preview",
            Shelf::Scripting => "Write a small program that builds things for you",
            Shelf::Vr => "One picture for each eye; look at both crossed, or save one for a headset",
            _ => "Physically based pictures with the built-in renderer",
        });
    }
    /// The narrow column of upright tabs, joined into one strip.
    pub fn strip(&mut self, ui: &mut Ui) {
        let tabs = self.kit.tabs();
        ui.spacing_mut().item_spacing.y = 0.0;
        let size = |ui: &Ui, t: &LeftTab, c: Color32| ui.painter().layout_no_wrap(t.label(), FontId::proportional(11.5), c);
        let len: Vec<f32> = tabs.iter().map(|t| size(ui, t, TEXT).size().x).collect();
        let pad = ((ui.available_height() - len.iter().sum::<f32>()) / len.len().max(1) as f32).clamp(8.0, 17.0);
        for (i, t) in tabs.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(17.0, len[i] + pad), Sense::click());
            let on = self.left == *t;
            let (a, b) = (if i == 0 { 5 } else { 0 }, if i + 1 == tabs.len() { 5 } else { 0 });
            let round = egui::CornerRadius { nw: a, ne: a, sw: b, se: b };
            let (fill, text) = if on { (hex(0xf49c1c), Color32::BLACK) } else if resp.hovered() { (HOVER, Color32::WHITE) } else { (BUTTON, hex(0xd0d0d0)) };
            ui.painter().rect_filled(r, round, fill);
            if i > 0 {
                ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, hex(0x4e4e4e)));
            }
            let g = size(ui, t, text);
            // Read from top to bottom, at the right edge of the tools.
            let at = Pos2::new(r.center().x + g.size().y * 0.5, r.center().y - g.size().x * 0.5);
            ui.painter().add(egui::epaint::TextShape::new(at, g, text).with_angle(std::f32::consts::FRAC_PI_2));
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t.label()));
            if resp.clicked() {
                self.go_tab(*t);
            }
        }
    }
    /// Brings a side tab up, with the toolbox it belongs to.
    pub fn show_tab(&mut self, t: LeftTab) {
        if !self.kit.tabs().contains(&t) {
            let of = [Shelf::Model, Shelf::Uv, Shelf::Topology, Shelf::Paint, Shelf::Setup, Shelf::Animate, Shelf::Game, Shelf::Workbench, Shelf::Octane];
            self.old_kit = std::mem::replace(&mut self.kit, of.into_iter().find(|s| s.tabs().contains(&t)).unwrap_or(Shelf::Model));
        }
        self.go_tab(t);
    }
    pub fn go_tab(&mut self, t: LeftTab) {
        self.left = t;
        self.paint.brush = match t {
            LeftTab::Sculpt => Some(Brush::Push),
            LeftTab::Paint => Some(Brush::Paint),
            LeftTab::Weights => Some(Brush::Weight),
            LeftTab::Hair | LeftTab::Particle | LeftTab::Utilities => None,
            _ => None,
        };
        if self.paint.brush.is_some() {
            self.drop_tool();
        }
    }
    /// More tools of the same kind, behind a right click.
    fn more(c: Cmd) -> Vec<Cmd> {
        use Cmd::Tool as T;
        use Kind as K;
        let p = Cmd::preset;
        match c {
            T(K::Move) => vec![T(K::ElementMove), T(K::SoftDrag), p("Soft Move"), p("Soft Selection Move")],
            T(K::Rotate) => vec![p("Soft Selection Rotate"), p("Twist"), p("Swirl"), p("Vortex")],
            T(K::Scale) => vec![T(K::UScale), p("Soft Selection Scale"), p("Taper")],
            T(K::MeshPaint) => vec![T(K::Scatter), T(K::CurveClone)],
            _ => vec![],
        }
    }
    /// Is there anything a command could work on? Shown greyed out when not; a click then tells what is missing.
    pub fn usable(&self, c: Cmd) -> bool {
        if let Some(b) = self.pickable(c) {
            return b;
        }
        let shape = self.scene.mesh().is_some_and(|m| !m.pos.is_empty());
        let picked = |k: Mode| self.scene.mesh().is_some_and(|m| m.sel_count(k) > 0);
        let any = !self.item_mode() && picked(self.mode);
        let faces = self.scene.mesh().is_some_and(|m| !m.polys.is_empty());
        let curves = |f: &dyn Fn(&crate::mesh::Curve) -> bool| self.scene.mesh().is_some_and(|m| m.curves.iter().any(f));
        use Kind as K;
        match c {
            Cmd::Tool(K::Slice | K::CurveSlice | K::EdgeSlice | K::PenSlice | K::LoopSlice | K::PrimSlice | K::Julienne | K::Reduction | K::Spike | K::Thicken | K::SmoothShift | K::ScaleOffset) => faces,
            Cmd::Tool(K::VertBevel | K::VertExtrude | K::Tear) => picked(Mode::Vert),
            Cmd::Tool(K::EdgeBevel | K::EdgeExtrude | K::EdgeExtend | K::EdgeRelax | K::SubdivEdges | K::Crease) | Cmd::Spin | Cmd::AddPoint | Cmd::X(Ext::Unbevel | Ext::EdgeLock | Ext::EdgeFlow) => picked(Mode::Edge),
            Cmd::Tool(K::Slide) => any && self.mode.comp() != Mode::Poly,
            Cmd::Tool(K::PolyBevel | K::Extrude) => faces,
            Cmd::Tool(K::VertMerge) => shape,
            Cmd::MakePoly | Cmd::Connect => any && self.mode.comp() != Mode::Poly,
            Cmd::SplitOff | Cmd::Join | Cmd::JoinAvg | Cmd::Collapse | Cmd::Remove | Cmd::X(Ext::CollapseAll) => any,
            Cmd::MergePolys | Cmd::X(Ext::SpinQuad) => picked(Mode::Poly),
            Cmd::Subdivide(_) | Cmd::Triple | Cmd::Quadruple | Cmd::Flip | Cmd::Unify | Cmd::X(Ext::Fan | Ext::FlattenNgons | Ext::Detri | Ext::Redirect | Ext::Zip | Ext::FixBlack) => faces,
            Cmd::X(Ext::CurveOpen) => curves(&|c| c.closed),
            Cmd::X(Ext::CurveClose) => curves(&|c| !c.closed),
            Cmd::X(Ext::CurveFill) => curves(&|c| c.closed),
            Cmd::X(Ext::Winding) => self.scene.mesh().is_some_and(|m| m.curves.len() > 1),
            Cmd::X(Ext::Recast(i)) => {
                let k = crate::rows::RECAST[i].0;
                curves(&|c| c.kind as usize == k)
            }
            Cmd::Tool(K::Loft) => self.scene.mesh().is_some_and(|m| m.curves.len() > 1),
            Cmd::Tool(K::CurveOffset) => curves(&|_| true),
            Cmd::Preset(i) if crate::extra::PRESETS[i].kind == K::CurveOffset => {
                let shut = crate::extra::PRESETS[i].name.starts_with("Closed");
                curves(&|c| c.closed == shut)
            }
            Cmd::Preset(i) if crate::extra::PRESETS[i].kind == K::Sketch => true,
            Cmd::Preset(i) if crate::extra::PRESETS[i].kind == K::EdgeBevel => picked(Mode::Edge),
            Cmd::X(Ext::Ask(f)) => match f {
                Form::NewVert | Form::Time | Form::Material | Form::Cleanup => true,
                Form::JoinEdge | Form::RemoveEdge | Form::SplitEdge | Form::ToCurves | Form::GrowQuads => picked(Mode::Edge),
                Form::FillQuads => any,
                Form::JoinVert | Form::Align => any,
                Form::Reorder => self.mode == Mode::Vert && any,
                Form::Freeze => curves(&|c| c.closed) || self.scene.mesh().is_some_and(|m| m.has_subd()),
                Form::SetPos | Form::Merge => shape,
                Form::Boolean | Form::Drill | Form::AxisDrill => faces && self.active().is_some_and(|i| !self.others(i).is_empty()) || picked(Mode::Poly),
                _ => faces,
            },
            Cmd::X(Ext::UnmergeMeshes | Ext::RulerSel) | Cmd::CenterAll | Cmd::Drop0 | Cmd::Center(_) | Cmd::Cleanup | Cmd::Cut | Cmd::Copy => shape,
            Cmd::X(Ext::MergeMeshes) => self.scene.sel.iter().filter(|i| self.scene.get(**i).is_some_and(|i| i.mesh().is_some())).count() > 1,
            Cmd::Tool(Kind::RadialAlign | Kind::LinearAlign) => shape && !self.item_mode() && self.scene.mesh().is_some_and(|m| m.sel_count(self.mode) > 0),
            Cmd::Tool(Kind::QuickAlign | Kind::GroundAlign) | Cmd::X(Ext::Sculpt | Ext::RelaxAsk) => shape,
            Cmd::Paste => self.clip.is_some(),
            Cmd::Duplicate => shape || self.item_mode(),
            Cmd::Tool(Kind::RadialSweep | Kind::Bridge | Kind::PenExtrude | Kind::CurveExtrude | Kind::SketchExtrude) => self.scene.mesh().is_some_and(|m| !m.sel_p.is_empty() || !m.sel_e.is_empty()),
            Cmd::Tool(Kind::Tack) => {
                let marked = !self.item_mode() && self.scene.mesh().is_some_and(|m| m.sel_count(self.mode) > 0);
                marked || self.active().is_some_and(|i| !self.others(i).is_empty())
            }
            Cmd::Tool(Kind::MeshPaint | Kind::Symmetrize) => shape,
            Cmd::Preset(i) if crate::extra::PRESETS[i].kind == Kind::PenExtrude => self.usable(Cmd::Tool(Kind::PenExtrude)),
            Cmd::Preset(_) => shape,
            _ => true,
        }
    }

    pub fn toolbox(&mut self, ui: &mut Ui) {
        if let Some(l) = crate::kits::lines(self.left) {
            return self.kit_tab(ui, l);
        }
        let mut go: Option<Cmd> = None;
        // The transform tools stay on top of every tab of the model tools.
        if self.left != LeftTab::Create && section(ui, "") {
            self.grid(ui, "", &buttons(LeftTab::Create)[0].1, &mut go);
            ui.add_space(3.0);
        }
        match self.left {
            LeftTab::Select => self.select_tab(ui),
            LeftTab::Deform => self.wide_tab(ui, crate::deform::rows(), &mut go),
            LeftTab::Duplicate => self.wide_tab(ui, crate::dup::rows(), &mut go),
            t if crate::rows::mine(t) => self.wide_tab(ui, crate::rows::rows(t), &mut go),
            t => {
                for (name, l) in buttons(t) {
                    if section(ui, name) {
                        self.grid(ui, name, &l, &mut go);
                    }
                }
            }
        }
        if let Some(c) = go {
            self.press(c);
        }
    }
    /// The buttons of one group: pictures in rows of three to five, words in pairs.
    fn grid(&mut self, ui: &mut Ui, group: &str, l: &[Cmd], go: &mut Option<Cmd>) {
        let both = self.names || group == "Align" && l.len() == 2;
        let (pics, words): (Vec<Cmd>, Vec<Cmd>) = l.iter().partition(|c| crate::icons::has(&c.label()));
        ui.spacing_mut().item_spacing.y = 3.0;
        if group == "Place" && self.left == LeftTab::Create {
            // These stand below each other, picture and name.
            ui.spacing_mut().item_spacing.y = -1.0;
            for (i, c) in l.iter().enumerate() {
                self.buttons_row(ui, &[*c], Look3::Both, 34.0, (i == 0, false), go);
            }
            for (i, n) in ["Stitch Mesh...", "Decals..."].into_iter().enumerate() {
                let r = joined_in(ui, &[(n.to_string(), false)], Look3::Word, 34.0, &Joint { dim: vec![true], tri: vec![], ends: (false, i == 1) }).remove(0);
                r.on_hover_text(crate::forms::NOT_YET);
            }
            ui.spacing_mut().item_spacing.y = 3.0;
            return;
        }
        let low = group == "Edit" && self.left == LeftTab::Create;
        let mut rest = &pics[..];
        let n = pics.len();
        let plan: Vec<usize> = if both { vec![2; n.div_ceil(2)] } else if n == 0 { vec![] } else { rows(n) };
        for k in plan {
            let (now, later) = rest.split_at(k.min(rest.len()));
            rest = later;
            self.buttons_row(ui, now, if both { Look3::Both } else { Look3::Picture }, if both || low { 24.0 } else { 35.0 }, (true, true), go);
        }
        // Long names get a row of their own.
        let mut rest = &words[..];
        while !rest.is_empty() {
            let long = |c: &Cmd| c.label().len() > 24;
            let n = if rest.len() < 2 || long(&rest[0]) || long(&rest[1]) { 1 } else { 2 };
            let (now, later) = rest.split_at(n);
            rest = later;
            self.buttons_row(ui, now, Look3::Word, if long(&now[0]) { 18.0 } else { 23.0 }, (true, true), go);
        }
    }
    pub fn buttons_row(&mut self, ui: &mut Ui, l: &[Cmd], look: Look3, h: f32, ends: (bool, bool), go: &mut Option<Cmd>) {
        let list: Vec<(String, bool)> = l.iter().map(|c| (c.label(), self.on(*c))).collect();
        let dim: Vec<bool> = l.iter().map(|c| !self.usable(*c)).collect();
        let tri: Vec<bool> = l.iter().map(|c| !Self::more(*c).is_empty()).collect();
        for (r, c) in joined_in(ui, &list, look, h, &Joint { dim, tri, ends }).into_iter().zip(l) {
            let more = Self::more(*c);
            if !more.is_empty() {
                r.context_menu(|ui| {
                    ui.set_min_width(150.0);
                    for m in &more {
                        if ui.button(m.label()).clicked() {
                            *go = Some(*m);
                            ui.close();
                        }
                    }
                });
            }
            let unit = matches!(c, Cmd::Tool(k) if k.is_prim() || *k == Kind::Text);
            let r = r.on_hover_ui(|ui| {
                let k = c.key();
                ui.label(RichText::new(if k.is_empty() { c.label() } else { format!("{}  ({k})", c.label()) }).strong());
                let a = if unit { "Drag in the view. Shift+click adds one of standard size right away.".into() } else { c.about() };
                if !a.is_empty() {
                    ui.label(a);
                }
                if !more.is_empty() {
                    ui.label("Right-click for more of this kind");
                }
            });
            if r.clicked() {
                *go = Some(match c {
                    Cmd::Tool(k) if unit && ui.input(|i| i.modifiers.shift) => Cmd::Unit(*k),
                    c => *c,
                });
            }
        }
    }
    /// A button of the toolbox was pressed.
    pub fn press(&mut self, c: Cmd) {
        use Cmd::Tool as T;
        use Kind as K;
        self.bring_up(c);
        if self.tab_copy(c) {
            return;
        }
        // What needs a selection says so instead of starting.
        let pulls = |k: Kind| matches!(k, K::RadialSweep | K::Bridge | K::PenExtrude | K::CurveExtrude | K::SketchExtrude);
        if !self.on(c) && !self.usable(c) {
            match c {
                T(k) if pulls(k) => return self.warn("Select the edges or polygons to extend first"),
                Cmd::Preset(i) if pulls(crate::extra::PRESETS[i].kind) => return self.warn("Select the edges or polygons to extend first"),
                T(K::Tack) => return self.warn("Select the side that should sit on a surface first, or add a second mesh"),
                _ => {}
            }
        }
        if c == Cmd::X(Ext::Sculpt) && self.on(c) {
            self.paint.brush = None;
            return;
        }
        // Tools need parts of the matching kind to work on.
        let want = match c {
            T(K::VertBevel | K::VertExtrude | K::Tear) => Some(Mode::Vert),
            T(K::EdgeBevel | K::EdgeExtend | K::EdgeExtrude | K::EdgeRelax | K::GrowQuads | K::SubdivEdges) | Cmd::AddPoint | Cmd::Spin | Cmd::X(Ext::Unbevel) => Some(Mode::Edge),
            T(K::Skeleton) => Some(Mode::Item),
            _ => None,
        };
        if let Some(m) = want
            && self.mode != m
            && (m == Mode::Item || self.scene.mesh().is_some_and(|x| x.sel_count(m) > 0))
        {
            self.run(Cmd::Mode(m));
        }
        self.paint.brush = None;
        if self.on(c) && matches!(c, T(_) | Cmd::Preset(_)) { self.run(Cmd::Drop) } else { self.act(c) }
    }

    pub fn poses(&mut self, ui: &mut Ui) {
        if chip(ui, "Store Pose", false, vec2(ui.available_width(), 21.0)).on_hover_text("Keeps the present places of the selected items, or of all joints").clicked() {
            self.run(Cmd::X(Ext::PoseStore));
        }
        let l: Vec<String> = self.scene.poses.iter().map(|p| p.name.clone()).collect();
        for (k, n) in l.iter().enumerate() {
            let (_, r) = list_row(ui, k, false);
            ui.painter().text(r.rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, n, FontId::proportional(11.5), Color32::BLACK);
            let r = r.on_hover_text("Click to use, right-click to remove");
            if r.clicked() {
                self.use_pose(k);
            } else if r.secondary_clicked() {
                self.remember("Remove Pose");
                self.scene.poses.remove(k);
            }
        }
    }
    pub fn links(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Select the items that should follow, then the leading item with Shift, and press a button.").color(hex(0x9a9a9a)).size(11.0));
        let Some(id) = self.scene.sel.last().copied() else { return };
        let mut i = self.scene.get(id).unwrap().clone();
        if i.cons.is_empty() {
            return;
        }
        heading(ui, "On This Item");
        let mut change = false;
        let mut gone = None;
        for (n, c) in i.cons.iter_mut().enumerate() {
            let to = self.scene.get(c.to).map(|i| i.name.clone()).unwrap_or_default();
            ui.horizontal(|ui| {
                change |= crate::props::tickbox(ui, &mut c.on, &format!("{} from {to}", c.kind.label())).changed();
                if ui.small_button("x").on_hover_text("Remove").clicked() {
                    gone = Some(n);
                }
            });
        }
        if let Some(n) = gone {
            i.cons.remove(n);
            change = true;
        }
        if i.cons.iter().any(|c| c.kind == LinkKind::Path) {
            change |= num_row(ui, "Path Position", &mut i.along, Unit::Pct, 0.0, 1.0);
        }
        if change {
            self.remember_once("Constraint");
            *self.scene.get_mut(id).unwrap() = i;
            let t = self.scene.time.now.round();
            self.scene.get_mut(id).unwrap().auto(t, 9..10, self.ease, self.autokey);
            self.scene.follow();
        }
    }

    pub fn kernels(&mut self, ui: &mut Ui) {
        heading(ui, "Render Kernel");
        let r = self.scene.render.clone();
        let sets = [("Direct Lighting", 64, 1, false), ("Path Tracing", 256, 6, true), ("Path Tracing, Fine", 1024, 12, true)];
        for (n, s, b, i) in sets {
            let on = (r.samples, r.bounces, r.indirect) == (s, b, i);
            if chip(ui, n, on, vec2(ui.available_width(), 21.0)).clicked() {
                self.remember("Render Kernel");
                let t = &mut self.scene.render;
                (t.samples, t.bounces, t.indirect) = (s, b, i);
            }
        }
        ui.label(
            RichText::new("Pictures come from OdoCraft's own path tracer. An outside engine is not part of this program; Export OBJ hands the scene over to one.")
                .color(hex(0x9a9a9a))
                .size(11.0),
        );
    }

    // ------------------------------------------------------------ the middle of the window
    pub fn middle(&mut self, ui: &mut Ui) {
        let all = ui.available_rect_before_wrap();
        let w = all.width();
        if self.shelf == Shelf::Vr {
            return self.eyes(ui, all);
        }
        // Whatever stands beside the view leaves it a good part of the width.
        let beside = [self.show_uv, self.preview].iter().filter(|b| **b).count() as f32;
        let (part, most) = (w / (beside + 1.0), |ui: &Ui| (ui.available_width() - 180.0).max(181.0));
        if self.show_uv {
            let m = most(ui);
            egui::Panel::left("flat").resizable(true).default_size(part).size_range(180.0..=m).frame(egui::Frame::NONE).show(ui, |ui| self.flat_view(ui));
        }
        if self.preview {
            let m = most(ui);
            egui::Panel::right("live").resizable(true).default_size(part).size_range(180.0..=m).frame(egui::Frame::NONE).show(ui, |ui| self.live_view(ui));
        } else if self.live.is_some() {
            self.live = None;
        }
        self.viewports(ui);
    }
    pub fn has_time(&self) -> bool {
        self.show_time || matches!(self.shelf, Shelf::Setup | Shelf::Animate | Shelf::Render | Shelf::Scripting)
    }

    /// Changes whenever the finished picture would change.
    pub fn look_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        let s = &self.scene;
        for i in &s.items {
            (i.id, s.shown(i.id), i.level).hash(&mut h);
            s.world(i.id).to_cols_array().map(f32::to_bits).hash(&mut h);
            match &i.what {
                What::Mesh(m) => (std::sync::Arc::as_ptr(m) as usize).hash(&mut h),
                What::Group | What::Joint | What::Grains(_) => {}
                w => format!("{w:?}").hash(&mut h),
            }
        }
        format!("{:?}{:?}{:?}{:?}", s.materials, s.layers, s.env, s.render).hash(&mut h);
        s.images.iter().for_each(|i| (std::sync::Arc::as_ptr(&i.px) as usize).hash(&mut h));
        if !s.items.iter().any(|i| matches!(i.what, What::Camera(_))) {
            format!("{:?}", self.views[1]).hash(&mut h);
        }
        h.finish()
    }

    /// The same view twice, seen from two eyes.
    fn eyes(&mut self, ui: &mut Ui, all: Rect) {
        self.quad = false;
        self.focus_view = 1;
        let x = all.center().x;
        ui.painter().rect_filled(all, 0.0, Color32::BLACK);
        let (l, r) = (Rect::from_min_max(all.min, Pos2::new(x - 1.0, all.bottom())), Rect::from_min_max(Pos2::new(x + 1.0, all.top()), all.max));
        self.views[1].eye = -self.apart * 0.5;
        self.viewport(ui, l, 1);
        self.views[1].eye = self.apart * 0.5;
        self.second_eye(ui, r);
        self.views[1].eye = -self.apart * 0.5;
        ui.allocate_rect(all, Sense::hover());
        self.eye_form(ui, all);
    }

    /// The curves of the selected item's keys; points can be dragged.
    pub fn graph(&mut self, ui: &mut Ui) {
        let Some(id) = self.scene.sel.last().copied() else {
            ui.label("Select an item to see its movement");
            return;
        };
        let i = self.scene.get(id).unwrap().clone();
        let colors = [hex(0xf06060), hex(0x60d060), hex(0x6090ff)];
        let col = |c: u8| if c < 9 { colors[c as usize % 3].gamma_multiply(1.0 - (c / 3) as f32 * 0.22) } else { ACCENT };
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Graph: {}", i.name)).color(TEXT));
            for k in &i.keys {
                ui.label(RichText::new(CHANS[k.chan as usize]).color(col(k.chan)).size(10.5));
            }
            if i.keys.is_empty() {
                ui.label(RichText::new("No keys yet: place the item and press Set Key, then go to another frame and do it again.").color(hex(0x9a9a9a)).size(11.0));
            }
        });
        let (r, resp) = ui.allocate_exact_size(ui.available_size().max(vec2(40.0, 40.0)), Sense::click_and_drag());
        let p = ui.painter_at(r);
        p.rect_filled(r, 2.0, hex(0x2b2e32));
        let t = self.scene.time;
        // Turns and lengths have very different sizes, so each kind uses the height by itself.
        let kind = |c: u8| match c {
            0..=2 => 0,
            3..=5 => 1,
            6..=8 => 2,
            _ => 3,
        };
        let mut span = [(f32::INFINITY, f32::NEG_INFINITY); 4];
        for k in &i.keys {
            let s = &mut span[kind(k.chan)];
            k.keys.iter().for_each(|k| *s = (s.0.min(k.v), s.1.max(k.v)));
        }
        for s in &mut span {
            let pad = ((s.1 - s.0) * 0.12).max(s.1.abs() * 0.05).max(0.05);
            *s = (s.0 - pad, s.1 + pad);
        }
        let x = |f: f32| r.left() + 8.0 + (f - t.start) / (t.end - t.start).max(1.0) * (r.width() - 16.0);
        let y = |c: u8, v: f32| {
            let s = span[kind(c)];
            r.bottom() - 6.0 - (v - s.0) / (s.1 - s.0).max(1e-9) * (r.height() - 12.0)
        };
        for k in &i.keys {
            let pts: Vec<Pos2> = (0..=160).map(|n| t.start + (t.end - t.start) * n as f32 / 160.0).map(|f| Pos2::new(x(f), y(k.chan, k.at(f)))).collect();
            p.add(egui::Shape::line(pts, Stroke::new(1.5, col(k.chan))));
            for q in &k.keys {
                p.rect_filled(Rect::from_center_size(Pos2::new(x(q.t), y(k.chan, q.v)), vec2(6.0, 6.0)), 1.0, col(k.chan));
            }
        }
        let n = x(t.now);
        p.line_segment([Pos2::new(n, r.top()), Pos2::new(n, r.bottom())], Stroke::new(1.0, Color32::WHITE));
        let slot = ui.scope_id().with("key");
        if resp.drag_started()
            && let Some(at) = ui.input(|i| i.pointer.press_origin())
        {
            let near = i
                .keys
                .iter()
                .enumerate()
                .flat_map(|(a, k)| k.keys.iter().enumerate().map(move |(b, q)| (a, b, k.chan, *q)))
                .map(|(a, b, c, q)| ((a, b), Pos2::new(x(q.t), y(c, q.v)).distance(at)))
                .filter(|q| q.1 < 10.0)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            ui.memory_mut(|m| m.data.insert_temp::<Option<(usize, usize)>>(slot, near.map(|n| n.0)));
            if near.is_some() {
                self.remember("Move Key");
            }
        }
        let held: Option<(usize, usize)> = ui.memory(|m| m.data.get_temp(slot)).flatten();
        if let (true, Some((a, b)), Some(at)) = (resp.dragged(), held, resp.interact_pointer_pos())
            && let Some(k) = self.scene.get_mut(id).unwrap().keys.get_mut(a)
            && b < k.keys.len()
        {
            let s = span[kind(k.chan)];
            let f = (t.start + (at.x - r.left() - 8.0) / (r.width() - 16.0) * (t.end - t.start)).round();
            let lo = if b > 0 { k.keys[b - 1].t + 1.0 } else { f32::MIN };
            let hi = k.keys.get(b + 1).map(|k| k.t - 1.0).unwrap_or(f32::MAX);
            k.keys[b].t = f.max(lo).min(hi);
            // The edge of the graph gives way slowly, so that values can leave the present range.
            k.keys[b].v = (s.0 + (r.bottom() - 6.0 - at.y) / (r.height() - 12.0) * (s.1 - s.0)).clamp(s.0, s.1);
            let now = self.scene.time.now;
            self.scene.go_to(now);
        } else if resp.dragged() && held.is_none() {
            if let Some(at) = resp.interact_pointer_pos() {
                let f = t.start + (at.x - r.left() - 8.0) / (r.width() - 16.0) * (t.end - t.start);
                self.scene.go_to(f.round().clamp(t.start, t.end));
            }
        }
    }
}
