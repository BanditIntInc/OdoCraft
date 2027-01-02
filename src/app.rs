//! What the program is doing right now, and every command it knows.
use crate::disp::Disp;
use crate::gl::{Geo, Gpu};
use crate::mesh::*;
use crate::render::Job;
use crate::scene::*;
use crate::subdiv::How;
use crate::tools::*;
use crate::shelf::{LeftTab, Shelf};
use crate::view::{Look, Pick, View};
use crate::cmds::Ext;
use crate::cut::Blade;
use crate::{extra, io, ops, sel, tools, uv};
use eframe::egui;
use glam::{Mat3, Mat4, Quat, Vec3};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Auto,
    Selection,
    SelAxis,
    Element,
    Screen,
    Origin,
    Local,
    Pivot,
}
impl Act {
    pub const ALL: [(Act, &'static str); 8] = [
        (Act::Auto, "Automatic"),
        (Act::Selection, "Selection"),
        (Act::SelAxis, "Selection Center Auto Axis"),
        (Act::Element, "Element"),
        (Act::Screen, "Screen"),
        (Act::Origin, "Origin"),
        (Act::Local, "Local"),
        (Act::Pivot, "Pivot"),
    ];
    pub fn label(self) -> &'static str {
        Act::ALL.iter().find(|a| a.0 == self).unwrap().1
    }
}

/// A tool at work: its settings and the mesh as it was before.
#[derive(Clone)]
pub struct Session {
    pub kind: Kind,
    pub params: Params,
    pub base: Arc<Mesh>,
    pub item: u32,
    pub applied: bool,
    pub center: Vec3,
    pub frame: Mat3,
    pub groups: Vec<Group>,
    pub only: Option<Vec<u32>>,
    pub side: f32,
    pub items: Vec<(u32, Mat4)>,
    pub view: ViewInfo,
    /// Clicked or drawn points.
    pub pts: Vec<Vec3>,
    pub text: String,
    /// The other meshes in the space of this one.
    pub back: Option<Arc<Mesh>>,
    /// The surface that moved points stay on.
    pub land: Option<Arc<Blade>>,
    /// Items that make up `back`; they step aside once they were used.
    pub drivers: Vec<u32>,
    /// Items the tool has made so far.
    pub made: Vec<u32>,
    /// Joint that new joints hang on.
    pub root: Option<u32>,
    pub name: Option<&'static str>,
}
impl Session {
    pub fn title(&self) -> &'static str {
        self.name.unwrap_or(self.kind.label())
    }
}

#[derive(Clone)]
pub struct State {
    pub scene: Scene,
    pub sess: Option<Session>,
    pub mode: Mode,
    /// The falloff that belongs to the tool, and the one it stands in for.
    pub fall: Option<(Falloff, Falloff)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    Tool(Kind),
    Unit(Kind),
    Drop,
    Apply,
    Reset,
    Mode(Mode),
    New,
    Open,
    Import,
    Save,
    SaveAs,
    ExportObj,
    ExportStl,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    Remove,
    Collapse,
    SelAll,
    SelNone,
    Invert,
    Connected,
    Grow,
    Shrink,
    Loop,
    Ring,
    LoopNext,
    LoopPrev,
    Boundary,
    Convert(Mode),
    Hide,
    HideRest,
    HideSwap,
    Unhide,
    Subd,
    Subdivide(How),
    Triple,
    Quadruple,
    MergePolys,
    Flip,
    Unify,
    Spin,
    MakePoly,
    Close,
    Connect,
    SplitOff,
    Join,
    JoinAvg,
    AddPoint,
    Center(usize),
    CenterAll,
    Drop0,
    Cleanup,
    NewMesh,
    NewGroup,
    NewSun,
    NewLamp,
    Duplicate,
    Parent,
    Unparent,
    Fit,
    FitSel,
    Material,
    Render,
    Quad,
    Look(Look),
    /// A tool with ready-made settings.
    Preset(usize),
    X(Ext),
}
impl Cmd {
    /// Every command that can be called by its name.
    pub fn all() -> Vec<Cmd> {
        use Cmd::*;
        let mut l = vec![
            Drop, Apply, Reset, New, Open, Import, Save, SaveAs, ExportObj, ExportStl, Undo, Redo, Cut, Copy, Paste, Delete, Remove, Collapse, SelAll, SelNone, Invert, Connected, Grow, Shrink, Loop, Ring,
            LoopNext, LoopPrev, Boundary, Hide, HideRest, HideSwap, Unhide, Subd, Subdivide(How::Sds), Subdivide(How::Flat), Subdivide(How::Smooth), Triple, Quadruple, MergePolys, Flip, Unify, Spin, MakePoly,
            Close, Connect, SplitOff, Join, JoinAvg, AddPoint, Center(0), Center(1), Center(2), CenterAll, Drop0, Cleanup, NewMesh, NewGroup, NewSun, NewLamp, Duplicate, Parent, Unparent, Fit, FitSel, Render, Quad,
        ];
        let m = crate::mesh::Mode::Vert;
        l.extend([m, crate::mesh::Mode::Edge, crate::mesh::Mode::Poly, crate::mesh::Mode::Mat, crate::mesh::Mode::Item].map(Mode));
        l.extend([m, crate::mesh::Mode::Edge, crate::mesh::Mode::Poly].map(Convert));
        l.extend(Kind::ALL.iter().map(|k| Tool(*k)));
        l.extend((0..extra::PRESETS.len()).map(Preset));
        l.extend(Ext::all().into_iter().map(X));
        l
    }
    pub fn preset(name: &str) -> Cmd {
        Cmd::Preset(extra::PRESETS.iter().position(|p| p.name == name).unwrap_or(0))
    }
    /// What the command does, with the keys as they are called on this system.
    pub fn about(self) -> String {
        crate::ui::key_names(self.purpose())
    }
    fn purpose(self) -> &'static str {
        match self {
            Cmd::Preset(i) => extra::PRESETS[i].about,
            Cmd::X(x) => x.about(),
            Cmd::Tool(k) if !k.is_prim() => k.hint(),
            _ => "",
        }
    }
    pub fn label(self) -> String {
        use Cmd::*;
        match self {
            Tool(k) => k.label().into(),
            Unit(k) => format!("Unit {}", k.label()),
            Drop => "Drop Tool".into(),
            Apply => "Apply Tool".into(),
            Reset => "Reset Tool".into(),
            Mode(m) => match m {
                crate::mesh::Mode::Vert => "Vertices",
                crate::mesh::Mode::Edge => "Edges",
                crate::mesh::Mode::Poly => "Polygons",
                crate::mesh::Mode::Mat => "Materials",
                crate::mesh::Mode::Item => "Items",
            }
            .into(),
            New => "New".into(),
            Open => "Open...".into(),
            Import => "Import...".into(),
            Save => "Save".into(),
            SaveAs => "Save As...".into(),
            ExportObj => "Export OBJ...".into(),
            ExportStl => "Export STL (3D print)...".into(),
            Quit => "Quit".into(),
            Undo => "Undo".into(),
            Redo => "Redo".into(),
            Cut => "Cut".into(),
            Copy => "Copy".into(),
            Paste => "Paste".into(),
            Delete => "Delete".into(),
            Remove => "Remove".into(),
            Collapse => "Collapse".into(),
            SelAll => "All".into(),
            SelNone => "None".into(),
            Invert => "Invert".into(),
            Connected => "Connected".into(),
            Grow => "Grow".into(),
            Shrink => "Shrink".into(),
            Loop => "Loop".into(),
            Ring => "Ring".into(),
            LoopNext => "Next Loop".into(),
            LoopPrev => "Previous Loop".into(),
            Boundary => "Boundary".into(),
            Convert(m) => format!("Convert to {}", Mode(m).label()),
            Hide => "Hide Selected".into(),
            HideRest => "Hide Unselected".into(),
            HideSwap => "Invert Hidden".into(),
            Unhide => "Unhide".into(),
            Subd => "Subdivision Surface".into(),
            Subdivide(How::Flat) => "Subdivide Faceted".into(),
            Subdivide(How::Smooth) => "Subdivide Smooth".into(),
            Subdivide(How::Sds) => "Subdivide SDS".into(),
            Triple => "Triple".into(),
            Quadruple => "Quadruple".into(),
            MergePolys => "Merge Polygons".into(),
            Flip => "Flip".into(),
            Unify => "Align Polygons".into(),
            Spin => "Spin Edge".into(),
            MakePoly => "Make Polygon".into(),
            Close => "Close Holes".into(),
            Connect => "Split Polygon".into(),
            SplitOff => "Split Off".into(),
            Join => "Join".into(),
            JoinAvg => "Join Averaged".into(),
            AddPoint => "Add Point".into(),
            Center(a) => format!("Center {}", ["X", "Y", "Z"][a]),
            CenterAll => "Center All".into(),
            Drop0 => "Drop to Ground".into(),
            Cleanup => "Mesh Cleanup".into(),
            NewMesh => "New Mesh".into(),
            NewGroup => "New Group".into(),
            NewSun => "New Directional Light".into(),
            NewLamp => "New Point Light".into(),
            Duplicate => "Duplicate".into(),
            Parent => "Parent".into(),
            Unparent => "Unparent".into(),
            Fit => "Fit All".into(),
            FitSel => "Fit Selected".into(),
            Material => "Set Material...".into(),
            Render => "Render".into(),
            Quad => "Four Views".into(),
            Look(l) => l.label().into(),
            Preset(i) => extra::PRESETS[i].name.into(),
            X(x) => x.label(),
        }
    }
    /// The shortcut shown next to the command, as it is called on this system.
    pub fn key(self) -> String {
        // Cmd+H belongs to the system on a Mac, so this one is Ctrl+H everywhere.
        if self == Cmd::HideSwap { self.shortcut().into() } else { crate::ui::key_names(self.shortcut()) }
    }
    fn shortcut(self) -> &'static str {
        use Cmd::*;
        use Kind as K;
        match self {
            Tool(K::Move) => "W",
            Tool(K::Rotate) => "E",
            Tool(K::Scale) => "R",
            Tool(K::UScale) => "Shift+R",
            Tool(K::Transform) => "Y",
            Tool(K::ElementMove) => "T",
            Tool(K::SoftDrag) => "Ctrl+T",
            Tool(K::Bend) => "Ctrl+E",
            c if c == Self::preset("Flex") => "Shift+Y",
            Tool(K::EdgeBevel | K::VertBevel) => "B",
            Tool(K::PolyBevel) => "Shift+B",
            Tool(K::Extrude) => "Shift+X",
            Tool(K::EdgeExtend) => "Z",
            Tool(K::SmoothShift) => "Shift+F",
            Tool(K::Slide) => "S",
            Tool(K::Slice) => "Shift+C",
            Tool(K::LoopSlice) => "Alt+C",
            Tool(K::Mirror) => "Shift+V",
            Tool(K::RadialSweep) => "Shift+L",
            Drop => "Q",
            Reset => "Ctrl+D",
            Mode(crate::mesh::Mode::Vert) => "1",
            Mode(crate::mesh::Mode::Edge) => "2",
            Mode(crate::mesh::Mode::Poly) => "3",
            Mode(crate::mesh::Mode::Mat) => "4",
            Mode(crate::mesh::Mode::Item) => "5",
            New => "Ctrl+N",
            Open => "Ctrl+O",
            Save => "Ctrl+S",
            SaveAs => "Ctrl+Shift+S",
            Undo => "Ctrl+Z",
            Redo => "Ctrl+Shift+Z",
            Cut => "Ctrl+X",
            Copy => "Ctrl+C",
            Paste => "Ctrl+V",
            Delete => "Del",
            Remove => "Backspace",
            Connect => "Ctrl+L",
            X(Ext::SpinQuad) => "Alt+V",
            X(Ext::CurveOpen) => "Shift+O",
            X(Ext::CurveClose) => "Ctrl+P",
            X(Ext::Ask(crate::forms::Form::Subdivide)) => "Shift+D",
            X(Ext::RenderView) => "F10",
            X(Ext::Key(0)) => "K",
            Tool(K::EdgeSlice) => "G",
            Tool(K::SketchExtrude) => "Alt+B",
            Collapse => "Ctrl+Backspace",
            SelAll => "Alt+Shift+A",
            X(Ext::InvertConnected) => "Shift+[",
            X(Ext::CloseLoop) => "Shift+]",
            X(Ext::More) => "Up",
            X(Ext::Less) => "Down",
            X(Ext::Between) => "Shift+G",
            X(Ext::NextMode) => "Space",
            X(Ext::ItemMode) => "Shift+Space",
            Invert => "[",
            Connected => "]",
            Grow => "Shift+Up",
            Shrink => "Shift+Down",
            Loop => "L",
            Ring => "Alt+L",
            LoopNext => "Right",
            LoopPrev => "Left",
            Convert(crate::mesh::Mode::Vert) => "Alt+1",
            Convert(crate::mesh::Mode::Edge) => "Alt+2",
            Convert(crate::mesh::Mode::Poly) => "Alt+3",
            Hide => "H",
            HideRest => "Shift+H",
            HideSwap => "Ctrl+H",
            Unhide => "U",
            Subd => "Tab",
            Subdivide(How::Sds) => "D",
            Triple => "Shift+T",
            Spin => "V",
            Flip => "F",
            MakePoly => "P",
            NewMesh => "N",
            Fit => "A",
            FitSel => "Shift+A",
            Material => "M",
            Render => "F9",
            Quad => "Num 0",
            Look(crate::view::Look::Perspective) => "Num .",
            Look(crate::view::Look::Top) => "Num 1",
            Look(crate::view::Look::Front) => "Num 2",
            Look(crate::view::Look::Right) => "Num 3",
            _ => "",
        }
    }
}

pub struct Cached {
    pub mesh: Arc<Mesh>,
    pub level: u32,
    pub mats: u64,
    pub disp: Arc<Disp>,
}
pub struct GeoCache {
    pub key: u64,
    /// Mark of the pictures at the time it was made.
    pub dots: u64,
    pub version: u64,
    pub geo: Arc<Geo>,
}

#[derive(PartialEq, Clone, Copy)]
pub enum RightTab {
    Items,
    Shading,
    Groups,
    Images,
}
/// One of the parts of the window that hold lists or settings.
#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Pane {
    Items,
    Shading,
    Groups,
    Images,
    Maps,
    Properties,
    Channels,
    Lists,
    Stats,
}
#[derive(PartialEq, Clone, Copy)]
pub enum LowTab {
    Properties,
    Channels,
    Lists,
    Maps,
    Stats,
}
/// What the properties panel shows.
#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Focus {
    Items,
    /// The chosen layers of the shader tree.
    Layer,
    Env,
    Render,
}

pub struct App {
    pub scene: Scene,
    pub hist: History<State>,
    pub mode: Mode,
    pub sess: Option<Session>,
    pub falloff: Falloff,
    pub act: Act,
    pub sym: Option<usize>,
    pub snap: bool,
    pub views: [View; 5],
    pub quad: bool,
    pub focus_view: usize,
    pub hover: Option<Pick>,
    pub hover_item: Option<u32>,
    pub drag: crate::viewport::Drag,
    pub disp: HashMap<u32, Cached>,
    pub geo: HashMap<u32, GeoCache>,
    pub versions: u64,
    pub gpu: Option<Arc<Mutex<Gpu>>>,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub log: Vec<String>,
    pub note: (String, bool),
    pub shelf: Shelf,
    /// Buttons show their names beside the pictures.
    pub names: bool,
    /// Whose tools the toolbox shows, and whose it showed before.
    pub kit: Shelf,
    pub old_kit: Shelf,
    pub desk: crate::desk::Desk,
    /// Joints bend their meshes.
    pub deform: bool,
    /// The left button draws a lasso instead of picking.
    pub lasso: bool,
    /// How parts are picked.
    pub how: crate::select::Picking,
    /// Which tool each shared row of the Deform tab shows.
    pub front: [usize; 21],
    /// Points show in every mode.
    pub show_verts: bool,
    pub show_about: bool,
    pub logo: Option<egui::TextureHandle>,
    /// Menus held open for a test picture, from the bar inwards: "Edit/Falloff".
    pub open_menu: String,
    pub show_uv: bool,
    pub show_time: bool,
    pub preview: bool,
    /// Triangles on screen.
    pub tris: usize,
    pub left: LeftTab,
    /// Moved points stay on the other meshes, this far above them.
    pub constrain: bool,
    pub lift: f32,
    pub dims: bool,
    pub checker: bool,
    pub uv_axis: usize,
    pub text: String,
    pub last_view: ViewInfo,
    /// Where that view lies in the window.
    #[cfg_attr(not(test), allow(dead_code))]
    pub view_at: eframe::egui::Rect,
    pub paint: crate::paint::Paint,
    pub comb: crate::comb::Comb,
    pub flat: crate::flat::Flat,
    pub script: crate::script::Script,
    pub live: Option<crate::shelf::Live>,
    pub live_on: bool,
    pub seq: Option<crate::cmds::Seq>,
    pub playing: bool,
    /// Keys that set themselves: 0 never, 1 where there are keys already, 2 always.
    pub autokey: u8,
    pub ease: u8,
    /// Distance between the eyes for headset pictures, in metres.
    pub apart: f32,
    pub posed: HashMap<u32, (u64, Arc<Mesh>, Arc<Disp>)>,
    pub right: RightTab,
    pub low: LowTab,
    pub focus: Focus,
    pub clip: Option<Mesh>,
    pub job: Option<Job>,
    pub job_tex: Option<(u32, egui::TextureHandle)>,
    pub show_render: bool,
    pub show_help: bool,
    pub ask: Option<Cmd>,
    /// Chosen layers of the shader tree, the main one last.
    pub picked: Vec<u32>,
    pub tree: crate::tree::Tree,
    /// Which render output is shown.
    pub out: Option<usize>,
    pub rename: Option<(u32, String)>,
    /// Time and name of the last edit in a form, so one drag is one undo step.
    pub last_edit: (f64, String),
    pub now: f64,
    pub shot: Option<PathBuf>,
    pub frames: u32,
    pub ctx: egui::Context,
    pub quit: bool,
}

/// Puts new and moved points back onto a surface.
fn hold(base: &Mesh, m: &mut Mesh, land: &Blade, lift: f32) {
    if m.pos.len() < base.pos.len() {
        return;
    }
    for (i, p) in m.pos.iter_mut().enumerate() {
        if base.pos.get(i) != Some(p)
            && let Some((_, t, q)) = land.bvh.closest(*p, f32::INFINITY)
        {
            *p = q + land.normal(t) * lift;
        }
    }
}
pub fn avg_normal(m: &Mesh, polys: &[u32]) -> Vec3 {
    polys.iter().map(|p| m.normal(*p as usize) * m.area(*p as usize).max(1e-12)).sum::<Vec3>().normalize_or_zero()
}
/// Axes whose Y points along a normal.
pub fn frame_on(n: Vec3) -> Mat3 {
    if n == Vec3::ZERO { Mat3::IDENTITY } else { Mat3::from_quat(Quat::from_rotation_arc(Vec3::Y, n)) }
}

impl App {
    pub fn new(ctx: egui::Context, gpu: Option<Gpu>) -> App {
        App {
            scene: Scene::start(),
            hist: History::default(),
            mode: Mode::Poly,
            sess: None,
            falloff: Falloff::default(),
            act: Act::Auto,
            sym: None,
            snap: false,
            views: [View::new(Look::Top), View::new(Look::Perspective), View::new(Look::Front), View::new(Look::Right), crate::lay::camera_view()],
            quad: false,
            focus_view: 1,
            hover: None,
            hover_item: None,
            drag: Default::default(),
            disp: HashMap::new(),
            geo: HashMap::new(),
            versions: 0,
            gpu: gpu.map(|g| Arc::new(Mutex::new(g))),
            path: None,
            dirty: false,
            log: vec![],
            note: (String::new(), false),
            shelf: Shelf::Model,
            left: LeftTab::Create,
            constrain: false,
            lift: 0.0,
            dims: false,
            checker: false,
            uv_axis: 1,
            text: "Text".into(),
            last_view: ViewInfo::default(),
            view_at: eframe::egui::Rect::NOTHING,
            names: false,
            kit: Shelf::Model,
            old_kit: Shelf::Uv,
            desk: Default::default(),
            deform: true,
            lasso: false,
            how: Default::default(),
            front: [0; 21],
            show_verts: false,
            show_about: false,
            logo: None,
            open_menu: String::new(),
            show_uv: false,
            show_time: false,
            preview: false,
            tris: 0,
            paint: Default::default(),
            comb: Default::default(),
            flat: Default::default(),
            script: Default::default(),
            live: None,
            live_on: true,
            seq: None,
            playing: false,
            autokey: 1,
            ease: 0,
            apart: 0.064,
            posed: HashMap::new(),
            right: RightTab::Items,
            low: LowTab::Properties,
            focus: Focus::Items,
            clip: None,
            job: None,
            job_tex: None,
            show_render: false,
            show_help: false,
            ask: None,
            picked: vec![],
            tree: Default::default(),
            out: None,
            rename: None,
            last_edit: (-1.0, String::new()),
            now: 0.0,
            shot: None,
            frames: 0,
            ctx,
            quit: false,
        }
    }

    // ------------------------------------------------------------ small helpers
    pub fn say(&mut self, t: impl Into<String>) {
        self.note = (t.into(), false);
    }
    pub fn warn(&mut self, t: impl Into<String>) {
        self.note = (t.into(), true);
    }
    pub fn state(&self) -> State {
        State { scene: self.scene.clone(), sess: self.sess.clone(), mode: self.mode, fall: self.how.kept.clone().filter(|_| self.sess.is_some()).map(|k| (self.falloff.clone(), k)) }
    }
    pub fn remember(&mut self, name: &str) {
        let s = self.state();
        self.hist.push(name, s);
        self.dirty = true;
        self.log.push(name.into());
    }
    /// For settings dragged in a form: one undo step per drag, not per mouse move.
    pub fn remember_once(&mut self, name: &str) {
        if self.last_edit.1 != name || self.now - self.last_edit.0 > 0.6 {
            self.remember(name);
        }
        self.last_edit = (self.now, name.into());
    }
    pub fn active(&self) -> Option<u32> {
        self.scene.active()
    }
    pub fn item_mode(&self) -> bool {
        self.mode == Mode::Item
    }
    pub fn model(&self) -> Mat4 {
        self.active().map(|i| self.scene.world(i)).unwrap_or(Mat4::IDENTITY)
    }
    /// Space the current tool works in: the mesh's own, or the world for items.
    pub fn tool_space(&self) -> Mat4 {
        match &self.sess {
            Some(s) if !(self.item_mode() && s.kind.is_xform()) => self.scene.world(s.item),
            None if !self.item_mode() => self.model(),
            _ => Mat4::IDENTITY,
        }
    }
    pub fn disp(&mut self, id: u32) -> Option<Arc<Disp>> {
        let angles: Vec<f32> = self.scene.materials.iter().map(|m| m.smooth).collect();
        let mats = angles.iter().fold(17u64, |h, a| h.wrapping_mul(31).wrapping_add(a.to_bits() as u64));
        let (m, level) = self.scene.shape(id).map(|s| (s.0.clone(), s.1))?;
        if let Some(c) = self.disp.get(&id)
            && c.level == level
            && c.mats == mats
        {
            if Arc::ptr_eq(&c.mesh, &m) {
                return Some(c.disp.clone());
            }
            // Only the selection changed: the surface is still right.
            if c.mesh.pos == m.pos && c.mesh.polys == m.polys && c.mesh.crease == m.crease && c.mesh.curves == m.curves {
                let d = c.disp.clone();
                self.disp.insert(id, Cached { mesh: m, level, mats, disp: d.clone() });
                return Some(d);
            }
        }
        let d = Arc::new(Disp::build(&m, level, &angles));
        self.disp.insert(id, Cached { mesh: m, level, mats, disp: d.clone() });
        Some(d)
    }
    /// What an item looks like right now, bent by its joints where it has any.
    pub fn seen(&mut self, id: u32) -> Option<(Arc<Mesh>, Arc<Disp>)> {
        let skin = self.scene.get(id).map(|i| i.skin.clone()).unwrap_or_default();
        let edit = Some(id) == self.active() && !self.item_mode() && !self.playing;
        if skin.is_empty() || !self.deform || edit && self.shelf != Shelf::Animate {
            let d = self.disp(id)?;
            return Some((self.scene.shape(id)?.0.clone(), d));
        }
        let (m, level) = self.scene.shape(id).map(|s| (s.0.clone(), s.1))?;
        let mut key = Arc::as_ptr(&m) as u64 ^ level as u64;
        for (j, _) in &skin {
            for x in self.scene.world(*j).to_cols_array() {
                key = key.wrapping_mul(0x100_0000_01b3) ^ x.to_bits() as u64;
            }
        }
        if let Some(c) = self.posed.get(&id).filter(|c| c.0 == key) {
            return Some((c.1.clone(), c.2.clone()));
        }
        let b = Arc::new(self.scene.bent(id).unwrap_or_else(|| (*m).clone()));
        let angles: Vec<f32> = self.scene.materials.iter().map(|m| m.smooth).collect();
        let d = Arc::new(Disp::build(&b, level, &angles));
        self.posed.insert(id, (key, b.clone(), d.clone()));
        Some((b, d))
    }
    /// Size of everything, for camera limits.
    pub fn bounds(&self, only: Option<&[u32]>) -> Option<(Vec3, Vec3)> {
        let mut r: Option<(Vec3, Vec3)> = None;
        for i in self.scene.items.iter().filter(|i| self.scene.shown(i.id) && only.is_none_or(|o| o.contains(&i.id))) {
            let w = self.scene.world(i.id);
            let pts: Vec<Vec3> = match self.scene.shape(i.id).map(|s| s.0) {
                Some(m) => {
                    let Some((a, b)) = m.bounds_all() else { continue };
                    (0..8).map(|k| Vec3::new(if k & 1 > 0 { a.x } else { b.x }, if k & 2 > 0 { a.y } else { b.y }, if k & 4 > 0 { a.z } else { b.z })).collect()
                }
                None if only.is_some() => vec![Vec3::splat(-0.5), Vec3::splat(0.5)],
                None => continue,
            };
            for p in pts {
                let p = w.transform_point3(p);
                r = Some(r.map_or((p, p), |(a, b)| (a.min(p), b.max(p))));
            }
        }
        r
    }

    // ------------------------------------------------------------ tools
    pub fn start_tool(&mut self, k: Kind) {
        self.drop_tool();
        if self.active().is_none() && (k.is_prim() || k.is_pen() || matches!(k, Kind::Text | Kind::Paste)) {
            // Drawing something new brings its own mesh along.
            let sel = self.scene.sel.clone();
            self.remember("New Mesh");
            let id = self.scene.add("Mesh", What::Mesh(Default::default()));
            self.scene.sel = vec![id];
            if k == Kind::Skeleton {
                self.scene.sel = sel;
            }
        }
        let Some(item) = self.active() else {
            self.warn("Add a mesh first");
            return;
        };
        use Kind as K;
        let wants = k.eats_other() || matches!(k, K::Scatter | K::MeshPaint | K::Tack | K::CurveClone | K::CurveExtrude | K::CurveSlice);
        let drivers = if wants { self.others(item) } else { vec![] };
        let hold = self.constrain && !self.item_mode() && (k.is_deform() || k.is_pen() || matches!(k, K::EdgeExtend | K::GrowQuads | K::FillQuads | K::Bridge | K::LoopSlice));
        let land = if hold || k == K::TopoPen { self.merged(&self.others(item), item).filter(|m| !m.polys.is_empty()) } else { None };
        let root = self.scene.sel.iter().rev().copied().find(|i| self.scene.get(*i).is_some_and(|i| matches!(i.what, What::Joint)));
        if matches!(k, K::RadialAlign | K::LinearAlign) && !self.usable(Cmd::Tool(k)) {
            return self.warn("Select the vertices or edges to align first");
        }
        if k == K::LinearAlign && self.mode.comp() == Mode::Poly {
            return self.warn("Linear Align works on vertices or edges");
        }
        if self.item_mode() && k.is_deform() && !k.is_xform() && k != K::GroundAlign {
            self.warn(format!("{} works on vertices, edges or polygons", k.label()));
            return;
        }
        let back = if k == K::Paste {
            if self.clip.is_none() {
                return self.warn("There is nothing to paste; copy something first");
            }
            self.clip.clone().map(Arc::new)
        } else {
            self.merged(&drivers, item)
        };
        self.sess = Some(Session {
            kind: k,
            params: k.defaults(),
            base: self.scene.get(item).unwrap().mesh().unwrap().clone(),
            item,
            applied: false,
            center: Vec3::ZERO,
            frame: Mat3::IDENTITY,
            groups: vec![],
            only: None,
            side: 1.0,
            items: vec![],
            view: self.last_view,
            pts: vec![],
            text: self.text.clone(),
            back,
            land: land.map(|m| Arc::new(Blade::new(&m))),
            drivers,
            made: vec![],
            root,
            name: None,
        });
        self.rebase();
        self.say(crate::ui::key_names(k.hint()));
    }
    pub fn start_preset(&mut self, i: usize) {
        let p = &extra::PRESETS[i];
        if p.name == "Retopo Sketch" {
            self.constrain = true;
        }
        self.start_tool(p.kind);
        if let Some(s) = &mut self.sess {
            s.name = Some(p.name);
            p.set.iter().for_each(|(k, v)| s.params.set(k, *v));
            if p.fall != Fall::None {
                // The falloff belongs to the tool and leaves with it.
                self.how.kept = Some(self.falloff.clone());
                self.falloff = Falloff { kind: p.fall, shape: if p.name == "Bulge" { 3 } else { 0 }, ..Default::default() };
                self.fall_fit(1);
            }
            self.say(p.about);
        }
    }
    pub fn drop_tool(&mut self) {
        // The hint of the tool goes with it.
        if self.sess.take().is_some() && !self.note.1 {
            self.note.0.clear();
        }
        self.last_edit.1.clear();
        self.end_fall();
        self.how.way = None;
    }
    /// Puts back the falloff that a tool brought its own for.
    fn end_fall(&mut self) {
        if matches!(self.how.way, Some(crate::select::Way::Fall(_))) {
            self.how.way = None;
        }
        if let Some(f) = self.how.kept.take() {
            self.falloff = f;
        }
    }

    /// Makes the present result the new starting point of the tool.
    pub fn rebase(&mut self) {
        let Some(mut s) = self.sess.take() else { return };
        let Some(m) = self.scene.get(s.item).and_then(|i| i.mesh()).cloned() else { return };
        s.base = m;
        s.applied = false;
        s.only = None;
        s.pts.clear();
        s.made.clear();
        // Amounts start from zero again; choices and counts stay as set.
        let fresh = s.kind.defaults();
        for (a, b) in s.params.0.iter_mut().zip(fresh.0) {
            if matches!(a.val, Val::F(_)) && !matches!(a.key, "radius" | "weight" | "hole" | "btop" | "bside" | "esize" | "angle" | "depth" | "dist" | "jx" | "jy" | "jz" | "width" | "round" | "r0" | "r1" | "rand" | "strength" | "mix" | "size" | "arc" | "len" | "by" | "wx" | "wy" | "wz") {
                a.val = b.val;
            }
        }
        if s.kind == Kind::Bend {
            s.params.set("angle", 0.0);
        }
        let items = self.item_mode() && (s.kind.is_xform() || s.params.has("as"));
        s.items = if items { self.top_items().into_iter().map(|i| (i, self.scene.get(i).unwrap().local())).collect() } else { vec![] };
        let (c, f, g) = if items { self.item_center() } else { self.action_center(&s) };
        s.center = c;
        s.frame = f;
        s.groups = g;
        if s.params.has("cx") && !s.kind.is_prim() && !matches!(s.kind, Kind::Slice | Kind::Text | Kind::PrimSlice | Kind::Mirror | Kind::RadialArray | Kind::RadialSweep | Kind::QuickAlign | Kind::Scatter | Kind::Paste) {
            s.params.set3(CEN, c);
        }
        if s.kind == Kind::Paste
            && let Some(b) = &s.back
        {
            // It starts where it was copied.
            s.params.set3(CEN, crate::dup::hold(b, s.params.v3(crate::dup::BIAS)));
        }
        if s.kind == Kind::Tack {
            s.land = crate::dup::ground(&s.base, self.mode, s.back.as_deref());
        }
        if s.kind == Kind::Bend {
            // The spine runs through the middle, from the bottom to the top.
            let (a, b) = s.base.bounds(&s.base.work_verts(self.mode)).unwrap_or((Vec3::ZERO, Vec3::Y));
            let tall = if b.y - a.y > 1e-6 { b.y - a.y } else { 1.0 };
            s.params.set3(CEN, Vec3::new((a.x + b.x) * 0.5, a.y, (a.z + b.z) * 0.5));
            s.params.set3(crate::align::SPINE, Vec3::Y * tall);
        }
        self.sess = Some(s);
    }

    fn top_items(&self) -> Vec<u32> {
        let sel = &self.scene.sel;
        sel.iter().copied().filter(|i| !sel.iter().any(|j| j != i && self.scene.is_under(*i, *j))).collect()
    }
    fn item_center(&self) -> (Vec3, Mat3, Vec<Group>) {
        let l = self.top_items();
        let at = |i: &u32| self.scene.world(*i).w_axis.truncate();
        let c = l.iter().map(at).sum::<Vec3>() / l.len().max(1) as f32;
        let frame = match (self.act, l.as_slice()) {
            (Act::Local | Act::Pivot | Act::SelAxis, [i]) => {
                let m = Mat3::from_mat4(self.scene.world(*i));
                Mat3::from_cols(m.x_axis.normalize_or_zero(), m.y_axis.normalize_or_zero(), m.z_axis.normalize_or_zero())
            }
            _ => Mat3::IDENTITY,
        };
        (if self.act == Act::Origin { Vec3::ZERO } else { c }, frame, vec![])
    }
    fn action_center(&self, s: &Session) -> (Vec3, Mat3, Vec<Group>) {
        let m = &s.base;
        let mid = |v: &[u32]| m.bounds(v).map(|(a, b)| (a + b) * 0.5).unwrap_or_default();
        let verts = m.work_verts(self.mode);
        let normal = |v: &[u32]| {
            let f = m.vert_flags(v);
            let inside: Vec<u32> =
                (0..m.polys.len() as u32).filter(|p| m.polys[*p as usize].v.iter().all(|v| f[*v as usize])).collect();
            let l = if inside.is_empty() {
                (0..m.polys.len() as u32).filter(|p| m.polys[*p as usize].v.iter().any(|v| f[*v as usize])).collect()
            } else {
                inside
            };
            avg_normal(m, &l)
        };
        match self.act {
            Act::Origin | Act::Pivot => (Vec3::ZERO, Mat3::IDENTITY, vec![]),
            Act::SelAxis => (mid(&verts), frame_on(normal(&verts)), vec![]),
            Act::Screen => {
                let v = &self.views[self.focus_view];
                let back = Mat3::from_mat4(self.scene.world(s.item)).inverse();
                let q = back * Mat3::from_quat(v.turn());
                let q = Mat3::from_cols(q.x_axis.normalize_or_zero(), q.y_axis.normalize_or_zero(), q.z_axis.normalize_or_zero());
                (mid(&verts), q, vec![])
            }
            Act::Local if s.kind.is_xform() => {
                let g: Vec<Group> = ops::clusters(m, self.mode)
                    .into_iter()
                    .map(|v| Group { center: mid(&v), frame: frame_on(normal(&v)), verts: v })
                    .collect();
                let f = g.first().map(|g| g.frame).unwrap_or(Mat3::IDENTITY);
                (g.first().map(|g| g.center).unwrap_or_default(), f, g)
            }
            _ => (mid(&verts), Mat3::IDENTITY, vec![]),
        }
    }

    /// Call before changing tool settings: stores undo and freezes the starting mesh.
    pub fn begin(&mut self) {
        let Some(s) = &self.sess else { return };
        let name = s.title();
        if !s.applied {
            // Pick up selections or edits made since the tool was chosen.
            let keep = s.params.clone();
            let center = (s.center, s.frame);
            let only = s.only.clone();
            let same = self.scene.get(s.item).and_then(|i| i.mesh()).is_some_and(|m| Arc::ptr_eq(m, &s.base));
            if !same {
                self.rebase();
                if let Some(s) = &mut self.sess {
                    s.params = keep;
                    (s.center, s.frame) = center;
                    s.only = only;
                }
            }
        }
        self.remember(name);
        if let Some(s) = &mut self.sess {
            s.applied = true;
        }
    }
    /// Recomputes the result from the tool's settings.
    pub fn refresh(&mut self) {
        let Some(s) = self.sess.clone() else { return };
        if !s.applied {
            return;
        }
        if self.note.1 {
            // What was wrong before may be right now.
            self.say(crate::ui::key_names(s.kind.hint()));
        }
        if self.item_mode() && s.kind.is_xform() {
            let x = xform_of(&s.params);
            let c = if s.params.has("cx") { s.params.v3(CEN) } else { s.center };
            let f = Mat4::from_mat3(s.frame);
            let d = Mat4::from_translation(c)
                * f
                * Mat4::from_scale_rotation_translation(x.scl, euler(x.rot), x.pos)
                * f.inverse()
                * Mat4::from_translation(-c);
            for (id, local) in &s.items {
                let up = self.scene.get(*id).and_then(|i| i.parent).map(|p| self.scene.world(p)).unwrap_or(Mat4::IDENTITY);
                let n = up.inverse() * d * up * *local;
                let (scl, q, pos) = n.to_scale_rotation_translation();
                let turned = x.rot != Vec3::ZERO;
                let (now, auto, ease) = (self.scene.time.now.round(), self.autokey, self.ease);
                if let Some(i) = self.scene.get_mut(*id) {
                    i.pos = pos;
                    i.scl = scl;
                    if turned {
                        i.rot = to_euler(q);
                    }
                    i.auto(now, 0..9, ease, auto);
                }
            }
            self.scene.follow();
            return;
        }
        let like = Poly { mat: self.cur_mat(), subd: false, ..Default::default() };
        let cx = Cx {
            mode: self.mode,
            falloff: self.falloff.clone(),
            sym: self.sym,
            side: s.side,
            frame: s.frame,
            groups: s.groups.clone(),
            only: s.only.clone(),
            view: s.view,
            like,
            pts: s.pts.clone(),
            text: s.text.clone(),
            back: s.back.clone(),
            home: self.scene.world(s.item),
        };
        if s.kind.is_measure() {
            return;
        }
        if !s.made.is_empty() {
            // The same items are made anew with the present settings.
            self.scene.items.retain(|i| !s.made.contains(&i.id));
            self.scene.next = s.made[0];
        }
        if s.kind == Kind::Skeleton {
            return self.joints(&s);
        }
        if s.params.has("as") {
            // Items that were moved go back first.
            if !s.kind.is_xform() {
                for (id, local) in &s.items {
                    let up = self.scene.get(*id).and_then(|i| i.parent).map(|p| self.scene.world(p)).unwrap_or(Mat4::IDENTITY);
                    if self.scene.world(*id) != up * *local {
                        self.scene.put(*id, up * *local);
                    }
                }
            }
            let make = s.params.u("as");
            if make == 3 && self.item_mode() {
                return self.move_items(&s, &cx);
            }
            if make == 1 || make == 2 || self.item_mode() {
                return self.item_copies(&s, &cx);
            }
        }
        let set = |app: &mut App, l: Vec<u32>| app.sess.as_mut().unwrap().made = l;
        set(self, vec![]);
        let made = tools::evaluate(s.kind, &s.base, &s.params, &cx)
            .map(|mut m| {
                if let Some(l) = s.land.as_ref().filter(|_| s.kind != Kind::Tack) {
                    hold(&s.base, &mut m, l, self.lift);
                }
                uv::carry(&s.base, &mut m);
                m
            })
            .and_then(|m| if m.pos.iter().all(|p| p.is_finite()) { Ok(m) } else { Err("These values are too extreme for this shape".into()) });
        match made {
            Ok(m) => {
                self.scene.set_mesh(s.item, m);
                if s.kind.eats_other() && s.base.sel_p.is_empty() {
                    for d in &s.drivers {
                        self.scene.get_mut(*d).unwrap().visible = false;
                    }
                }
            }
            Err(e) => {
                self.scene.get_mut(s.item).unwrap().what = What::Mesh(s.base.clone());
                self.warn(e);
            }
        }
    }
    fn joints(&mut self, s: &Session) {
        let home = self.scene.world(s.item);
        let mut up = s.root;
        let mut made = vec![];
        for p in &s.pts {
            let id = self.scene.add("Joint", What::Joint);
            let back = up.map(|u| self.scene.world(u).inverse()).unwrap_or(Mat4::IDENTITY);
            let i = self.scene.get_mut(id).unwrap();
            i.pos = (back * home).transform_point3(*p);
            i.parent = up;
            up = Some(id);
            made.push(id);
        }
        self.sess.as_mut().unwrap().made = made;
    }
    pub fn cur_mat(&self) -> u16 {
        self.mat_now().unwrap_or(0) as u16
    }

    // ------------------------------------------------------------ editing without a tool
    /// Changes the active mesh in one undo step. An error message undoes it again.
    pub fn edit(&mut self, name: &str, f: impl FnOnce(&mut Mesh, Mode) -> Result<(), String>) {
        let Some(id) = self.active() else {
            self.warn("Add a mesh first");
            return;
        };
        let keep = self.sess.as_ref().filter(|s| s.kind.is_xform()).map(|s| (s.kind, s.name));
        let mut m = (**self.scene.mesh().unwrap()).clone();
        let mode = if self.item_mode() { Mode::Poly } else { self.mode };
        match f(&mut m, mode) {
            Ok(()) => {
                uv::carry(self.scene.mesh().unwrap(), &mut m);
                self.remember(name);
                self.sess = None;
                self.end_fall();
                self.scene.set_mesh(id, m);
                self.say(name);
                match keep {
                    Some((_, Some(n))) => self.start_preset(extra::PRESETS.iter().position(|p| p.name == n).unwrap()),
                    Some((k, None)) => self.start_tool(k),
                    None => {}
                }
            }
            Err(e) => self.warn(e),
        }
    }
    fn need(m: &Mesh, mode: Mode) -> Result<(), String> {
        if m.sel_count(mode) == 0 { Err("Select something first".into()) } else { Ok(()) }
    }
    pub fn select_items(&mut self, ids: Vec<u32>) {
        self.scene.sel = ids;
        self.focus = Focus::Items;
        if self.sess.as_ref().is_some_and(|s| !s.applied || self.mode == Mode::Item) {
            let k = self.sess.as_ref().unwrap().kind;
            self.start_tool(k);
        }
    }

    pub fn open_path(&mut self, p: PathBuf, import: bool) {
        match io::open(&p) {
            Ok((s, note)) => {
                let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                self.drop_tool();
                if import {
                    self.remember("Import");
                    self.merge(s);
                } else {
                    self.scene = s;
                    self.hist = History::default();
                    self.dirty = false;
                    self.disp.clear();
                    self.geo.clear();
                    self.path = io::ours(&p).then(|| p.clone());
                    self.log = vec![format!("Open {name}")];
                }
                self.focus = Focus::Items;
                self.fit(None);
                self.say(if note.is_empty() { format!("Opened {name}") } else { format!("Opened {name}. {note}") });
            }
            Err(e) => self.warn(format!("Could not open the file: {e}")),
        }
    }
    fn merge(&mut self, mut o: Scene) {
        self.scene.settle();
        o.settle();
        let bm = self.scene.materials.len() as u16;
        let bi = self.scene.images.len();
        self.scene.images.extend(o.images.iter().cloned());
        self.scene.materials.extend(o.materials.iter().cloned());
        let mut to = HashMap::new();
        let mut new = vec![];
        for i in o.items.iter().filter(|i| i.mesh().is_some() || matches!(i.what, What::Group)) {
            let mut what = i.what.clone();
            if let What::Mesh(m) = &mut what {
                Arc::make_mut(m).polys.iter_mut().for_each(|p| p.mat += bm);
            }
            let id = self.scene.add(&i.name, what);
            to.insert(i.id, id);
            let t = self.scene.get_mut(id).unwrap();
            (t.pos, t.rot, t.scl, t.level, t.visible) = (i.pos, i.rot, i.scl, i.level, i.visible);
            t.parent = i.parent;
            new.push(id);
        }
        for id in &new {
            let t = self.scene.get_mut(*id).unwrap();
            t.parent = t.parent.and_then(|p| to.get(&p).copied());
        }
        if !new.is_empty() {
            self.scene.sel = vec![new[0]];
        }
        self.scene.join_layers(&o, bm as usize, bi, &to);
    }
    fn save_to(&mut self, p: PathBuf) -> bool {
        // A file of another program may hold things this program does not know, so it stays as it was beside the new one.
        let mut kept = String::new();
        if io::foreign(&p) {
            let stem = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
            let copy = (1..).map(|k| p.with_file_name(if k == 1 { format!("{stem} (original).lxo") } else { format!("{stem} (original {k}).lxo") })).find(|c| !c.exists()).unwrap();
            if let Err(e) = std::fs::copy(&p, &copy) {
                self.warn(format!("Could not keep a copy of the original file, so nothing was saved: {e}"));
                return false;
            }
            kept = format!(". The file from before is kept as {}", copy.file_name().unwrap_or_default().to_string_lossy());
        }
        match io::save(&p, &self.scene) {
            Ok(()) => {
                self.say(format!("Saved {}{kept}", p.file_name().unwrap_or_default().to_string_lossy()));
                self.path = Some(p);
                self.dirty = false;
                true
            }
            Err(e) => {
                self.warn(format!("Could not save: {e}"));
                false
            }
        }
    }
    pub fn save(&mut self, ask: bool) -> bool {
        match self.path.clone().filter(|_| !ask) {
            Some(p) => self.save_to(p),
            None => {
                let d = crate::io::FileDialog::new().add_filter("LXO scene", &["lxo"]).add_filter(format!("{} scene", io::APP), &[io::EXT]);
                let name = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or("Untitled.lxo".into());
                match d.set_file_name(name).save_file() {
                    Some(p) if io::ours(&p) => self.save_to(p),
                    // A name without one of the two endings becomes an LXO scene.
                    Some(p) => {
                        let mut n = p.file_name().unwrap_or_default().to_os_string();
                        n.push(".lxo");
                        self.save_to(p.with_file_name(n))
                    }
                    None => false,
                }
            }
        }
    }

    pub fn fit(&mut self, only: Option<(Vec3, Vec3)>) {
        let Some((a, b)) = only.or_else(|| self.bounds(None)) else {
            self.views.iter_mut().for_each(|v| {
                v.center = Vec3::ZERO;
                v.dist = crate::view::START;
            });
            return;
        };
        let r = ((b - a).length() * 0.5).max(1e-3);
        for v in &mut self.views {
            v.center = (a + b) * 0.5;
            v.dist = r / (crate::view::FOV * 0.5).sin() * 1.15;
        }
    }

    pub fn render(&mut self) {
        self.render_as(0);
    }

    // ------------------------------------------------------------ commands
    pub fn run(&mut self, c: Cmd) {
        let name = c.label();
        let items = self.item_mode();
        match c {
            Cmd::Tool(k) => self.start_tool(k),
            Cmd::Preset(i) => self.start_preset(i),
            Cmd::X(x) => self.run_ext(x),
            Cmd::Unit(k) => {
                self.start_tool(k);
                self.begin();
                self.refresh();
            }
            Cmd::Drop => {
                if self.on(Cmd::X(Ext::Sculpt)) {
                    self.paint.brush = None;
                }
                self.drop_tool()
            }
            Cmd::Apply => {
                if self.sess.as_ref().is_some_and(|s| s.applied) {
                    self.rebase();
                }
                self.begin();
                self.refresh();
            }
            Cmd::Reset => {
                if let Some(s) = &self.sess {
                    let (k, applied) = (s.kind, s.applied);
                    if applied {
                        self.begin();
                        let s = self.sess.as_mut().unwrap();
                        let c = s.center;
                        s.params = k.defaults();
                        s.pts.clear();
                        if k.is_deform() {
                            s.params.set3(CEN, c);
                        }
                        self.refresh();
                    } else {
                        self.start_tool(k);
                    }
                }
            }
            Cmd::Mode(m) => {
                self.mode = m;
                if matches!(m, crate::mesh::Mode::Vert | crate::mesh::Mode::Edge | crate::mesh::Mode::Poly) {
                    self.how.last = m;
                }
                self.hover = None;
                match self.sess.as_ref().map(|s| s.kind) {
                    Some(k) if k.is_xform() => self.start_tool(k),
                    _ => self.drop_tool(),
                }
                if m == Mode::Item {
                    self.focus = Focus::Items;
                }
            }
            Cmd::New => {
                self.drop_tool();
                self.scene = Scene::start();
                self.hist = History::default();
                self.path = None;
                self.dirty = false;
                self.focus = Focus::Items;
                self.log.clear();
                self.disp.clear();
                self.geo.clear();
                self.job = None;
                self.fit(None);
                self.say("New scene");
            }
            Cmd::Open | Cmd::Import => {
                let d = crate::io::FileDialog::new()
                    .add_filter("Scenes and models", &["lxo", "lxl", "lxp", io::EXT, io::OLD_EXT, "obj"])
                    .add_filter("LXO scenes", &["lxo", "lxl", "lxp"])
                    .add_filter("OBJ models", &["obj"]);
                if let Some(p) = d.pick_file() {
                    self.open_path(p, c == Cmd::Import);
                }
            }
            Cmd::Save => {
                self.save(false);
            }
            Cmd::SaveAs => {
                self.save(true);
            }
            Cmd::ExportObj | Cmd::ExportStl => {
                let e = if c == Cmd::ExportObj { "obj" } else { "stl" };
                if let Some(p) = crate::io::FileDialog::new().add_filter(e.to_uppercase(), &[e]).set_file_name(format!("Untitled.{e}")).save_file() {
                    let r = if e == "obj" { io::save_obj(&p, &self.scene) } else { io::save_stl(&p, &self.scene) };
                    match r {
                        Ok(()) => self.say(format!("Exported {}", p.file_name().unwrap_or_default().to_string_lossy())),
                        Err(e) => self.warn(format!("Could not export: {e}")),
                    }
                }
            }
            Cmd::Quit => self.quit = true,
            Cmd::Undo | Cmd::Redo => {
                let now = self.state();
                let r = if c == Cmd::Undo { self.hist.back(now) } else { self.hist.forward(now) };
                match r {
                    Some((n, s)) => {
                        self.end_fall();
                        if let Some((now, before)) = s.fall {
                            self.falloff = now;
                            self.how.kept = Some(before);
                        }
                        self.scene = s.scene;
                        self.sess = s.sess;
                        self.mode = s.mode;
                        self.hover = None;
                        self.dirty = true;
                        self.last_edit.1.clear();
                        self.check_picked();
                        self.say(format!("{name} {n}"));
                    }
                    None => self.say(format!("Nothing to {}", name.to_lowercase())),
                }
            }
            Cmd::Copy | Cmd::Cut => {
                let Some(m) = self.scene.mesh() else { return };
                let mut l = m.sel_p.clone();
                if self.mode.comp() != Mode::Poly && !items {
                    let f = m.vert_flags(&m.sel_as_verts(self.mode));
                    l = (0..m.polys.len() as u32).filter(|p| m.polys[*p as usize].v.iter().all(|v| f[*v as usize])).collect();
                }
                if l.is_empty() {
                    l = m.work_polys();
                }
                if l.is_empty() {
                    return self.warn("There is nothing to copy");
                }
                self.clip = Some(ops::extract(m, &l));
                self.say(format!("Copied {} polygons", l.len()));
                if c == Cmd::Cut {
                    self.edit("Cut", |m, _| {
                        m.sel_p = l;
                        ops::delete(m, Mode::Poly);
                        Ok(())
                    });
                }
            }
            Cmd::Paste => {
                let Some(clip) = self.clip.clone() else { return self.say("There is nothing to paste") };
                if items {
                    self.remember(&name);
                    let id = self.scene.add("Mesh", What::Mesh(clip.into()));
                    self.scene.sel = vec![id];
                } else {
                    self.edit(&name, |m, _| {
                        let (_, p) = m.append(&clip);
                        m.clear_sel();
                        m.sel_p = (p..m.polys.len() as u32).collect();
                        Ok(())
                    });
                }
            }
            Cmd::Delete if items => {
                if self.scene.sel.is_empty() {
                    return;
                }
                self.remember("Delete Item");
                self.drop_tool();
                let l = self.scene.sel.clone();
                self.scene.delete_items(&l);
                self.scene.sel = self.scene.items.first().map(|i| i.id).into_iter().collect();
            }
            Cmd::Delete | Cmd::Remove | Cmd::Collapse => self.edit(&name, |m, mode| {
                if m.sel_count(mode) == 0 {
                    if c != Cmd::Delete {
                        return Err("Select something first".into());
                    }
                    // Nothing selected means everything.
                    *m = Mesh::default();
                    return Ok(());
                }
                match c {
                    Cmd::Delete => ops::delete(m, mode),
                    Cmd::Remove => ops::remove(m, mode),
                    _ => {
                        let g = if mode == Mode::Vert { vec![m.sel_v.clone()] } else { ops::clusters(m, mode) };
                        ops::join_verts(m, &g, true);
                        m.clear_sel();
                    }
                }
                Ok(())
            }),
            Cmd::SelNone => {
                let Some(m) = self.scene.mesh() else { return };
                if m.sel_v.is_empty() && m.sel_e.is_empty() && m.sel_p.is_empty() {
                    return;
                }
                self.edit("Deselect", |m, _| {
                    m.clear_sel();
                    Ok(())
                });
            }
            Cmd::SelAll if items => self.scene.sel = self.scene.items.iter().map(|i| i.id).collect(),
            Cmd::SelAll | Cmd::Invert | Cmd::Connected | Cmd::Grow | Cmd::Shrink | Cmd::Loop | Cmd::Ring | Cmd::LoopNext | Cmd::LoopPrev => {
                self.edit(&format!("Select {name}"), |m, mode| {
                    match c {
                        Cmd::SelAll => sel::all(m, mode),
                        Cmd::Invert => sel::invert(m, mode),
                        Cmd::Connected => sel::connected(m, mode),
                        Cmd::Grow => sel::grow(m, mode),
                        Cmd::Shrink => sel::shrink(m, mode),
                        Cmd::Loop => {
                            Self::need(m, mode)?;
                            sel::select_loop(m, mode)?
                        }
                        _ if mode != Mode::Edge || m.sel_e.is_empty() => return Err("Select edges first".into()),
                        Cmd::Ring => sel::ring(m),
                        _ => sel::step_loop(m, c == Cmd::LoopNext),
                    }
                    Ok(())
                })
            }
            Cmd::Boundary => {
                self.edit("Select Boundary", |m, _| {
                    sel::boundary(m);
                    Ok(())
                });
                self.run(Cmd::Mode(Mode::Edge));
            }
            Cmd::Convert(to) => {
                self.edit(&name, |m, mode| {
                    sel::convert(m, mode, to);
                    Ok(())
                });
                self.run(Cmd::Mode(to));
            }
            Cmd::Hide if items => {
                self.remember(&name);
                for i in self.scene.sel.clone() {
                    self.scene.get_mut(i).unwrap().visible = false;
                }
            }
            Cmd::Unhide if items => {
                self.remember(&name);
                self.scene.items.iter_mut().for_each(|i| i.visible = true);
            }
            Cmd::Hide | Cmd::HideRest | Cmd::HideSwap | Cmd::Unhide => self.edit(&name, |m, mode| {
                let f = m.vert_flags(&m.sel_as_verts(mode));
                let sel = m.poly_flags(&m.sel_p);
                for (i, p) in m.polys.iter_mut().enumerate() {
                    let on = if mode.comp() == Mode::Poly { sel[i] } else { p.v.iter().any(|v| f[*v as usize]) };
                    p.hidden = match c {
                        Cmd::Hide => p.hidden || on,
                        Cmd::HideRest => p.hidden || !on,
                        Cmd::HideSwap => !p.hidden,
                        _ => false,
                    };
                }
                m.clear_sel();
                Ok(())
            }),
            Cmd::Subd => {
                self.edit(&name, |m, _| {
                    let l = m.work_polys();
                    let on = l.iter().any(|p| !m.polys[*p as usize].subd);
                    l.iter().for_each(|p| m.polys[*p as usize].subd = on);
                    if l.is_empty() { Err("There are no polygons yet".into()) } else { Ok(()) }
                });
            }
            Cmd::Subdivide(how) => self.edit(&name, |m, _| {
                if m.work_polys().iter().map(|p| m.polys[*p as usize].v.len()).sum::<usize>() > 3_000_000 {
                    return Err("That would make too many polygons".into());
                }
                tools::subdivide(m, how);
                Ok(())
            }),
            Cmd::Triple | Cmd::Quadruple | Cmd::MergePolys | Cmd::Flip | Cmd::Unify => self.edit(&name, |m, _| {
                let l = m.work_polys();
                match c {
                    Cmd::Triple => ops::triple(m, &l),
                    Cmd::Quadruple => ops::quadruple(m, &l),
                    Cmd::Flip => ops::flip(m, &l),
                    Cmd::Unify => ops::unify(m, &l),
                    _ => {
                        if m.sel_p.len() < 2 {
                            return Err("Select at least two neighbouring polygons".into());
                        }
                        ops::merge_polys(m, &l)
                    }
                }
                Ok(())
            }),
            Cmd::Spin => self.edit(&name, |m, _| {
                Self::need(m, Mode::Edge)?;
                ops::spin_edges(m);
                Ok(())
            }),
            Cmd::MakePoly => {
                let back = Mat3::from_mat4(self.model()).inverse();
                let look = back * -(Mat3::from_quat(self.views[self.focus_view].turn()).z_axis);
                let like = Poly { mat: self.cur_mat(), ..Default::default() };
                self.edit(&name, |m, mode| {
                    let mut v = if mode == Mode::Vert { m.sel_v.clone() } else { vec![] };
                    if mode == Mode::Edge {
                        let c = ops::chains(&m.sel_e);
                        // One run of edges closes up; two separate edges form a quad.
                        v = c.iter().flat_map(|c| c.0.clone()).collect();
                        if let [a, b] = &c[..]
                            && a.0.len() == 2
                            && b.0.len() == 2
                        {
                            let p = |i: u32| m.pos[i as usize];
                            let cross = p(a.0[1]).distance(p(b.0[0])) + p(a.0[0]).distance(p(b.0[1]))
                                > p(a.0[1]).distance(p(b.0[1])) + p(a.0[0]).distance(p(b.0[0]));
                            if cross {
                                v = vec![a.0[0], a.0[1], b.0[1], b.0[0]];
                            }
                        }
                    }
                    let like = if v.is_empty() { like } else { m.topo().vpolys[v[0] as usize].first().map(|p| m.polys[*p as usize].clone()).unwrap_or(like) };
                    ops::make_polygon(m, &v, look, &like)?;
                    Ok(())
                });
            }
            Cmd::Close => self.edit(&name, |m, mode| {
                if ops::close_holes(m, mode) == 0 { Err("There is no hole to close here".into()) } else { Ok(()) }
            }),
            Cmd::Connect => self.edit(&name, |m, mode| {
                let v = m.sel_as_verts(mode);
                if mode.comp() == Mode::Poly || v.len() < 2 {
                    return Err("Select two vertices of the same polygon first".into());
                }
                if ops::connect_verts(m, &v) == 0 { Err("These vertices do not share a polygon that can be split".into()) } else { Ok(()) }
            }),
            Cmd::SplitOff => self.edit(&name, |m, mode| {
                Self::need(m, mode)?;
                ops::split_off(m, mode);
                Ok(())
            }),
            Cmd::Join | Cmd::JoinAvg => self.edit(&name, |m, mode| {
                Self::need(m, mode)?;
                let v = m.sel_as_verts(mode);
                ops::join_verts(m, &[v], c == Cmd::JoinAvg);
                Ok(())
            }),
            Cmd::AddPoint => self.edit(&name, |m, _| {
                Self::need(m, Mode::Edge)?;
                let e = m.sel_e.clone();
                ops::add_edge_points(m, &e, 0.5);
                Ok(())
            }),
            Cmd::Center(_) | Cmd::CenterAll | Cmd::Drop0 => self.edit(&name, |m, mode| {
                let v = m.work_verts(mode);
                let (a, b) = m.bounds(&v).ok_or("There is nothing here yet")?;
                let mut d = -(a + b) * 0.5;
                match c {
                    Cmd::Center(k) => (0..3).filter(|i| *i != k).for_each(|i| d[i] = 0.0),
                    Cmd::Drop0 => d = Vec3::new(0.0, -a.y, 0.0),
                    _ => {}
                }
                v.iter().for_each(|i| m.pos[*i as usize] += d);
                Ok(())
            }),
            Cmd::Cleanup => {
                let mut told = String::new();
                self.edit(&name, |m, _| {
                    let (v0, p0) = (m.pos.len(), m.polys.len());
                    let all: Vec<u32> = (0..m.pos.len() as u32).collect();
                    ops::merge_verts(m, &all, 1e-6, false);
                    let mut seen = std::collections::HashSet::new();
                    let keep: Vec<bool> = (0..m.polys.len())
                        .map(|i| {
                            let mut k = m.polys[i].v.clone();
                            k.sort_unstable();
                            m.polys[i].v.len() >= 3 && m.area(i) > 1e-14 && seen.insert(k)
                        })
                        .collect();
                    m.retain_polys(&keep);
                    let used = m.used();
                    m.retain_verts(&used);
                    told = format!("Removed {} vertices and {} polygons", v0 - m.pos.len(), p0 - m.polys.len());
                    Ok(())
                });
                self.say(told);
            }
            Cmd::NewMesh | Cmd::NewGroup | Cmd::NewSun | Cmd::NewLamp => {
                self.remember(&name);
                self.drop_tool();
                let (n, w) = match c {
                    Cmd::NewMesh => ("Mesh", What::Mesh(Default::default())),
                    Cmd::NewGroup => ("Group", What::Group),
                    Cmd::NewSun => ("Directional Light", What::Light(Light::default())),
                    _ => ("Point Light", What::Light(Light { point: true, power: 10.0, soft: 0.05, ..Default::default() })),
                };
                let id = self.scene.add(n, w);
                let i = self.scene.get_mut(id).unwrap();
                if matches!(c, Cmd::NewSun | Cmd::NewLamp) {
                    i.pos = Vec3::new(0.0, 2.0, 0.0);
                    i.rot = Vec3::new(-60.0, 30.0, 0.0);
                }
                self.scene.sel = vec![id];
                self.focus = Focus::Items;
                self.right = RightTab::Items;
            }
            Cmd::Duplicate => {
                if !items {
                    self.run(Cmd::Copy);
                    self.run(Cmd::Paste);
                    return;
                }
                self.copy_items(&name, false);
            }
            Cmd::Parent | Cmd::Unparent => {
                let l = self.scene.sel.clone();
                if c == Cmd::Parent && l.len() < 2 {
                    return self.warn("Select the items first and their new parent last");
                }
                self.remember(&name);
                self.drop_tool();
                let up = (c == Cmd::Parent).then(|| *l.last().unwrap());
                for i in l {
                    if Some(i) != up {
                        self.reparent(i, up);
                    }
                }
            }
            Cmd::Fit => self.fit(None),
            Cmd::FitSel => {
                let b = if items {
                    self.bounds(Some(&self.scene.sel.clone()))
                } else {
                    let w = self.model();
                    self.scene.mesh().and_then(|m| {
                        let v = m.work_verts(self.mode);
                        let mut it = v.iter().map(|v| w.transform_point3(m.pos[*v as usize]));
                        let f = it.next()?;
                        Some(it.fold((f, f), |(a, b), p| (a.min(p), b.max(p))))
                    })
                };
                self.fit(b);
            }
            Cmd::Material => self.open_form(crate::forms::Form::Material),
            Cmd::Render => self.render(),
            Cmd::Quad => self.quad = !self.quad,
            Cmd::Look(l) => {
                let v = &mut self.views[self.focus_view];
                // Pressing the same key again looks from the other side.
                v.look = match (l, v.look == l) {
                    (Look::Top, true) => Look::Bottom,
                    (Look::Front, true) => Look::Back,
                    (Look::Right, true) => Look::Left,
                    (Look::Perspective, true) => Look::Camera,
                    _ => l,
                };
            }
        }
    }

    pub fn reparent(&mut self, id: u32, up: Option<u32>) {
        if up.is_some_and(|u| self.scene.is_under(u, id)) {
            return;
        }
        // The item stays where it is.
        let w = self.scene.world(id);
        let p = up.map(|u| self.scene.world(u)).unwrap_or(Mat4::IDENTITY);
        let (s, q, t) = (p.inverse() * w).to_scale_rotation_translation();
        let i = self.scene.get_mut(id).unwrap();
        (i.parent, i.pos, i.rot, i.scl) = (up, t, to_euler(q), s);
    }

    /// Adds, removes or replaces parts of the selection.
    pub fn pick(&mut self, l: &[Pick], add: bool) {
        let Some(id) = self.active() else { return };
        let mut m = (**self.scene.mesh().unwrap()).clone();
        let mode = self.mode;
        fn put<T: PartialEq + Copy + std::hash::Hash + Eq>(list: &mut Vec<T>, new: Vec<T>, add: bool) {
            let s: std::collections::HashSet<T> = if add { list.iter().copied().collect() } else { new.iter().copied().collect() };
            if add {
                let mut s = s;
                list.extend(new.into_iter().filter(|x| s.insert(*x)));
            } else {
                list.retain(|x| !s.contains(x));
            }
        }
        match mode.comp() {
            Mode::Vert => put(&mut m.sel_v, l.iter().filter_map(|p| if let Pick::Vert(v) = p { Some(*v) } else { None }).collect(), add),
            Mode::Edge => put(&mut m.sel_e, l.iter().filter_map(|p| if let Pick::Edge(v) = p { Some(*v) } else { None }).collect(), add),
            _ => {
                let mut v: Vec<u32> = l.iter().filter_map(|p| if let Pick::Poly(v) = p { Some(*v) } else { None }).collect();
                if mode == Mode::Mat {
                    // Material mode takes every polygon with the same material, part or selection set.
                    let mats: std::collections::HashSet<u16> = v.iter().map(|p| m.polys[*p as usize].mat).collect();
                    let parts: std::collections::HashSet<u16> = v.iter().map(|p| m.polys[*p as usize].part).collect();
                    let tags = v.iter().fold(0, |t, p| t | m.polys[*p as usize].tag);
                    let tag = self.how.tag;
                    let same = |p: &crate::mesh::Poly| match tag {
                        1 => parts.contains(&p.part),
                        2 => p.tag & tags != 0,
                        _ => mats.contains(&p.mat),
                    };
                    v = (0..m.polys.len() as u32).filter(|p| same(&m.polys[*p as usize]) && !m.polys[*p as usize].hidden).collect();
                    if let (Some(k), 0) = (mats.iter().next(), tag) {
                        self.focus_mat(*k as usize);
                    }
                }
                put(&mut m.sel_p, v, add)
            }
        }
        if let (Some(a), true) = (self.sym, add) {
            sel::mirror_pick(&mut m, mode, a);
        }
        self.scene.set_mesh(id, m);
    }

    /// Gives the selected polygons a material, making it when the name is new.
    pub fn set_material(&mut self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        self.show_colors();
        let k = self.scene.materials.iter().position(|m| m.name == name);
        let new = k.is_none();
        let k = k.unwrap_or(self.scene.materials.len());
        self.edit("Set Material", |m, _| {
            let l = m.work_polys();
            l.iter().for_each(|p| m.polys[*p as usize].mat = k as u16);
            Ok(())
        });
        if new && k == self.scene.materials.len() {
            // Every new material starts with its own soft colour so parts can be told apart.
            let h = k as f32 * 0.618_034;
            let c = |o: f32| 0.55 + 0.35 * ((h + o) * std::f32::consts::TAU).cos();
            self.scene.materials.push(Material { name: name.into(), diff_col: [c(0.0), c(0.33), c(0.67)], ..Default::default() });
        }
        self.scene.settle();
        self.scene.need_group(k);
        self.focus_mat(k);
        self.right = RightTab::Shading;
    }
    /// The solid look has no colours; anything about colours needs another one.
    pub fn show_colors(&mut self) {
        use crate::view::Style;
        self.views.iter_mut().filter(|v| v.style == Style::Solid).for_each(|v| v.style = Style::Default);
    }
    pub fn unit_scale(at: f32) -> f32 {
        // Grid steps of 1, 2 and 5 that look roughly 40 pixels wide.
        let t = at * 40.0;
        let p = 10f32.powf(t.log10().floor());
        [1.0, 2.0, 5.0, 10.0].into_iter().map(|k| k * p).find(|s| *s >= t).unwrap_or(p * 10.0)
    }
}

/// Prepared situations for taking test pictures of the window.
impl App {
    pub fn demo(&mut self, what: &str) {
        for step in what.split(',') {
            let (k, v) = step.split_once('=').unwrap_or((step, ""));
            let num: f32 = v.parse().unwrap_or(0.0);
            let kind = |n: &str| Kind::ALL.iter().copied().find(|k| format!("{k:?}").eq_ignore_ascii_case(n));
            match k {
                "unit" => {
                    if let Some(k) = kind(v) {
                        self.run(Cmd::Unit(k))
                    }
                }
                "tool" => {
                    if let Some(k) = kind(v) {
                        self.start_tool(k)
                    }
                }
                "mode" => self.run(Cmd::Mode(match v {
                    "v" => Mode::Vert,
                    "e" => Mode::Edge,
                    "i" => Mode::Item,
                    "m" => Mode::Mat,
                    _ => Mode::Poly,
                })),
                "poly" => self.pick(&[Pick::Poly(num as u32)], true),
                "vert" => self.pick(&[Pick::Vert(num as u32)], true),
                "edge" => {
                    let e = self.scene.mesh().and_then(|m| m.topo().edges.get(num as usize).copied());
                    if let Some(e) = e {
                        self.pick(&[Pick::Edge(e)], true)
                    }
                }
                "drop" => self.drop_tool(),
                "subd" => self.run(Cmd::Subd),
                "loop" => self.run(Cmd::Loop),
                "all" => self.run(Cmd::SelAll),
                "none" => self.run(Cmd::SelNone),
                "fit" => self.fit(None),
                "quad" => self.quad = true,
                "wire" => self.views[1].style = crate::view::Style::Wire,
                "style" => self.views[1].style = crate::view::Style::ALL.iter().find(|s| s.1.eq_ignore_ascii_case(v)).map(|s| s.0).unwrap_or(crate::view::Style::Solid),
                "say" => self.run_line(v),
                "preview" => self.preview = true,
                "uvs" => self.show_uv = true,
                "wide" => self.desk.wide = true,
                "cam" => self.views[1].look = Look::Camera,
                "mat" => self.set_material(v),
                "render" => self.render(),
                // A layer by its kind, with what it changes and how strongly: checker:diffColor:0.5
                "layer" => {
                    let p: Vec<&str> = v.split(':').collect();
                    self.demo_layer(p[0], p.get(1).copied(), p.get(2).and_then(|x| x.parse().ok()));
                }
                "out" => self.out = Some(num as usize),
                "help" => self.show_help = true,
                "tab" => match v {
                    "shading" => self.bring_pane(Pane::Shading),
                    "lists" => self.low = LowTab::Lists,
                    "groups" => self.right = RightTab::Groups,
                    "images" => self.right = RightTab::Images,
                    "channels" => self.bring_pane(Pane::Channels),
                    _ => {
                        if let Some(t) = LeftTab::ALL.iter().find(|t| t.label().eq_ignore_ascii_case(v)) {
                            self.show_tab(*t);
                        }
                    }
                },
                "shelf" => {
                    if let Some(t) = Shelf::ALL.iter().find(|t| format!("{t:?}").eq_ignore_ascii_case(v)) {
                        self.go_shelf(*t);
                    }
                }
                // Any command by its name, any item by its place in the list, points as x:y:z.
                "run" => {
                    if let Some(c) = Cmd::all().into_iter().find(|c| c.label().eq_ignore_ascii_case(v)) {
                        self.run(c);
                    }
                }
                "item" => {
                    if let Some(i) = self.scene.items.get(num as usize) {
                        self.scene.sel.retain(|x| *x != i.id);
                        self.scene.sel.push(i.id);
                    }
                }
                "one" => {
                    if let Some(i) = self.scene.items.get(num as usize) {
                        self.scene.sel = vec![i.id];
                    }
                }
                "pt" => {
                    let c: Vec<f32> = v.split(':').filter_map(|x| x.parse().ok()).collect();
                    if let (Some(_), &[x, y, z]) = (&self.sess, &c[..]) {
                        self.begin();
                        self.sess.as_mut().unwrap().pts.push(Vec3::new(x, y, z));
                        self.refresh();
                    }
                }
                "names" => self.names = true,
                // A word of the toolboxes; spaces are written as underscores.
                "kit" => _ = self.kit_do(&v.replace('_', " ")),
                // A setting of the chosen fur layer or particle item.
                "set" => {
                    let (n, x) = v.split_once(':').unwrap_or((v, "1"));
                    let x = x.parse().unwrap_or(1.0);
                    let layer = self.picked.last().copied();
                    if let Some(crate::shade::Kind::Fur(f)) = layer.and_then(|l| self.scene.layer_mut(l)).map(|l| &mut l.kind) {
                        f.p.set(n, x);
                    } else if let Some(What::Grains(g)) = self.scene.sel.last().copied().and_then(|i| self.scene.get_mut(i)).map(|i| &mut i.what) {
                        g.p.set(n, x);
                    }
                }
                "at" => {
                    let c: Vec<f32> = v.split(':').filter_map(|x| x.parse().ok()).collect();
                    if let (Some(i), &[x, y, z]) = (self.scene.sel.last().copied().and_then(|i| self.scene.get_mut(i)), &c[..]) {
                        i.pos = Vec3::new(x, y, z);
                    }
                }
                "menu" => self.open_menu = v.into(),
                "about" => self.show_about = true,
                "zoom" => self.ctx.set_zoom_factor(num.clamp(0.5, 3.0)),
                "time" => self.scene.go_to(num),
                "script" => {
                    self.script.text = "clear();\nfor i in 0..5 {\n  cube(i * 1.2, 0.5, 0.0, 1.0);\n}\nprint(\"five cubes\");".into();
                    self.run_script();
                }
                "brush" => {
                    if let Some(b) = crate::paint::Brush::ALL.iter().find(|b| b.label().eq_ignore_ascii_case(v)) {
                        self.paint.brush = Some(*b);
                    }
                }
                "fall" => {
                    self.falloff.kind = Fall::ALL.iter().find(|f| f.1.eq_ignore_ascii_case(v)).map(|f| f.0).unwrap_or(Fall::None);
                    self.fall_fit(1);
                }
                _ => {
                    // Anything else is a setting of the active tool.
                    let key = self.sess.as_ref().and_then(|s| s.params.0.iter().find(|a| a.key == k)).map(|a| a.key);
                    if let Some(key) = key {
                        self.begin();
                        self.sess.as_mut().unwrap().params.set(key, num);
                        self.refresh();
                    }
                }
            }
        }
    }
}
