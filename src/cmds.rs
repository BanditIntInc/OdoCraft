//! The second set of commands: selections, curves, textures, setup, animation, pictures.
use crate::anim::LinkKind;
use crate::app::*;
use crate::mesh::*;
use crate::render::{Eye, Job};
use crate::scene::*;
use crate::tools::to_euler;
use crate::{curve, forms, io, more, ops, pick, sdf, sel, uv};
use glam::{Mat4, Vec2, Vec3};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ext {
    /// Opens a window that asks for settings.
    Ask(crate::forms::Form),
    ShowVerts,
    EdgeLock,
    EdgeFlow,
    Redirect,
    SpinQuad,
    Winding,
    /// Curves of one kind into another, see `rows::RECAST`.
    Recast(usize),
    Detri,
    CollapseAll,
    /// Two axes at once: XY, YZ, ZX.
    Center2(usize),
    /// The centre goes to a side of the box around the mesh, see `rows::SIDES`.
    BoxSide(usize),
    /// Position, rotation, scale or everything back to the start.
    Zero(usize),
    NewCamera,
    RenderView,
    Sculpt,
    RelaxAsk,
    /// Copies items with everything that hangs on them.
    DupTree,
    NextMode,
    ItemMode,
    CloseLoop,
    CondLoop,
    CondTool,
    /// 0 linear, 1 radial, 2 vertex map, 3 lasso
    FallPick(usize),
    Convert,
    CoplanarTool,
    CoplanarEdges,
    Colinear,
    Shortest,
    Diagonal,
    SharpAsk,
    Sets,
    SetAssign,
    SetGroup,
    SetUse,
    SetDelete,
    Lazy,
    InvertConnected,
    Sharp,
    Level,
    Between,
    More,
    Less,
    ByFalloff,
    Mirrored,
    Store,
    Freeze,
    Unsubdivide,
    Fan,
    FlattenNgons,
    EdgesToCurves,
    Unbevel,
    FixBlack,
    Zip,
    MergeMeshes,
    UnmergeMeshes,
    Instance,
    Dims,
    RulerSel,
    Part,
    CurveClose,
    CurveOpen,
    CurveFill,
    CurveFlip,
    CurveTo(usize),
    Uv(usize),
    UvFit,
    UvPack,
    UvFlip(bool),
    UvTurn,
    UvSew,
    UvRelax,
    UvClear,
    Checker,
    TexNew,
    TexLoad,
    TexSave,
    TexClear,
    Constrain,
    Bind,
    Unbind,
    MirrorJoints,
    Match(usize),
    PivotCenter,
    CenterItem,
    FreezeXform,
    Link(LinkKind),
    Unlink,
    Key(usize),
    KeyDelete,
    KeyNext,
    KeyPrev,
    First,
    Last,
    Play,
    PoseStore,
    RenderAnim,
    Pano,
    PanoStereo,
    Stereo,
}
impl Ext {
    pub fn all() -> Vec<Ext> {
        use Ext::*;
        let mut l = vec![
            Sculpt, RelaxAsk, DupTree, NextMode, ItemMode, CloseLoop, CondLoop, CondTool, FallPick(0), FallPick(1), FallPick(2), FallPick(3), Convert, CoplanarTool, CoplanarEdges, Colinear, Shortest, Diagonal, SharpAsk, Sets,
            SetAssign, SetGroup, SetUse, SetDelete, Lazy,
            InvertConnected, Sharp, Level, Between, More, Less, ByFalloff, Mirrored, Store, Freeze, Unsubdivide, Fan, FlattenNgons, EdgesToCurves, Unbevel, FixBlack, Zip, MergeMeshes, UnmergeMeshes,
            Instance, Dims, RulerSel, Part, CurveClose, CurveOpen, CurveFill, CurveFlip, UvFit, UvPack, UvFlip(false), UvFlip(true), UvTurn, UvSew, UvRelax, UvClear, Checker, TexNew, TexLoad, TexSave, TexClear,
            Constrain, Bind, Unbind, MirrorJoints, PivotCenter, CenterItem, FreezeXform, Unlink, KeyDelete, KeyNext, KeyPrev, First, Last, Play, PoseStore, RenderAnim, Pano, PanoStereo, Stereo,
        ];
        l.extend(crate::forms::Form::ALL.map(Ask));
        l.extend([ShowVerts, EdgeLock, EdgeFlow, Redirect, SpinQuad, Winding, Detri, CollapseAll, NewCamera, RenderView]);
        l.extend((0..crate::rows::RECAST.len()).map(Recast));
        l.extend((0..3).map(Center2));
        l.extend((0..7).map(BoxSide));
        l.extend((0..4).map(Zero));
        l.extend((0..3).flat_map(|i| [CurveTo(i), Match(i)]));
        l.extend((0..uv::WAYS.len()).map(Uv));
        l.extend((0..4).map(Key));
        l.extend(LinkKind::ALL.iter().map(|k| Link(k.0)));
        l
    }
    pub fn label(self) -> String {
        use Ext::*;
        match self {
            Ask(f) => return f.label(),
            ShowVerts => "Show Vertices",
            EdgeLock => "Retopo Edge Lock",
            EdgeFlow => "Retopo Edge Flow",
            Redirect => "Diagonal Re-Direct",
            SpinQuad => "Spin Quad",
            Winding => "Align Winding",
            Recast(i) => crate::rows::RECAST[i.min(5)].2,
            Detri => "Detriangulate",
            CollapseAll => "Collapse Selection",
            Center2(i) => ["Center XY", "Center YZ", "Center ZX"][i.min(2)],
            BoxSide(i) => return format!("Center to Box {}", crate::rows::SIDES[i.min(6)]),
            Zero(i) => ["Reset Position", "Reset Rotation", "Reset Scale", "Reset All"][i.min(3)],
            NewCamera => "New Camera",
            RenderView => "Render Current View",
            InvertConnected => "Invert Connected",
            Sculpt => "Sculpt",
            RelaxAsk => "Relax Mesh...",
            DupTree => "Duplicate Hierarchy",
            NextMode => "Next Selection Mode",
            ItemMode => "Items and Back",
            CloseLoop => "Close Loop",
            CondLoop => "Conditional Loop",
            CondTool => "Conditional Loop Tool",
            FallPick(k) => crate::select::FALLS[k.min(3)],
            Convert => "Convert",
            CoplanarTool => "Coplanar Polygons Tool",
            CoplanarEdges => "Coplanar Edges...",
            Colinear => "Colinear Vertices...",
            Shortest => "Shortest Path",
            Diagonal => "Diagonal...",
            SharpAsk => "Sharp...",
            Sets => "Selection Sets",
            SetAssign => "Assign Selection Set...",
            SetGroup => "Create Selection Set Group...",
            SetUse => "Use Selection Set...",
            SetDelete => "Delete Selection Set...",
            Lazy => "Lazy Selection",
            Sharp => "Sharp Edges",
            Level => "Coplanar / Colinear",
            Between => "Between",
            More => "More",
            Less => "Less",
            ByFalloff => "From Falloff",
            Mirrored => "Symmetrical",
            Store => "Store Selection",
            Freeze => "Freeze Subdivision",
            Unsubdivide => "UnSubdivide",
            Fan => "Triple Fan",
            FlattenNgons => "Flatten Ngons",
            EdgesToCurves => "Edges to Curves",
            Unbevel => "Unbevel",
            FixBlack => "Fix Black Dots",
            Zip => "Edge Zip",
            MergeMeshes => "Merge Meshes",
            UnmergeMeshes => "Unmerge Mesh",
            Instance => "Instance",
            Dims => "Dimensions",
            RulerSel => "Add Ruler - Selected Components",
            Part => "Set Part",
            CurveClose => "Make Closed",
            CurveOpen => "Make Open",
            CurveFill => "Curve Fill",
            CurveFlip => "Reverse Curve",
            CurveTo(0) => "Convert to Curve",
            CurveTo(1) => "Convert to Bezier",
            CurveTo(_) => "Convert to B-Spline",
            Uv(i) => return format!("{} Projection", uv::WAYS[i]).replace("Unwrap Projection", "Unwrap").replace("Atlas Projection", "Atlas Map"),
            UvFit => "Fit UVs",
            UvPack => "Pack UVs",
            UvFlip(false) => "Flip U",
            UvFlip(true) => "Flip V",
            UvTurn => "Rotate 90",
            UvSew => "Sew Selected",
            UvRelax => "Relax UVs",
            UvClear => "Clear UVs",
            Checker => "Checker Texture",
            TexNew => "New Texture",
            TexLoad => "Load Texture...",
            TexSave => "Save Texture...",
            TexClear => "Remove Texture",
            Constrain => "Background Constraint",
            Bind => "Bind Mesh",
            Unbind => "Unbind Mesh",
            MirrorJoints => "Mirror Joints",
            Match(0) => "Match Position",
            Match(1) => "Match Rotation",
            Match(_) => "Match Scale",
            PivotCenter => "Pivot to Center",
            CenterItem => "Item to Origin",
            FreezeXform => "Freeze Transform",
            Link(k) => return format!("{} Constraint", k.label()),
            Unlink => "Remove Constraints",
            Key(0) => "Key All",
            Key(1) => "Key Position",
            Key(2) => "Key Rotation",
            Key(_) => "Key Scale",
            KeyDelete => "Delete Key",
            KeyNext => "Next Key",
            KeyPrev => "Previous Key",
            First => "First Frame",
            Last => "Last Frame",
            Play => "Play",
            PoseStore => "Store Pose",
            RenderAnim => "Render Animation...",
            Pano => "360 Picture",
            PanoStereo => "360 Stereo Picture",
            Stereo => "Side-by-Side Picture",
        }
        .into()
    }
    pub fn about(self) -> &'static str {
        use Ext::*;
        match self {
            Ask(f) => f.about(),
            ShowVerts => "Shows the vertices in every mode",
            EdgeLock => "Remembers the selected edges in the selection set RetopoEdgeLock",
            EdgeFlow => "Remembers the selected edges in the selection set RetopoFlow",
            Redirect => "Turns a net of quads by 45 degrees",
            SpinQuad => "Turns the edge between two neighbouring selected polygons",
            Winding => "Makes all curves run the same way round",
            Detri => "Joins pairs of triangles into quads",
            CollapseAll => "Brings the whole selection together in one point",
            BoxSide(_) => "Moves the centre of the item to this side of its mesh; the mesh stays where it is",
            RenderView => "A finished picture of what the view shows",
            Sculpt => "Press and drag on the surface to push it out; Ctrl pushes it in, Shift smooths",
            DupTree => "Copies the selected items together with everything below them",
            RelaxAsk => "Evens out the spacing of the points",
            CloseLoop => "Selects everything the selected loop closes around",
            CondLoop => "The loop through the edge selected last, with the conditions of the tool below",
            CondTool => "Click edges to select their loops; the conditions are in the Properties",
            FallPick(3) => "Draw an outline around the parts",
            FallPick(_) => "Selects where the falloff is strong enough; right-click for the other kinds",
            CoplanarTool => "Click a polygon to select everything in its plane",
            CoplanarEdges => "Edges between polygons that lie in one plane",
            Colinear => "Points that sit on a straight line and shape nothing",
            Shortest => "Everything along the shortest way from the first to the last selected part",
            Diagonal => "Edges that cut a flat four-sided shape in two",
            SharpAsk => "Edges where the surface bends by an angle",
            SetGroup => "Puts all meshes that have a selection set into a new group",
            Lazy => "A click takes the nearest part, even when the pointer is not on it",
            Level => "Grows the selection over neighbours in the same plane or line",
            Between => "Selects the shortest way between the last two selected parts",
            More => "Repeats the step between the last two selected parts",
            ByFalloff => "Selects everything the present falloff touches",
            Store => "Keeps the present selection under a name",
            Freeze => "Turns the live subdivision surface into plain polygons",
            FixBlack => "Removes doubled polygons and joins doubled points",
            Zip => "Joins the points along open borders that lie close together",
            RulerSel => "Measures between the first and the last selected part, or along the longest side of the whole mesh",
            Instance => "A copy that follows every change of the original",
            Constrain => "Moved points stay on the surface of the other meshes",
            Bind => "Lets the skeleton bend the mesh",
            PivotCenter => "Puts the item's centre of rotation into the middle of its mesh",
            FreezeXform => "Moves the item's position, rotation and scale into the mesh",
            Pano => "Picture of everything around the camera, for headsets and 360 viewers",
            PanoStereo => "The same for both eyes, one above the other",
            Stereo => "Two pictures side by side, one for each eye",
            RenderAnim => "Renders every frame of the time range as numbered pictures",
            _ => "",
        }
    }
}

/// A picture for every frame, one after the other.
pub struct Seq {
    pub dir: PathBuf,
    pub now: f32,
    pub end: f32,
}

impl App {
    /// The camera of the scene, or the present view when there is none.
    pub fn eye(&self) -> Eye {
        Self::eye_of(&self.scene).unwrap_or_else(|| self.view_eye())
    }
    fn eye_of(s: &Scene) -> Option<Eye> {
        s.main_cam().and_then(|i| s.get(i)).and_then(|i| if let What::Camera(c) = &i.what { Some(Eye { at: s.world(i.id), cam: c.clone(), wide: 0, apart: 0.064 }) } else { None })
    }
    pub fn view_eye(&self) -> Eye {
        let v = &self.views[1];
        let q = v.turn();
        // The same opening as the view on screen.
        let cam = Camera { focal: 0.024 * 0.5 / (crate::view::FOV * 0.5).tan(), ..Camera::default() };
        Eye { at: Mat4::from_rotation_translation(q, v.center + q * Vec3::Z * v.dist), cam, wide: 0, apart: 0.064 }
    }
    pub fn render_as(&mut self, wide: u8) {
        self.scene.settle();
        if self.scene.outputs().is_empty() {
            return self.warn("No render output is switched on in the shader tree");
        }
        let mut s = self.scene.clone();
        match wide {
            1 => (s.render.w, s.render.h) = (2048, 1024),
            2 => (s.render.w, s.render.h) = (2048, 2048),
            3 => s.render.w *= 2,
            _ => {}
        }
        let mut eye = if wide == 4 { self.view_eye() } else { self.eye() };
        eye.wide = if wide == 4 { 0 } else { wide };
        eye.apart = self.apart;
        let ctx = self.ctx.clone();
        match Job::start(&s, eye, move || ctx.request_repaint()) {
            Ok(j) => self.job = Some(j),
            Err(e) => return self.warn(e),
        }
        self.job_tex = None;
        self.show_render = true;
    }
    fn next_frame(&mut self) {
        let Some(q) = &self.seq else { return };
        let mut s = self.scene.clone();
        s.go_to(q.now);
        let eye = Self::eye_of(&s).unwrap_or_else(|| self.view_eye());
        let ctx = self.ctx.clone();
        match Job::start(&s, eye, move || ctx.request_repaint()) {
            Ok(j) => self.job = Some(j),
            Err(e) => {
                // Otherwise the picture from before would be saved as this frame.
                self.seq = None;
                return self.warn(e);
            }
        }
        self.job_tex = None;
        self.show_render = true;
    }
    pub fn start_seq(&mut self, dir: PathBuf) {
        let t = self.scene.time;
        self.seq = Some(Seq { dir, now: t.start, end: t.end });
        self.next_frame();
    }
    /// Things that go on by themselves: playing, and rendering frame after frame.
    pub fn tick(&mut self, dt: f32) {
        self.fuse_all();
        self.scene.settle_dust();
        if self.playing {
            let t = self.scene.time;
            let (a, b) = t.view();
            let step = dt.min(0.25) * t.fps;
            let mut n = t.now + if self.desk.deck.backwards { -step } else { step };
            if n > b {
                n = a + (n - b).min((b - a).max(0.0));
            } else if n < a {
                n = b - (a - n).min((b - a).max(0.0));
            }
            self.scene.go_to(n);
            self.ctx.request_repaint();
        }
        let ready = self.seq.is_some() && self.job.as_ref().is_some_and(|j| j.shared.finished.load(std::sync::atomic::Ordering::Relaxed));
        if !ready {
            // Closing the picture window ends the series.
            if self.seq.is_some() && self.job.is_none() {
                self.seq = None;
            }
            return;
        }
        let q = self.seq.as_mut().unwrap();
        let j = self.job.as_ref().unwrap();
        if j.shared.done.load(std::sync::atomic::Ordering::Relaxed) < j.shared.total {
            self.seq = None;
            return self.say("The series was stopped");
        }
        let file = q.dir.join(format!("Frame_{:04}.png", q.now.round() as i32));
        if let Err(e) = crate::render::save_png(&file, j.shared.w, j.shared.h, &j.pixels()) {
            self.seq = None;
            return self.warn(format!("Could not save the picture: {e}"));
        }
        q.now += 1.0;
        if q.now > q.end + 0.5 {
            self.seq = None;
            self.say("All frames are finished");
        } else {
            self.next_frame();
        }
    }

    /// Makes sure polygons lie on a texture before something is painted or loaded.
    pub fn need_uv(&mut self) -> bool {
        let Some(id) = self.active() else { return false };
        let Some(m) = self.scene.mesh() else { return false };
        if m.polys.is_empty() {
            return false;
        }
        if m.polys.iter().any(|p| p.v.len() > 2 && p.uvs().is_none()) {
            let mut m = (**m).clone();
            let l: Vec<u32> = (0..m.polys.len() as u32).filter(|p| m.polys[*p as usize].v.len() > 2).collect();
            if uv::atlas(&mut m, &l).is_err() {
                return false;
            }
            self.scene.set_mesh(id, m);
        }
        true
    }
    /// The material that textures go to: the one in the list, or that of the first polygon.
    pub fn tex_mat(&self) -> usize {
        if let Some(k) = self.mat_now() {
            return k;
        }
        self.scene.mesh().and_then(|m| m.work_polys().first().map(|p| m.polys[*p as usize].mat as usize)).unwrap_or(0)
    }
    pub fn new_texture(&mut self, size: u32) {
        self.remember("New Texture");
        self.show_colors();
        self.drop_tool();
        self.need_uv();
        let k = self.tex_mat();
        let m = &self.scene.materials[k];
        let c = m.diff_col.map(crate::render::encode);
        let name = format!("{} Color", m.name);
        self.scene.images.push(Picture::plain(&name, size, c));
        self.scene.set_tex(k, Some(self.scene.images.len() - 1));
    }
    pub fn load_texture(&mut self, p: &std::path::Path) {
        match io::load_picture(p) {
            Ok(i) => {
                self.remember("Load Texture");
                self.show_colors();
                self.drop_tool();
                self.need_uv();
                let k = self.tex_mat();
                self.say(format!("{} lies on {}", i.name, self.scene.materials[k].name));
                self.scene.images.push(i);
                self.scene.set_tex(k, Some(self.scene.images.len() - 1));
            }
            Err(e) => self.warn(format!("Could not read the picture (PNG only): {e}")),
        }
    }

    pub fn recall(&mut self, k: usize) {
        let mut mode = None;
        self.edit("Use Selection Set", |m, _| {
            mode = Some(pick::recall(m, k));
            Ok(())
        });
        if let Some(m) = mode {
            self.run(Cmd::Mode(m));
        }
    }

    fn uv_edit(&mut self, name: &str, f: impl FnOnce(&mut Mesh, &[u32]) -> Result<(), String>) {
        self.edit(name, |m, _| {
            let l: Vec<u32> = m.work_polys().into_iter().filter(|p| m.polys[*p as usize].v.len() > 2).collect();
            if l.is_empty() { Err("There are no polygons yet".into()) } else { f(m, &l) }
        });
    }

    pub fn run_ext(&mut self, c: Ext) {
        let name = c.label();
        let items: Vec<u32> = self.scene.sel.clone();
        match c {
            Ext::Sculpt | Ext::RelaxAsk | Ext::NextMode | Ext::ItemMode | Ext::CloseLoop | Ext::CondLoop | Ext::CondTool | Ext::FallPick(_) | Ext::Convert | Ext::CoplanarTool | Ext::CoplanarEdges | Ext::Colinear | Ext::Shortest
            | Ext::Diagonal | Ext::SharpAsk | Ext::Sets | Ext::SetAssign | Ext::SetGroup | Ext::SetUse | Ext::SetDelete | Ext::Lazy => self.run_pick(c),
            Ext::Ask(f) => self.open_form(f),
            Ext::ShowVerts => self.show_verts = !self.show_verts,
            Ext::EdgeLock => self.edit(&name, |m, _| forms::mark(m, "RetopoEdgeLock")),
            Ext::EdgeFlow => self.edit(&name, |m, _| forms::mark(m, "RetopoFlow")),
            Ext::Redirect => self.edit(&name, |m, _| forms::redirect(m)),
            Ext::SpinQuad => self.edit(&name, |m, _| forms::spin_pairs(m)),
            Ext::Winding => {
                let mut n = 0;
                self.edit(&name, |m, _| {
                    n = forms::wind(m)?;
                    Ok(())
                });
                if !self.note.1 {
                    self.say(format!("Turned {n} curves round"));
                }
            }
            Ext::Recast(i) => self.edit(&name, |m, _| {
                const K: [Line; 3] = [Line::Curve, Line::Bezier, Line::BSpline];
                let (from, to, _) = crate::rows::RECAST[i.min(5)];
                let l: Vec<usize> = m.work_curves().into_iter().filter(|c| m.curves[*c].kind == K[from]).collect();
                if l.is_empty() {
                    return Err("There is no curve of this kind here".into());
                }
                curve::convert(m, &l, K[to]);
                Ok(())
            }),
            Ext::Detri => self.run(Cmd::Quadruple),
            Ext::CollapseAll => self.edit(&name, |m, mode| {
                if m.sel_count(mode) == 0 {
                    return Err("Select something first".into());
                }
                let v = m.sel_as_verts(mode);
                ops::join_verts(m, &[v], true);
                m.clear_sel();
                Ok(())
            }),
            Ext::Center2(i) => self.edit(&name, |m, mode| {
                let v = m.work_verts(mode);
                let (a, b) = m.bounds(&v).ok_or("There is nothing here yet")?;
                let on = forms::ON[4 + i.min(2)];
                let mut d = -(a + b) * 0.5;
                (0..3).filter(|k| !on[*k]).for_each(|k| d[k] = 0.0);
                v.iter().for_each(|i| m.pos[*i as usize] += d);
                Ok(())
            }),
            Ext::Zero(k) => {
                self.remember(&name);
                self.drop_tool();
                for id in items {
                    let i = self.scene.get_mut(id).unwrap();
                    if k == 0 || k == 3 {
                        i.pos = Vec3::ZERO;
                    }
                    if k == 1 || k == 3 {
                        i.rot = Vec3::ZERO;
                    }
                    if k >= 2 {
                        i.scl = Vec3::ONE;
                    }
                }
            }
            Ext::NewCamera => {
                // It stands where the view looks from.
                let e = self.view_eye();
                self.remember(&name);
                self.drop_tool();
                let id = self.scene.add("Camera", What::Camera(e.cam));
                let (_, q, p) = e.at.to_scale_rotation_translation();
                let i = self.scene.get_mut(id).unwrap();
                (i.pos, i.rot) = (p, to_euler(q));
                self.scene.sel = vec![id];
                self.focus = Focus::Items;
                self.right = RightTab::Items;
            }
            Ext::RenderView => self.render_as(4),
            Ext::InvertConnected => self.edit(&name, |m, mode| {
                if m.sel_count(mode) == 0 {
                    return Err("Select something first".into());
                }
                // Everything of the same body that is not selected yet.
                let keep = (m.sel_v.clone(), m.sel_e.clone(), m.sel_p.clone());
                sel::connected(m, mode);
                m.sel_v.retain(|x| !keep.0.contains(x));
                m.sel_e.retain(|x| !keep.1.contains(x));
                m.sel_p.retain(|x| !keep.2.contains(x));
                Ok(())
            }),
            Ext::Sharp => {
                self.edit(&name, |m, _| {
                    pick::sharp(m, 30.0);
                    Ok(())
                });
                self.run(Cmd::Mode(Mode::Edge));
            }
            Ext::Level => self.edit(&name, |m, mode| {
                pick::level(m, mode, 2.0);
                Ok(())
            }),
            Ext::Between => self.edit(&name, |m, mode| pick::between(m, mode)),
            Ext::More | Ext::Less => self.edit(&name, |m, mode| pick::pattern(m, mode, c == Ext::More)),
            Ext::ByFalloff => {
                let (f, v) = (self.falloff.clone(), self.last_view);
                self.edit(&name, |m, mode| {
                    let all: Vec<u32> = (0..m.pos.len() as u32).collect();
                    let w = f.weights(m, &all, &v);
                    pick::by_weight(m, mode, &w);
                    Ok(())
                })
            }
            Ext::Mirrored => {
                let a = self.sym.unwrap_or(0);
                self.edit(&name, |m, mode| {
                    sel::mirror_pick(m, mode, a);
                    Ok(())
                })
            }
            Ext::Store => self.edit(&name, |m, mode| {
                let n = format!("Set {}", m.sets.len() + 1);
                pick::store(m, mode, &n)
            }),
            Ext::Freeze => {
                let l = self.active().and_then(|i| self.scene.get(i)).map(|i| i.level).unwrap_or(2);
                self.edit(&name, |m, _| {
                    if !m.has_subd() {
                        return Err("This mesh is not a subdivision surface (Tab)".into());
                    }
                    more::freeze(m, l);
                    Ok(())
                })
            }
            Ext::Unsubdivide => self.edit(&name, |m, _| more::unsubdivide(m)),
            Ext::Fan => self.edit(&name, |m, _| {
                let l = m.work_polys();
                more::fan(m, &l);
                Ok(())
            }),
            Ext::FlattenNgons => self.edit(&name, |m, _| {
                let l = m.work_polys();
                more::flatten(m, &l);
                Ok(())
            }),
            Ext::EdgesToCurves => self.edit(&name, |m, _| if more::edges_to_curves(m) == 0 { Err("Select edges first".into()) } else { Ok(()) }),
            Ext::Unbevel => self.edit(&name, |m, _| {
                let e = m.sel_e.clone();
                if more::unbevel(m, &e) == 0 { Err("Select the edges that run across the bevel first".into()) } else { Ok(()) }
            }),
            Ext::FixBlack => {
                let mut n = (0, 0);
                self.edit(&name, |m, _| {
                    let all: Vec<u32> = (0..m.pos.len() as u32).collect();
                    n.0 = m.pos.len();
                    ops::merge_verts(m, &all, 1e-6, false);
                    n.0 -= m.pos.len();
                    n.1 = more::drop_twins(m);
                    Ok(())
                });
                self.say(format!("Joined {} points and removed {} doubled polygons", n.0, n.1));
            }
            Ext::Zip => {
                let mut n = 0;
                self.edit(&name, |m, _| {
                    let t = m.topo();
                    let rim: Set<u32> = t.edges.iter().enumerate().filter(|(i, _)| t.epolys[*i].len() == 1).flat_map(|(_, e)| [e.0, e.1]).collect();
                    let len: f32 = t.edges.iter().map(|e| m.pos[e.0 as usize].distance(m.pos[e.1 as usize])).sum::<f32>() / t.edges.len().max(1) as f32;
                    let l: Vec<u32> = rim.into_iter().collect();
                    let was = m.pos.len();
                    ops::merge_verts(m, &l, len * 0.1, false);
                    n = was - m.pos.len();
                    if n == 0 { Err("No open borders lie close enough together".into()) } else { Ok(()) }
                });
                if n > 0 {
                    self.say(format!("Closed the border at {n} points"));
                }
            }
            Ext::MergeMeshes => {
                let l: Vec<u32> = items.iter().copied().filter(|i| self.scene.get(*i).is_some_and(|i| i.mesh().is_some())).collect();
                let [rest @ .., to] = &l[..] else { return self.warn("Select two or more meshes in the item list first") };
                if rest.is_empty() {
                    return self.warn("Select two or more meshes in the item list first");
                }
                self.remember(&name);
                self.drop_tool();
                let mut m = (**self.scene.get(*to).unwrap().mesh().unwrap()).clone();
                for i in rest {
                    m.append(&self.moved(*i, *to));
                }
                self.scene.set_mesh(*to, m);
                self.scene.delete_items(rest);
                self.scene.sel = vec![*to];
            }
            Ext::UnmergeMeshes => {
                let Some(id) = self.active() else { return };
                let i = self.scene.get(id).unwrap().clone();
                let m = i.mesh().unwrap().clone();
                let s = sdf::shells(&m);
                if s.len() < 2 {
                    return self.warn("This mesh has only one part");
                }
                self.remember(&name);
                self.drop_tool();
                let mut new = vec![id];
                for (n, l) in s.iter().enumerate() {
                    let part = ops::extract(&m, l);
                    if n == 0 {
                        self.scene.set_mesh(id, part);
                        continue;
                    }
                    let k = self.scene.add(&i.name, What::Mesh(part.into()));
                    let t = self.scene.get_mut(k).unwrap();
                    (t.pos, t.rot, t.scl, t.parent, t.level) = (i.pos, i.rot, i.scl, i.parent, i.level);
                    new.push(k);
                }
                self.scene.sel = new;
            }
            Ext::DupTree => self.copy_items(&name, true),
            Ext::Instance => {
                let l: Vec<u32> = items.iter().copied().filter(|i| self.scene.shape(*i).is_some()).collect();
                if l.is_empty() {
                    return self.warn("Select a mesh in the item list first");
                }
                self.remember(&name);
                self.drop_tool();
                let mut new = vec![];
                for id in l {
                    let i = self.scene.get(id).unwrap().clone();
                    let of = if let What::Instance(o) = i.what { o } else { id };
                    let k = self.scene.add(&format!("{} Instance", i.name), What::Instance(of));
                    let t = self.scene.get_mut(k).unwrap();
                    (t.pos, t.rot, t.scl, t.parent) = (i.pos, i.rot, i.scl, i.parent);
                    new.push(k);
                }
                self.scene.sel = new;
                self.run(Cmd::Mode(Mode::Item));
                self.say("The instance lies on the original; press W to move it away");
            }
            Ext::Dims => self.dims = !self.dims,
            Ext::RulerSel => {
                let Some(m) = self.scene.mesh().cloned() else { return self.warn("Add a mesh first") };
                let mid = |v: &[u32]| v.iter().map(|v| m.pos[*v as usize]).sum::<Vec3>() / v.len().max(1) as f32;
                let l: Vec<Vec3> = match self.mode.comp() {
                    Mode::Vert => m.sel_v.iter().map(|v| m.pos[*v as usize]).collect(),
                    Mode::Edge => m.sel_e.iter().map(|e| mid(&[e.0, e.1])).collect(),
                    _ => m.sel_p.iter().map(|p| mid(&m.polys[*p as usize].v)).collect(),
                };
                let two = match (&l[..], m.bounds_all()) {
                    ([a, .., b], _) => [*a, *b],
                    (_, Some((a, b))) => {
                        let d = b - a;
                        let k = (0..3).max_by(|i, j| d[*i].total_cmp(&d[*j])).unwrap();
                        let mut e = a;
                        e[k] = b[k];
                        [a, e]
                    }
                    _ => return self.warn("There is nothing to measure yet"),
                };
                self.start_tool(crate::tools::Kind::Ruler);
                if let Some(s) = &mut self.sess {
                    s.pts = two.to_vec();
                    let t = self.measure(&two).unwrap_or_default();
                    self.say(t);
                }
            }
            Ext::Part => self.edit(&name, |m, _| {
                let n = m.polys.iter().map(|p| p.part).max().unwrap_or(0) + 1;
                let l = m.work_polys();
                l.iter().for_each(|p| m.polys[*p as usize].part = n);
                Ok(())
            }),
            Ext::CurveClose | Ext::CurveOpen | Ext::CurveFlip | Ext::CurveTo(_) | Ext::CurveFill => {
                let like = Poly { mat: self.cur_mat(), ..Default::default() };
                self.edit(&name, |m, _| {
                    let l = m.work_curves();
                    if l.is_empty() {
                        return Err("There is no curve here yet".into());
                    }
                    match c {
                        Ext::CurveTo(k) => curve::convert(m, &l, [Line::Curve, Line::Bezier, Line::BSpline][k]),
                        Ext::CurveFill => {
                            if curve::fill(m, &l, &like) == 0 {
                                return Err("Only closed curves can be filled".into());
                            }
                        }
                        Ext::CurveFlip => l.iter().for_each(|k| m.curves[*k].v.reverse()),
                        _ => l.iter().for_each(|k| m.curves[*k].closed = c == Ext::CurveClose),
                    }
                    Ok(())
                })
            }
            Ext::Uv(w) => {
                let a = self.uv_axis;
                self.uv_edit(&name, |m, l| uv::project(m, l, w, a))
            }
            Ext::UvFit => self.uv_edit(&name, |m, l| {
                uv::fit(m, l);
                Ok(())
            }),
            Ext::UvPack => self.uv_edit(&name, |m, l| {
                uv::pack(m, l, 0.01);
                Ok(())
            }),
            Ext::UvFlip(_) | Ext::UvTurn => self.uv_edit(&name, |m, l| {
                let Some((a, b)) = uv::bounds(m, l) else { return Err("These polygons have no texture positions yet".into()) };
                let mid = (a + b) * 0.5;
                uv::map(m, l, |u| {
                    let d = u - mid;
                    mid + match c {
                        Ext::UvFlip(false) => Vec2::new(-d.x, d.y),
                        Ext::UvFlip(true) => Vec2::new(d.x, -d.y),
                        _ => Vec2::new(-d.y, d.x),
                    }
                });
                Ok(())
            }),
            Ext::UvSew => {
                let mode = self.mode;
                self.uv_edit(&name, |m, _| {
                    let v = m.sel_as_verts(mode);
                    if v.is_empty() {
                        return Err("Select the edges or vertices to join first".into());
                    }
                    let all: Vec<u32> = (0..m.polys.len() as u32).collect();
                    uv::sew(m, &v, &all);
                    Ok(())
                })
            }
            Ext::UvRelax => self.uv_edit(&name, |m, l| {
                uv::relax(m, l, 20);
                Ok(())
            }),
            Ext::UvClear => self.uv_edit(&name, |m, l| {
                l.iter().for_each(|p| m.polys[*p as usize].uv.clear());
                Ok(())
            }),
            Ext::Checker => self.checker = !self.checker,
            Ext::TexNew => self.new_texture(1024),
            Ext::TexLoad => {
                if let Some(p) = crate::io::FileDialog::new().add_filter("PNG picture", &["png"]).pick_file() {
                    self.load_texture(&p);
                }
            }
            Ext::TexSave => {
                let Some(i) = self.scene.tex_of(self.tex_mat()).and_then(|t| self.scene.images.get(t)).cloned() else {
                    return self.warn("This material has no texture");
                };
                if let Some(p) = crate::io::FileDialog::new().add_filter("PNG picture", &["png"]).set_file_name(format!("{}.png", i.name)).save_file() {
                    match crate::render::save_png(&p, i.w as usize, i.h as usize, &i.px) {
                        Ok(()) => self.say("Texture saved"),
                        Err(e) => self.warn(format!("Could not save the texture: {e}")),
                    }
                }
            }
            Ext::TexClear => {
                self.remember(&name);
                let k = self.tex_mat();
                self.scene.set_tex(k, None);
            }
            Ext::Constrain => {
                self.constrain = !self.constrain;
                if let Some(k) = self.sess.as_ref().map(|s| s.kind) {
                    self.start_tool(k);
                }
            }
            Ext::Bind => {
                let Some(id) = self.active() else { return self.warn("Add a mesh first") };
                let is = |i: &&Item| matches!(i.what, What::Joint);
                let mut l: Vec<u32> = self.scene.items.iter().filter(is).filter(|i| items.iter().any(|s| self.scene.is_under(i.id, *s) || i.id == *s)).map(|i| i.id).collect();
                if l.is_empty() {
                    l = self.scene.items.iter().filter(is).map(|i| i.id).collect();
                }
                let old = self.state();
                match self.scene.bind(id, &l) {
                    Ok(()) => {
                        let new = std::mem::replace(&mut self.scene, old.scene);
                        self.remember(&name);
                        self.drop_tool();
                        self.scene = new;
                        self.say(format!("The mesh follows {} joints now; rotate them in Items mode", l.len()));
                    }
                    Err(e) => self.warn(e),
                }
            }
            Ext::Unbind => {
                let Some(id) = self.active() else { return };
                self.remember(&name);
                self.drop_tool();
                let i = self.scene.get_mut(id).unwrap();
                i.skin.clear();
                let mut m = (**i.mesh().unwrap()).clone();
                m.maps.retain(|k| !k.name.starts_with(crate::anim::BONE));
                self.scene.set_mesh(id, m);
            }
            Ext::MirrorJoints => {
                let roots: Vec<u32> = items.iter().copied().filter(|i| self.scene.get(*i).is_some_and(|i| matches!(i.what, What::Joint))).collect();
                if roots.is_empty() {
                    return self.warn("Select a joint first");
                }
                self.remember(&name);
                self.drop_tool();
                let all: Vec<u32> =
                    self.scene.items.iter().filter(|i| matches!(i.what, What::Joint) && roots.iter().any(|r| *r == i.id || self.scene.is_under(i.id, *r))).map(|i| i.id).collect();
                let mut to = std::collections::HashMap::new();
                for id in &all {
                    let i = self.scene.get(*id).unwrap().clone();
                    let p = self.scene.world(*id).w_axis.truncate() * Vec3::new(-1.0, 1.0, 1.0);
                    let k = self.scene.add(&format!("{} Mirrored", i.name), What::Joint);
                    self.scene.get_mut(k).unwrap().pos = p;
                    to.insert(*id, k);
                }
                for id in &all {
                    let up = self.scene.get(*id).unwrap().parent;
                    if let Some(u) = up {
                        self.reparent(to[id], Some(to.get(&u).copied().unwrap_or(u)));
                    }
                }
            }
            Ext::Match(w) => {
                let [rest @ .., to] = &items[..] else { return self.warn("Select the items first and the one to match last") };
                if rest.is_empty() {
                    return self.warn("Select the items first and the one to match last");
                }
                self.remember(&name);
                let t = self.scene.world(*to);
                let (s, q, p) = t.to_scale_rotation_translation();
                for id in rest {
                    let up = self.scene.get(*id).and_then(|i| i.parent).map(|p| self.scene.world(p)).unwrap_or(Mat4::IDENTITY);
                    let (s0, q0, p0) = self.scene.world(*id).to_scale_rotation_translation();
                    let new = Mat4::from_scale_rotation_translation(if w == 2 { s } else { s0 }, if w == 1 { q } else { q0 }, if w == 0 { p } else { p0 });
                    let (s, q, p) = (up.inverse() * new).to_scale_rotation_translation();
                    let i = self.scene.get_mut(*id).unwrap();
                    (i.scl, i.rot, i.pos) = (s, to_euler(q), p);
                }
            }
            Ext::PivotCenter | Ext::FreezeXform | Ext::BoxSide(_) => {
                let Some(id) = self.active() else { return };
                self.remember(&name);
                self.drop_tool();
                let i = self.scene.get(id).unwrap();
                let (l, mut m) = (i.local(), (**i.mesh().unwrap()).clone());
                let (lo, hi) = m.bounds_all().unwrap_or_default();
                let mut mid = (lo + hi) * 0.5;
                match c {
                    Ext::BoxSide(1) => mid.y = hi.y,
                    Ext::BoxSide(2) => mid.y = lo.y,
                    Ext::BoxSide(3) => mid.x = lo.x,
                    Ext::BoxSide(4) => mid.x = hi.x,
                    Ext::BoxSide(5) => mid.z = hi.z,
                    Ext::BoxSide(6) => mid.z = lo.z,
                    _ => {}
                }
                let t = if c == Ext::FreezeXform { l } else { Mat4::from_translation(-mid) };
                m.pos.iter_mut().for_each(|p| *p = t.transform_point3(*p));
                if t.determinant() < 0.0 {
                    m.polys.iter_mut().for_each(|p| p.v.reverse());
                }
                self.scene.set_mesh(id, m);
                // Items below keep their place in the world.
                let kids: Vec<(u32, Mat4)> = self.scene.items.iter().filter(|k| k.parent == Some(id)).map(|k| (k.id, k.local())).collect();
                for (k, m) in kids {
                    let (s, q, p) = (t * m).to_scale_rotation_translation();
                    let i = self.scene.get_mut(k).unwrap();
                    (i.scl, i.rot, i.pos) = (s, to_euler(q), p);
                }
                let i = self.scene.get_mut(id).unwrap();
                if c != Ext::FreezeXform {
                    i.pos = l.transform_point3(mid);
                } else {
                    (i.pos, i.rot, i.scl) = (Vec3::ZERO, Vec3::ZERO, Vec3::ONE);
                }
            }
            Ext::CenterItem => {
                self.remember(&name);
                for id in items {
                    self.scene.get_mut(id).unwrap().pos = Vec3::ZERO;
                }
            }
            Ext::Link(k) => {
                let [rest @ .., to] = &items[..] else { return self.warn("Select the items that follow first and the leading item last") };
                if rest.is_empty() {
                    return self.warn("Select the items that follow first and the leading item last");
                }
                let curve = self.scene.shape(*to).is_some_and(|s| !s.0.curves.is_empty());
                if k == LinkKind::Path && !curve {
                    return self.warn("The last selected item must be a mesh with a curve");
                }
                self.remember(&name);
                for id in rest {
                    self.scene.link(*id, *to, k);
                }
            }
            Ext::Unlink => {
                self.remember(&name);
                for id in items {
                    self.scene.get_mut(id).unwrap().cons.clear();
                }
            }
            Ext::Key(w) => {
                if items.is_empty() {
                    return self.warn("Select an item first");
                }
                self.remember(&name);
                let (t, e) = (self.scene.time.now.round(), self.ease);
                for id in items {
                    let i = self.scene.get_mut(id).unwrap();
                    let r = match w {
                        1 => 0..3,
                        2 => 3..6,
                        3 => 6..9,
                        _ => 0..9,
                    };
                    i.key(t, r, e);
                    let more = match &i.what {
                        What::Light(_) | What::Camera(_) => true,
                        What::Grains(g) => g.p.has("rate"),
                        _ => false,
                    };
                    if w == 0 && more {
                        i.key(t, 10..11, e);
                    }
                    if w == 0 && i.cons.iter().any(|c| c.kind == LinkKind::Path) {
                        i.key(t, 9..10, e);
                    }
                }
                self.say(format!("Key set at frame {t}"));
            }
            Ext::KeyDelete => {
                self.remember(&name);
                let t = self.scene.time.now;
                for id in items {
                    let i = self.scene.get_mut(id).unwrap();
                    i.keys.iter_mut().for_each(|k| k.keys.retain(|k| (k.t - t).abs() > 0.5));
                    i.keys.retain(|k| !k.keys.is_empty());
                }
            }
            Ext::KeyNext | Ext::KeyPrev => {
                let t = self.scene.time.now;
                let l = self.scene.items.iter().filter(|i| items.is_empty() || items.contains(&i.id)).flat_map(|i| &i.keys).flat_map(|k| &k.keys).map(|k| k.t);
                let to = if c == Ext::KeyNext { l.filter(|k| *k > t + 0.01).min_by(f32::total_cmp) } else { l.filter(|k| *k < t - 0.01).max_by(f32::total_cmp) };
                if let Some(t) = to {
                    self.scene.go_to(t);
                }
            }
            Ext::First => self.scene.go_to(self.scene.time.view().0),
            Ext::Last => self.scene.go_to(self.scene.time.view().1),
            Ext::Play => {
                self.playing = !self.playing;
                if !self.playing {
                    let t = self.scene.time.now.round();
                    self.scene.go_to(t);
                }
            }
            Ext::PoseStore => {
                let mut l: Vec<u32> = items;
                if l.is_empty() {
                    l = self.scene.items.iter().filter(|i| matches!(i.what, What::Joint)).map(|i| i.id).collect();
                }
                // A joint stands for its whole limb.
                let all: Vec<u32> = self.scene.items.iter().filter(|i| l.iter().any(|r| *r == i.id || self.scene.is_under(i.id, *r))).map(|i| i.id).collect();
                self.remember(&name);
                let n = format!("Pose {}", self.scene.poses.len() + 1);
                let items = all.iter().map(|i| (*i, std::array::from_fn(|c| self.scene.get(*i).unwrap().chan(c as u8)))).collect();
                self.scene.poses.push(Pose { name: n, items });
            }
            Ext::RenderAnim => {
                if let Some(d) = crate::io::FileDialog::new().set_title("Folder for the pictures").pick_folder() {
                    self.start_seq(d);
                }
            }
            Ext::Pano => self.render_as(1),
            Ext::PanoStereo => self.render_as(2),
            Ext::Stereo => self.render_as(3),
        }
    }
    pub fn use_pose(&mut self, k: usize) {
        let Some(p) = self.scene.poses.get(k).cloned() else { return };
        self.remember("Use Pose");
        let (t, e, auto) = (self.scene.time.now.round(), self.ease, self.autokey);
        for (id, v) in p.items {
            if let Some(i) = self.scene.get_mut(id) {
                v.iter().enumerate().for_each(|(c, v)| i.set_chan(c as u8, *v));
                i.auto(t, 0..9, e, auto);
            }
        }
    }

    /// The mesh of one item as seen from another.
    pub fn moved(&self, id: u32, to: u32) -> Mesh {
        let Some((m, _)) = self.scene.shape(id) else { return Mesh::default() };
        let t = self.scene.world(to).inverse() * self.scene.world(id);
        let mut m: Mesh = (*m).clone();
        m.pos.iter_mut().for_each(|p| *p = t.transform_point3(*p));
        if t.determinant() < 0.0 {
            m.polys.iter_mut().for_each(|p| p.v.reverse());
        }
        m
    }
    /// The meshes besides the active one: the selected ones, or else all that are visible.
    pub fn others(&self, item: u32) -> Vec<u32> {
        let ok = |i: &u32| *i != item && self.scene.shown(*i) && self.scene.shape(*i).is_some();
        let l: Vec<u32> = self.scene.sel.iter().copied().filter(ok).collect();
        if l.is_empty() { self.scene.items.iter().map(|i| i.id).filter(ok).collect() } else { l }
    }
    pub fn merged(&self, l: &[u32], to: u32) -> Option<Arc<Mesh>> {
        let mut m = Mesh::default();
        for i in l {
            m.append(&self.moved(*i, to));
        }
        (!m.pos.is_empty()).then(|| Arc::new(m))
    }
}
