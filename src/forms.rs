//! The small windows that ask for settings before a modelling command runs: what they ask, how they
//! look, and what happens when they are answered.
use crate::app::*;
use crate::mesh::*;
use crate::ops::{self, Uf};
use crate::scene::What;
use crate::select::Ask;
use crate::subdiv::{self, How};
use crate::tools::*;
use crate::ui::*;
use crate::{curve, cut, more, sdf, way};
use eframe::egui::{self, Align2, Color32, FontId, Popup, Sense, Stroke, StrokeKind, Ui, vec2};
use glam::Vec3;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Form {
    NewVert,
    SetPos,
    Align,
    Merge,
    JoinVert,
    JoinEdge,
    RemoveEdge,
    SplitEdge,
    GrowQuads,
    FillQuads,
    UnSub,
    Subdivide,
    Freeze,
    Boolean,
    Drill,
    AxisDrill,
    Unify,
    Cleanup,
    Retopo,
    Part,
    ToCurves,
    Reorder,
    Time,
    /// Opened by `Cmd::Material`.
    Material,
}
/// Axes a command may work along, and which of the three each one stands for.
const WAYS: &[&str] = &["X", "Y", "Z", "All", "XY", "YZ", "ZX"];
pub const ON: [[bool; 3]; 7] =
    [[true, false, false], [false, true, false], [false, false, true], [true, true, true], [true, true, false], [false, true, true], [true, false, true]];

impl Form {
    /// Those that are commands of their own.
    pub const ALL: [Form; 23] = {
        use Form::*;
        [
            NewVert, SetPos, Align, Merge, JoinVert, JoinEdge, RemoveEdge, SplitEdge, GrowQuads, FillQuads, UnSub, Subdivide, Freeze, Boolean, Drill, AxisDrill, Unify, Cleanup, Retopo, Part, ToCurves, Reorder,
            Time,
        ]
    };
    pub fn title(self) -> &'static str {
        use Form::*;
        match self {
            NewVert => "Create New Vertex",
            SetPos => "Set Vertex Position",
            Align => "Align Vertices",
            Merge => "Merge Vertices",
            JoinVert => "Join Vertices",
            JoinEdge => "Join Edges",
            RemoveEdge => "Remove Edges",
            SplitEdge => "Split Edges",
            GrowQuads => "Grow Quads",
            FillQuads => "Fill Quads",
            UnSub => "UnSubdivide Polygon",
            Subdivide => "Subdivide Polygons",
            Freeze => "Freeze Polygons",
            Boolean => "Boolean CSG",
            Drill => "Solid Drill",
            AxisDrill => "Axis Drill",
            Unify => "Unify Polygons",
            Cleanup => "Mesh Cleanup",
            Retopo => "Automatic Retopology",
            Part => "Polygon Set Part",
            ToCurves => "Edges To Curves",
            Reorder => "Reorder Index",
            Time => "Time Range",
            Material => "Polygon Set Material",
        }
    }
    pub fn label(self) -> String {
        format!("{}...", self.title())
    }
    pub fn about(self) -> &'static str {
        use Form::*;
        match self {
            NewVert => "Creates a vertex at a typed place",
            SetPos => "Puts the selection at one height, depth or width",
            Align => "Puts the selected vertices on the line from the first to the last",
            Merge => "Joins vertices that lie close together",
            JoinVert => "Joins the selected vertices into one",
            JoinEdge => "Joins the selected edges onto the last one",
            RemoveEdge => "Dissolves the selected edges; the polygons beside them become one",
            SplitEdge => "Cuts the surface open along the selected edges",
            GrowQuads => "Makes a row of quads beside the selected border edges",
            FillQuads => "Closes the hole inside the selected edges with quads",
            UnSub => "Goes back one or more subdivision steps",
            Subdivide => "Subdivides with settings",
            Freeze => "Turns subdivision surfaces and closed curves into plain polygons",
            Boolean => "Joins, cuts or intersects with the background mesh",
            Drill => "Uses the background mesh as a drill",
            AxisDrill => "Drills with the outline of the background mesh along one axis",
            Unify => "Removes polygons that lie twice in the same place",
            Cleanup => "Finds and repairs faulty geometry",
            Retopo => "Covers a closed shape with a new even net of quads",
            Part => "Gives the polygons a part name",
            ToCurves => "Copies the selected edges into curves",
            Reorder => "Changes the numbering of the vertices to the order they were selected in",
            Time => "Where the animation starts and ends",
            Material => "",
        }
    }
    /// The settings with their starting values. A key that starts with a dash stands for something
    /// this program cannot do yet; it is shown grey.
    pub fn fields(self) -> Params {
        use Form::*;
        let xyz = || (0..3).map(|i| dist(CEN[i], ["X", "Y", "Z"][i], 0.0));
        let back = || pick("-mesh", "Drive Mesh", 0, &["Background"]);
        let v = match self {
            NewVert => xyz().collect(),
            SetPos => vec![pick("axis", "Axis", 0, AXES), dist("at", "Value", 0.0), yes("-plane", "Work Plane", false), yes("world", "World Space", false)],
            Align => vec![pick("way", "Axis", 3, WAYS), yes("even", "Uniform", false)],
            Merge => vec![
                pick("range", "Range", 0, &["Automatic", "Fixed"]), yes("keep", "Keep 1-Vertex Polygons", false), dmin("dist", "Distance", 0.001, 0.0),
                yes("-morph", "Test Morph Map Positions", false), yes("-disco", "Merge Discontinuous UV Values", false),
            ],
            JoinVert | JoinEdge => vec![yes("average", "Average", false), yes("keep", "Keep 1-Vertex Polygons", false), yes("-disco", "Join Discontinuous UVs", false)],
            RemoveEdge => vec![yes("keep", "Keep Vertices", false)],
            SplitEdge => vec![yes("caps", "Cap Sections", false), dmin("gap", "Gap", 0.0, 0.0)],
            GrowQuads => vec![yes("auto", "Auto Offset", true), dmin("offset", "Offset", 0.0, 0.0), ang("-angle", "Max. Smoothing Angle", 89.9), yes("-back", "Background Constraint", false)],
            FillQuads => vec![yes("grid", "Fill with Grid Pattern", false)],
            UnSub => vec![
                int("times", "Iteration", 1, 1, 10), yes("-flat", "Flat", false), yes("-uv", "UV Corner Hint", false), yes("-mat", "Material Corner Hint", false), yes("-part", "Part Corner Hint", false),
            ],
            Subdivide => vec![
                pick("how", "Subdivision Method", 0, &["Faceted", "Smooth", "SDS Subdivide"]), Attr { min: 0.0, max: 10.0, ..pct("fractal", "Fractal", 0.0) }, ang("-angle", "Max Smooth Angle", 179.0),
                yes("-linear", "Linear UVs", false), yes("-back", "Background Constraint", false), yes("plain", "Ignore Subdivision Edge Weights", false),
            ],
            Freeze => vec![
                pick("-as", "Freeze Curves as", 0, &["Faces"]), yes("-holes", "Make Holes", false), yes("-disp", "Freeze Displacement", false), yes("-deform", "Freeze Deformation", false),
                yes("tess", "Tessellation", true), yes("-spans", "Subdivide Curves with Fixed Spans", true),
            ],
            Boolean => vec![pick("op", "Operation", 1, cut::OPS), back(), yes("-kids", "Include Children", false)],
            Drill => vec![pick("op", "Operation", 0, cut::DRILLS), back(), yes("-kids", "Include Children", false)],
            AxisDrill => vec![pick("op", "Operation", 0, cut::DRILLS), pick("axis", "Axis", 1, AXES), back(), yes("-kids", "Include Children", false)],
            Unify => vec![yes("force", "Force unify", false)],
            Cleanup => vec![
                yes("loose", "Remove Floating Vertices", true), yes("one", "Remove One Point Polygons", true), yes("two", "Remove Two Points Polygons", true), yes("twice", "Fix Duplicate Points in Polygon", true),
                yes("line", "Remove Colinear Vertices", true), yes("face", "Fix Face Normal Vectors", true), yes("merge", "Merge Vertices", true), yes("-disco", "Merge Disco Values", false),
                yes("unify", "Unify Polygons", true), yes("force", "Force Unify", true), yes("-weight", "Remove Disco Weight Values", false), yes("gaps", "Fix Gaps", true),
            ],
            Retopo => vec![
                pick("mode", "Poly Count Mode", 0, &["Relative", "Absolute"]), Attr { min: 0.001, max: 100.0, ..pct("part", "Relative Polygon Target Count", 0.33) },
                int("count", "Polygon Target", 2000, 24, 60000), pick("-by", "Poly Scaling", 0, &["(none)"]), yes("-quads", "Quads Only", false), yes("new", "New Mesh", true),
                Attr { min: 0.0, max: 180.0, ..ang("angle", "Crease Angle", 60.0) }, yes("-border", "Align to open boundaries", false), yes("-sym", "Symmetry", false),
            ],
            Part => vec![],
            ToCurves => vec![pick("kind", "Curve Type", 0, &["Spline Curve", "Bezier", "B-Spline"]), yes("new", "Create New Mesh", false)],
            Reorder => vec![pick("mode", "Mode", 0, &["Swap", "Top", "Bottom"])],
            Time => vec![num("start", "Start", 0.0, -1e5, 1e5), num("end", "End", 120.0, -1e5, 1e5)],
            Material => vec![
                pick("-type", "Type", 0, &["Default Material"]), Attr { min: 0.0, max: 1.0, ..pct("diffuse", "Diffuse", 0.8) }, Attr { min: 0.0, max: 1.0, ..pct("specular", "Specular", 0.04) },
                yes("smooth", "Smoothing", true), yes("-default", "Make Default", false), yes("-library", "Add to Library", false),
            ],
        };
        Params(v)
    }
    /// Settings that have no effect with the present other settings.
    fn idle(self, key: &str, p: &Params) -> bool {
        match (self, key) {
            (Form::Merge, "dist") => p.u("range") == 0,
            (Form::GrowQuads, "offset") => p.b("auto"),
            (Form::Subdivide, "plain") => p.u("how") != 2,
            (Form::Cleanup, "force") => !p.b("unify"),
            (Form::Retopo, "part") => p.u("mode") == 1,
            (Form::Retopo, "count") => p.u("mode") == 0,
            _ => false,
        }
    }
    /// Whether a name is asked for.
    fn named(self) -> bool {
        matches!(self, Form::Part | Form::Material)
    }
}

// ---------------------------------------------------------------- how the windows look

/// The two buttons at the right of every question, with their keys.
pub fn ok_cancel(ui: &mut Ui, cancel: bool) -> Option<bool> {
    let mut done = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        for (name, key, k, yes) in [("OK", "Ret", egui::Key::Enter, true), ("Cancel", "Esc", egui::Key::Escape, false)] {
            if !yes && !cancel {
                continue;
            }
            let (r, resp) = ui.allocate_exact_size(vec2(84.0, 20.0), Sense::click());
            let lit = resp.is_pointer_button_down_on();
            let fill = if lit { PRESS } else if resp.hovered() { HOVER } else { BUTTON };
            ui.painter().rect(r, 5.0, fill, Stroke::new(1.0, hex(0x303030)), StrokeKind::Inside);
            let f = FontId::proportional(11.5);
            ui.painter().text(r.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, name, f.clone(), if lit { Color32::BLACK } else { hex(0xe0e0e0) });
            ui.painter().text(r.right_center() - vec2(6.0, 0.0), Align2::RIGHT_CENTER, key, f, hex(0x8a8a8a));
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            if resp.clicked() || ui.input(|i| i.key_pressed(k)) {
                done = Some(yes);
            }
        }
    });
    done
}
/// A form at the left, a line, and the buttons at the right.
pub fn framed(ui: &mut Ui, wide: f32, form: impl FnOnce(&mut Ui)) -> Option<bool> {
    let mut done = None;
    ui.horizontal_top(|ui| {
        let r = ui.vertical(|ui| {
            ui.set_width(wide);
            ui.set_min_height(44.0);
            form(ui);
        });
        let (_, at) = ui.allocate_space(vec2(5.0, 1.0));
        ui.painter().vline(at.center().x, r.response.rect.y_range().expand(3.0), Stroke::new(1.0, hex(0x2c2c2c)));
        done = ok_cancel(ui, true);
    });
    done
}
/// One setting of a form.
fn attr(ui: &mut Ui, a: &mut Attr, on: bool) {
    let fresh = a.key.starts_with('-');
    let r = ui.add_enabled_ui(on && !fresh, |ui| match &mut a.val {
        Val::F(v) => {
            num_row(ui, a.label, v, a.unit, a.min, a.max);
        }
        Val::I(v) => {
            row(ui, a.label, |ui, w| field(ui, w, |ui| ui.add_sized([w, 19.0], egui::DragValue::new(v).speed(0.08).range(a.min as i32..=a.max as i32))));
        }
        Val::B(v) => {
            row(ui, "", |ui, _| crate::props::tickbox(ui, v, a.label));
        }
        Val::C(v) if a.choices.len() == 3 && a.choices.iter().all(|c| c.len() < 2) => {
            row(ui, a.label, |ui, _| {
                let l: Vec<(String, bool)> = a.choices.iter().enumerate().map(|(i, c)| (c.to_string(), i == *v)).collect();
                for (i, r) in joined(ui, &l, Look3::Word, 19.0).iter().enumerate() {
                    if r.clicked() {
                        *v = i;
                    }
                }
            });
        }
        Val::C(v) => {
            row(ui, a.label, |ui, w| {
                egui::ComboBox::from_id_salt(a.key).width(w).selected_text(a.choices[*v]).show_ui(ui, |ui| {
                    for (i, c) in a.choices.iter().enumerate() {
                        ui.selectable_value(v, i, *c);
                    }
                });
            });
        }
    });
    if fresh {
        r.response.on_hover_text(NOT_YET);
    }
}
pub const NOT_YET: &str = "Not in OdoCraft yet";

impl App {
    pub fn open_form(&mut self, f: Form) {
        let mut p = f.fields();
        let (mut text, mut col) = (String::new(), [0.8; 3]);
        match f {
            Form::Time => {
                p.set("start", self.scene.time.start);
                p.set("end", self.scene.time.end);
            }
            Form::Material => (text, col) = ("Default".into(), [0.8; 3]),
            _ if self.scene.mesh().is_none() && f != Form::NewVert => return self.warn("Add a mesh first"),
            _ => {}
        }
        self.how.ask = Some(Ask::Form { f, p, text, col });
    }
    /// The settings of a form inside its window.
    pub fn form_ui(&self, ui: &mut Ui, f: Form, p: &mut Params, text: &mut String, col: &mut [f32; 3]) {
        if f.named() {
            let names: Vec<String> = if f == Form::Part { self.scene.mesh().map(|m| m.parts_used()).unwrap_or_default() } else { self.scene.materials.iter().map(|m| m.name.clone()).collect() };
            row(ui, "Name", |ui, w| {
                ui.spacing_mut().item_spacing.x = 0.0;
                field(ui, w, |ui| ui.add_sized([w - 19.0, 19.0], egui::TextEdit::singleline(text))).request_focus();
                let (r, resp) = ui.allocate_exact_size(vec2(19.0, 19.0), Sense::click());
                ui.painter().rect(r, 4.0, if resp.hovered() { HOVER } else { BUTTON }, Stroke::new(1.0, hex(0x303030)), StrokeKind::Inside);
                let c = r.center();
                ui.painter().add(egui::Shape::convex_polygon(vec![c + vec2(-3.5, -2.0), c + vec2(3.5, -2.0), c + vec2(0.0, 2.5)], hex(0xd8d8d8), Stroke::NONE));
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Names in Use"));
                Popup::menu(&resp).show(|ui| {
                    ui.set_min_width(140.0);
                    for n in &names {
                        if ui.button(n).clicked() {
                            *text = n.clone();
                            ui.close();
                        }
                    }
                });
            });
        }
        if f == Form::Material {
            // A material that is there already keeps its own look.
            let known = self.scene.materials.iter().any(|m| m.name == text.trim());
            ui.separator();
            attr(ui, &mut p.0[0], !known);
            ui.add_enabled_ui(!known, |ui| color_row(ui, "Color", col));
            p.0[1..].iter_mut().for_each(|a| attr(ui, a, !known));
            return;
        }
        for i in 0..p.0.len() {
            let idle = f.idle(p.0[i].key, p);
            attr(ui, &mut p.0[i], !idle);
        }
    }

    // ------------------------------------------------------------ what the answers do
    pub fn do_form(&mut self, f: Form, p: &Params, text: &str, col: [f32; 3]) {
        let name = f.title();
        let need = |m: &Mesh, mode: Mode| if m.sel_count(mode) == 0 { Err("Select something first".to_string()) } else { Ok(()) };
        let need_e = |m: &Mesh| if m.sel_e.is_empty() { Err("Select edges first".to_string()) } else { Ok(m.sel_e.clone()) };
        match f {
            Form::NewVert => {
                if self.active().is_none() {
                    self.run(Cmd::NewMesh);
                }
                self.edit(name, |m, _| {
                    let v = m.add_vert(p.v3(CEN));
                    m.sel_v = vec![v];
                    Ok(())
                });
                self.run(Cmd::Mode(Mode::Vert));
            }
            Form::SetPos => {
                let w = self.model();
                self.edit(name, |m, mode| {
                    for v in m.work_verts(mode) {
                        let q = &mut m.pos[v as usize];
                        if p.b("world") {
                            let mut x = w.transform_point3(*q);
                            x[p.u("axis")] = p.f("at");
                            *q = w.inverse().transform_point3(x);
                        } else {
                            q[p.u("axis")] = p.f("at");
                        }
                    }
                    Ok(())
                })
            }
            Form::Align => self.edit(name, |m, mode| {
                let v = m.sel_as_verts(mode);
                if v.len() < 3 {
                    return Err("Select at least three vertices; the first and the last stay where they are".into());
                }
                let (a, b) = (m.pos[v[0] as usize], m.pos[*v.last().unwrap() as usize]);
                let (d, n) = (b - a, v.len() - 1);
                if d.length_squared() < 1e-14 {
                    return Err("The first and the last vertex lie in the same place".into());
                }
                let on = ON[p.u("way").min(6)];
                for (i, k) in v.iter().enumerate().take(n).skip(1) {
                    let q = &mut m.pos[*k as usize];
                    let t = if p.b("even") { i as f32 / n as f32 } else { (*q - a).dot(d) / d.length_squared() };
                    (0..3).filter(|x| on[*x]).for_each(|x| q[x] = a[x] + d[x] * t);
                }
                Ok(())
            }),
            Form::Merge => {
                let mut n = 0;
                self.edit(name, |m, mode| {
                    let v = m.work_verts(mode);
                    n = ops::merge_verts(m, &v, if p.u("range") == 0 { auto(m) } else { p.f("dist") }, p.b("keep"));
                    Ok(())
                });
                self.tell(format!("{n} vertices were merged"));
            }
            Form::JoinVert => self.edit(name, |m, mode| {
                need(m, mode)?;
                let v = m.sel_as_verts(mode);
                join(m, &[v], p.b("average"), p.b("keep"));
                Ok(())
            }),
            Form::JoinEdge => self.edit(name, |m, _| {
                need_e(m)?;
                let g = edge_pairs(m)?;
                join(m, &g, p.b("average"), p.b("keep"));
                Ok(())
            }),
            Form::RemoveEdge => self.edit(name, |m, _| {
                need_e(m)?;
                ops::remove_edges(m, p.b("keep"));
                Ok(())
            }),
            Form::SplitEdge => self.edit(name, |m, _| {
                let e = need_e(m)?;
                if split_along(m, &e, p.f("gap"), p.b("caps")) == 0 {
                    return Err("These edges end inside the surface; select a longer run".into());
                }
                Ok(())
            }),
            Form::GrowQuads => self.edit(name, |m, _| {
                let e = m.sel_e.clone();
                if !p.b("auto") && p.f("offset") <= 0.0 {
                    return Err("Type an offset above zero, or switch Auto Offset on".into());
                }
                if more::grow_quads(m, &e, if p.b("auto") { 0.0 } else { p.f("offset") }) == 0 { Err("Select edges at an open border first".into()) } else { Ok(()) }
            }),
            Form::FillQuads => self.edit(name, |m, mode| more::fill_quads(m, mode, 0, p.b("grid"))),
            Form::UnSub => {
                let mut done = 0;
                self.edit(name, |m, _| {
                    while done < p.u("times") {
                        let mut next = m.clone();
                        match more::unsubdivide(&mut next) {
                            Ok(()) if next.polys.len() < m.polys.len() => *m = next,
                            Err(e) if done == 0 => return Err(e),
                            _ => break,
                        }
                        done += 1;
                    }
                    Ok(())
                });
                if done > 0 && done < p.u("times") {
                    self.say(format!("Only {done} of {} steps could be taken back", p.u("times")));
                }
            }
            Form::Subdivide => self.edit(name, |m, _| {
                let l = m.work_polys();
                if l.is_empty() {
                    return Err("There are no polygons yet".into());
                }
                if l.iter().map(|p| m.polys[*p as usize].v.len()).sum::<usize>() > 3_000_000 {
                    return Err("That would make too many polygons".into());
                }
                let how = [How::Flat, How::Smooth, How::Sds][p.u("how").min(2)];
                let was = m.pos.len();
                let keep = (how == How::Sds && p.b("plain")).then(|| std::mem::take(&mut m.crease));
                subdiv::subdivide_mesh(m, &l, how);
                if let Some(k) = keep {
                    m.crease = k;
                    m.prune_edges();
                }
                if p.f("fractal") > 0.0 {
                    // New points leave their place by a share of the way to their neighbours.
                    let t = m.topo();
                    let old = m.pos.clone();
                    for v in was..old.len() {
                        let near = &t.vverts[v];
                        let len = near.iter().map(|w| old[*w as usize].distance(old[v])).sum::<f32>() / near.len().max(1) as f32;
                        let h = |k| hash(v as i32, k, 11) * 2.0 - 1.0;
                        m.pos[v] += Vec3::new(h(0), h(1), h(2)) * len * p.f("fractal");
                    }
                }
                Ok(())
            }),
            Form::Freeze => {
                let level = self.active().and_then(|i| self.scene.get(i)).map_or(2, |i| i.level);
                let like = Poly { mat: self.cur_mat(), ..Default::default() };
                self.edit(name, |m, _| {
                    let live = p.b("tess") && m.has_subd();
                    if live {
                        more::freeze(m, level);
                    }
                    let l: Vec<usize> = m.work_curves().into_iter().filter(|c| m.curves[*c].closed).collect();
                    if !live && l.is_empty() {
                        return Err("There is no subdivision surface and no closed curve to freeze".into());
                    }
                    if !l.is_empty() && curve::fill(m, &l, &like) > 0 {
                        let used = m.used();
                        let mut i = 0;
                        m.curves.retain(|_| {
                            i += 1;
                            !l.contains(&(i - 1))
                        });
                        m.drop_orphans(&used);
                    }
                    Ok(())
                })
            }
            Form::Boolean => self.tool_once(Kind::Boolean, p),
            Form::Drill => self.tool_once(Kind::SolidDrill, p),
            Form::AxisDrill => self.tool_once(Kind::AxisDrill, p),
            Form::Unify => {
                let mut n = 0;
                self.edit(name, |m, _| {
                    n = unify(m, p.b("force"));
                    Ok(())
                });
                self.tell(format!("Removed {n} doubled polygons"));
            }
            Form::Cleanup => {
                let mut told = String::new();
                self.edit(name, |m, _| {
                    told = clean(m, p);
                    Ok(())
                });
                self.tell(told);
            }
            Form::Retopo => {
                let Some(id) = self.active() else { return };
                let old = self.scene.mesh().unwrap().clone();
                let n = if p.u("mode") == 0 { (old.polys.len() as f32 * p.f("part")) as usize } else { p.u("count") }.clamp(24, 60000);
                let made = match sdf::retopo(&old, n, p.f("angle")) {
                    Ok(m) => m,
                    Err(e) => return self.warn(e),
                };
                if !p.b("new") {
                    return self.edit(name, |m, _| {
                        *m = made;
                        Ok(())
                    });
                }
                self.remember(name);
                self.drop_tool();
                let i = self.scene.get(id).unwrap().clone();
                self.scene.get_mut(id).unwrap().visible = false;
                let k = self.scene.add(&format!("{} Retopo", i.name), What::Mesh(made.into()));
                let t = self.scene.get_mut(k).unwrap();
                (t.pos, t.rot, t.scl, t.parent) = (i.pos, i.rot, i.scl, i.parent);
                self.scene.sel = vec![k];
                self.say("The new net is an item of its own; the original is hidden");
            }
            Form::Part => self.edit(name, |m, _| {
                let l = m.work_polys();
                if text.trim().is_empty() {
                    return Err("Give the part a name".into());
                }
                let k = m.part_id(text.trim());
                l.iter().for_each(|p| m.polys[*p as usize].part = k);
                Ok(())
            }),
            Form::ToCurves => {
                let kind = [Line::Curve, Line::Bezier, Line::BSpline][p.u("kind").min(2)];
                let turn = |m: &mut Mesh| -> Result<Vec<usize>, String> {
                    let was = m.curves.len();
                    if more::edges_to_curves(m) == 0 {
                        return Err("Select edges first".into());
                    }
                    let l: Vec<usize> = (was..m.curves.len()).collect();
                    if kind != Line::Curve {
                        curve::convert(m, &l, kind);
                    }
                    Ok(l)
                };
                if !p.b("new") {
                    return self.edit(name, |m, _| turn(m).map(|_| ()));
                }
                let (Some(id), Some(m)) = (self.active(), self.scene.mesh()) else { return };
                let mut m = (**m).clone();
                match turn(&mut m) {
                    Err(e) => self.warn(e),
                    Ok(l) => {
                        let mut o = Mesh::default();
                        for c in l {
                            let c = &m.curves[c];
                            let v = c.v.iter().map(|v| o.add_vert(m.pos[*v as usize])).collect();
                            o.curves.push(Curve { v, ..c.clone() });
                        }
                        self.remember(name);
                        self.drop_tool();
                        let i = self.scene.get(id).unwrap().clone();
                        let k = self.scene.add(&format!("{} Curves", i.name), What::Mesh(o.into()));
                        let t = self.scene.get_mut(k).unwrap();
                        (t.pos, t.rot, t.scl, t.parent) = (i.pos, i.rot, i.scl, i.parent);
                        self.scene.sel = vec![k];
                    }
                }
            }
            Form::Reorder => self.edit(name, |m, mode| {
                if mode != Mode::Vert || m.sel_v.is_empty() {
                    return Err("Select vertices first".into());
                }
                let n = m.pos.len() as u32;
                let f = m.vert_flags(&m.sel_v);
                let rest = (0..n).filter(|v| !f[*v as usize]);
                let order: Vec<u32> = match p.u("mode") {
                    0 => {
                        let mut to: Vec<u32> = (0..n).collect();
                        let mut slots = m.sel_v.clone();
                        slots.sort_unstable();
                        slots.iter().zip(&m.sel_v).for_each(|(s, v)| to[*s as usize] = *v);
                        to
                    }
                    1 => m.sel_v.iter().copied().chain(rest).collect(),
                    _ => {
                        let sel = m.sel_v.clone();
                        rest.chain(sel).collect()
                    }
                };
                m.reorder(&order);
                Ok(())
            }),
            Form::Time => {
                let (a, b) = (p.f("start").round(), p.f("end").round());
                if b <= a {
                    return self.warn("The end must come after the start");
                }
                self.remember(name);
                (self.scene.time.start, self.scene.time.end) = (a, b);
                let t = self.scene.time.now.clamp(a, b);
                self.scene.go_to(t);
            }
            Form::Material => {
                let new = !self.scene.materials.iter().any(|m| m.name == text.trim());
                self.set_material(text);
                if let Some(m) = self.scene.materials.iter_mut().find(|m| new && m.name == text.trim()) {
                    (m.diff_col, m.diff_amt, m.spec_amt) = (col, p.f("diffuse"), p.f("specular"));
                    if !p.b("smooth") {
                        m.smooth = 0.0;
                    }
                }
            }
        }
    }
    /// A result worth telling, unless something went wrong before.
    fn tell(&mut self, t: String) {
        if !self.note.1 {
            self.say(t);
        }
    }
    /// Runs a tool once with these settings and puts it away.
    fn tool_once(&mut self, k: Kind, p: &Params) {
        self.start_tool(k);
        if self.sess.is_none() {
            return;
        }
        self.begin();
        let s = self.sess.as_mut().unwrap();
        p.0.iter().filter(|a| !a.key.starts_with('-')).for_each(|a| s.params.set(a.key, p.u(a.key) as f32));
        self.refresh();
        self.drop_tool();
    }
}

// ---------------------------------------------------------------- the work on the mesh

/// The distance at which two points count as one place.
fn auto(m: &Mesh) -> f32 {
    m.bounds_all().map_or(1e-6, |(a, b)| (a.distance(b) * 1e-5).max(1e-6))
}
/// Moves groups of points together, onto the last one or into the middle.
fn join(m: &mut Mesh, groups: &[Vec<u32>], average: bool, keep: bool) {
    let mut to: Vec<u32> = (0..m.pos.len() as u32).collect();
    for g in groups.iter().filter(|g| !g.is_empty()) {
        let last = *g.last().unwrap();
        if average {
            m.pos[last as usize] = g.iter().map(|v| m.pos[*v as usize]).sum::<Vec3>() / g.len() as f32;
        }
        g.iter().for_each(|v| to[*v as usize] = last);
    }
    m.weld(&to, keep);
}
/// Which points come together when runs of edges are joined onto the run selected last.
pub fn edge_pairs(m: &Mesh) -> Result<Vec<Vec<u32>>, String> {
    let c = ops::chains(&m.sel_e);
    let e = *m.sel_e.last().ok_or("Select edges first")?;
    let k = c.iter().position(|c| c.0.contains(&e.0) && c.0.contains(&e.1)).unwrap_or(0);
    if c.len() < 2 {
        // One run comes down to a single point.
        return Ok(vec![m.sel_as_verts(Mode::Edge)]);
    }
    let to = &c[k].0;
    if c.iter().any(|x| x.0.len() != to.len() || x.1 != c[k].1) {
        return Err("The runs of edges need the same number of edges to be joined".into());
    }
    let n = to.len();
    let mut out: Vec<Vec<u32>> = vec![vec![]; n];
    for (_, x) in c.iter().enumerate().filter(|x| x.0 != k) {
        // Every way round that keeps the order; the one with the shortest ways wins.
        let shifts = if x.1 { n } else { 1 };
        let at = |i: usize, s: usize, back: bool| x.0[if back { (s + n - i % n) % n } else { (s + i) % n }];
        let far = |s: usize, back: bool| (0..n).map(|i| m.pos[at(i, s, back) as usize].distance(m.pos[to[i] as usize])).sum::<f32>();
        let mut best = (f32::INFINITY, 0, false);
        for s in 0..shifts {
            for (s, back) in [(s, false), (if x.1 { s } else { n - 1 }, true)] {
                let d = far(s, back);
                if d < best.0 {
                    best = (d, s, back);
                }
            }
        }
        (0..n).for_each(|i| out[i].push(at(i, best.1, best.2)));
    }
    out.iter_mut().zip(to).for_each(|(o, v)| o.push(*v));
    Ok(out)
}
/// Cuts the surface open along edges. Returns how many points were doubled.
pub fn split_along(m: &mut Mesh, edges: &[E], gap: f32, caps: bool) -> usize {
    let cut: Set<E> = edges.iter().copied().collect();
    let t = m.topo();
    let old = m.clone();
    let mut from: Vec<u32> = (0..m.pos.len() as u32).collect();
    let mut verts: Vec<u32> = edges.iter().flat_map(|e| [e.0, e.1]).collect();
    verts.sort_unstable();
    verts.dedup();
    let mut made = 0;
    for v in verts {
        let ps = &t.vpolys[v as usize];
        // Polygons round the point stay together where they share an edge that is not cut.
        let mut uf = Uf::new(ps.len());
        let mut seen: Map<u32, usize> = Map::default();
        let next = |p: u32| {
            let q = &old.polys[p as usize].v;
            let i = q.iter().position(|x| *x == v).unwrap();
            (q[(i + q.len() - 1) % q.len()], q[(i + 1) % q.len()])
        };
        for (i, p) in ps.iter().enumerate() {
            let (a, b) = next(*p);
            for w in [a, b].into_iter().filter(|w| !cut.contains(&ek(v, *w))) {
                match seen.get(&w) {
                    Some(j) => uf.join(i as u32, *j as u32),
                    None => {
                        seen.insert(w, i);
                    }
                }
            }
        }
        let mut groups: Vec<(u32, Vec<u32>)> = vec![];
        for (i, p) in ps.iter().enumerate() {
            let r = uf.find(i as u32);
            match groups.iter_mut().find(|g| g.0 == r) {
                Some(g) => g.1.push(*p),
                None => groups.push((r, vec![*p])),
            }
        }
        if groups.len() < 2 {
            continue;
        }
        for (k, (_, l)) in groups.iter().enumerate() {
            let me = if k == 0 {
                v
            } else {
                made += 1;
                from.push(v);
                m.add_vert(old.pos[v as usize])
            };
            // Away from the cut, along the surface.
            let mut d = Vec3::ZERO;
            for p in l {
                let (a, b) = next(*p);
                let (n, at) = (old.normal(*p as usize), old.pos[v as usize]);
                if cut.contains(&ek(v, b)) {
                    d += n.cross(old.pos[b as usize] - at).normalize_or_zero();
                }
                if cut.contains(&ek(a, v)) {
                    d += n.cross(at - old.pos[a as usize]).normalize_or_zero();
                }
                if me != v {
                    let q = &mut m.polys[*p as usize];
                    q.v.iter_mut().filter(|x| **x == v).for_each(|x| *x = me);
                    q.uv.iter_mut().filter(|x| x.0 == v).for_each(|x| x.0 = me);
                }
            }
            m.pos[me as usize] += d.normalize_or_zero() * gap * 0.5;
        }
    }
    if made > 0 && caps {
        let t = m.topo();
        let open: Vec<(u32, u32)> =
            t.he.keys().filter(|e| !t.he.contains_key(&(e.1, e.0)) && cut.contains(&ek(from[e.0 as usize], from[e.1 as usize]))).map(|e| (e.1, e.0)).collect();
        let mut open = open;
        open.sort_unstable();
        for l in ops::loops_of(&open) {
            let mut o: Vec<u32> = l.iter().map(|v| from[*v as usize]).collect();
            o.sort_unstable();
            o.dedup();
            // A slit that starts and ends in the surface has no cross section.
            if o.len() == l.len() && l.len() > 2 {
                let like = t.polys_of(ek(l[0], l[1])).first().map(|p| Poly { uv: vec![], ..m.polys[*p as usize].clone() }).unwrap_or_default();
                m.add_poly(l, &like);
            }
        }
    }
    m.prune_edges();
    made
}
/// Removes polygons with the same points facing the same way; `force` also when their tags differ.
pub fn unify(m: &mut Mesh, force: bool) -> usize {
    let mut seen = std::collections::HashSet::new();
    let keep: Vec<bool> = m
        .polys
        .iter()
        .map(|p| {
            let mut k = p.v.clone();
            let first = (0..k.len()).min_by_key(|i| k[*i]).unwrap_or(0);
            k.rotate_left(first);
            seen.insert((k, if force { (0, 0) } else { (p.mat, p.part) }))
        })
        .collect();
    let used = m.used();
    let n = keep.iter().filter(|k| !**k).count();
    m.retain_polys(&keep);
    m.drop_orphans(&used);
    n
}
fn clean(m: &mut Mesh, p: &Params) -> String {
    let (v0, p0) = (m.pos.len(), m.polys.len());
    let all = |m: &Mesh| (0..m.pos.len() as u32).collect::<Vec<_>>();
    if p.b("merge") {
        let v = all(m);
        ops::merge_verts(m, &v, 1e-6, true);
    }
    if p.b("gaps") {
        // Open borders that nearly touch.
        let t = m.topo();
        let mut rim: Vec<u32> = t.edges.iter().enumerate().filter(|(i, _)| t.epolys[*i].len() == 1).flat_map(|(_, e)| [e.0, e.1]).collect();
        rim.sort_unstable();
        rim.dedup();
        let d = auto(m) * 10.0;
        ops::merge_verts(m, &rim, d, true);
    }
    if p.b("twice") {
        m.polys.iter_mut().filter(|p| p.v.len() > 2).for_each(|p| p.v = tidy_loop(&p.v));
    }
    let keep: Vec<bool> = (0..m.polys.len())
        .map(|i| match m.polys[i].v.len() {
            0 => false,
            1 => !p.b("one"),
            2 => !p.b("two"),
            _ => !p.b("twice") || m.area(i) > 1e-14,
        })
        .collect();
    m.retain_polys(&keep);
    if p.b("unify") {
        unify(m, p.b("force"));
    }
    if p.b("line") {
        let t = m.topo();
        let mut drop = vec![false; m.pos.len()];
        for (v, near) in t.vverts.iter().enumerate() {
            if let [a, b] = near[..] {
                let (x, y) = ((m.pos[v] - m.pos[a as usize]).normalize_or_zero(), (m.pos[b as usize] - m.pos[v]).normalize_or_zero());
                drop[v] = x.dot(y) > 0.999_999 && t.vpolys[v].iter().all(|p| m.polys[*p as usize].v.len() > 3);
            }
        }
        // A polygon that would lose too many corners keeps them all.
        for q in &m.polys {
            if q.v.iter().filter(|v| !drop[**v as usize]).count() < 3 {
                q.v.iter().for_each(|v| drop[*v as usize] = false);
            }
        }
        for q in &mut m.polys {
            q.v.retain(|v| !drop[*v as usize]);
            q.uv.retain(|u| !drop[u.0 as usize]);
        }
        m.prune_edges();
    }
    if p.b("face") {
        let l: Vec<u32> = (0..m.polys.len() as u32).filter(|p| m.polys[*p as usize].v.len() > 2).collect();
        ops::unify(m, &l);
    }
    if p.b("loose") {
        let used = m.used();
        m.retain_verts(&used);
    }
    format!("Removed {} vertices and {} polygons", v0.saturating_sub(m.pos.len()), p0.saturating_sub(m.polys.len()))
}
/// Turns a net of quads by 45 degrees: every quad is cut along one diagonal, and the old edges go.
pub fn redirect(m: &mut Mesh) -> Result<(), String> {
    let l = m.work_polys();
    if l.is_empty() || l.iter().any(|p| m.polys[*p as usize].v.len() != 4) {
        return Err("This works on a net of quads; select quads first".into());
    }
    let inside = m.poly_flags(&l);
    let t = m.topo();
    // Every other point, like the dark fields of a chessboard.
    let mut side = vec![0u8; m.pos.len()];
    for p in &l {
        let s = m.polys[*p as usize].v[0];
        if side[s as usize] > 0 {
            continue;
        }
        side[s as usize] = 1;
        let mut todo = vec![s];
        while let Some(v) = todo.pop() {
            for p in t.vpolys[v as usize].iter().filter(|p| inside[**p as usize]) {
                let q = &m.polys[*p as usize].v;
                let i = q.iter().position(|x| *x == v).unwrap();
                for w in [q[(i + 1) % 4], q[(i + 3) % 4]] {
                    let want = 3 - side[v as usize];
                    if side[w as usize] == 0 {
                        side[w as usize] = want;
                        todo.push(w);
                    } else if side[w as usize] != want {
                        return Err("The flow of this net cannot be turned; its quads do not alternate".into());
                    }
                }
            }
        }
    }
    let used = m.used();
    let mut new = vec![];
    for v in (0..m.pos.len()).filter(|v| side[*v] == 2) {
        // Round every light point: the triangles beside it become one polygon.
        let mut next: Map<u32, (u32, u32)> = Map::default();
        for p in t.vpolys[v].iter().filter(|p| inside[**p as usize]) {
            let q = &m.polys[*p as usize].v;
            let i = q.iter().position(|x| *x == v as u32).unwrap();
            next.insert(q[(i + 1) % 4], (q[(i + 3) % 4], *p));
        }
        while !next.is_empty() {
            let ends: Set<u32> = next.values().map(|n| n.0).collect();
            // An open fan starts at the polygon nobody leads to.
            let first = next.keys().copied().filter(|k| !ends.contains(k)).min().or_else(|| next.keys().copied().min()).unwrap();
            let (mut ring, mut e, mut like) = (vec![first], first, 0);
            while let Some((to, p)) = next.remove(&e) {
                like = p;
                e = to;
                if to != first {
                    ring.push(to);
                }
            }
            let whole = e == first && t.vpolys[v].iter().all(|p| inside[*p as usize]);
            if !whole {
                ring.push(v as u32);
            }
            if ring.len() > 2 {
                let q = &m.polys[like as usize];
                new.push(Poly { v: ring, uv: vec![], ..q.clone() });
            }
        }
    }
    let mut uv: Map<u32, glam::Vec2> = Map::default();
    l.iter().flat_map(|p| m.polys[*p as usize].uv.clone()).for_each(|(v, u)| {
        uv.entry(v).or_insert(u);
    });
    let keep: Vec<bool> = inside.iter().map(|i| !i).collect();
    m.retain_polys(&keep);
    let first = m.polys.len() as u32;
    let sel = new.len() as u32;
    for mut q in new {
        q.uv = q.v.iter().filter_map(|v| Some((*v, *uv.get(v)?))).collect();
        m.polys.push(q);
    }
    m.clear_sel();
    m.sel_p = (first..first + sel).collect();
    m.drop_orphans(&used);
    m.prune_edges();
    Ok(())
}
/// Turns the edge that two neighbouring selected polygons share.
pub fn spin_pairs(m: &mut Mesh) -> Result<(), String> {
    let f = m.poly_flags(&m.sel_p);
    let small = |p: u32| (3..=4).contains(&m.polys[p as usize].v.len());
    let t = m.topo();
    let mut taken = vec![false; m.polys.len()];
    let mut l = vec![];
    for (e, ps) in t.edges.iter().zip(&t.epolys) {
        if let [a, b] = ps[..]
            && f[a as usize]
            && f[b as usize]
            && small(a)
            && small(b)
            && !taken[a as usize]
            && !taken[b as usize]
        {
            (taken[a as usize], taken[b as usize]) = (true, true);
            l.push(*e);
        }
    }
    if l.is_empty() {
        return Err("Select two neighbouring polygons with three or four sides first".into());
    }
    let keep = std::mem::replace(&mut m.sel_e, l);
    ops::spin_edges(m);
    m.sel_e = keep;
    m.prune_edges();
    Ok(())
}
/// Makes all curves run the same way round as the first.
pub fn wind(m: &mut Mesh) -> Result<usize, String> {
    let l = m.work_curves();
    if l.len() < 2 {
        return Err("This needs two or more curves".into());
    }
    let turn = |m: &Mesh, c: usize| newell(m.curves[c].v.iter().map(|v| m.pos[*v as usize]));
    let first = turn(m, l[0]);
    let mut n = 0;
    for c in l[1..].iter().copied() {
        if turn(m, c).dot(first) < 0.0 {
            m.curves[c].v.reverse();
            n += 1;
        }
    }
    Ok(n)
}
/// Adds the selected edges to a selection set with a fixed name.
pub fn mark(m: &mut Mesh, name: &str) -> Result<(), String> {
    if m.sel_e.is_empty() {
        return Err("Select edges first".into());
    }
    way::assign(m, Mode::Edge, name, false)
}
