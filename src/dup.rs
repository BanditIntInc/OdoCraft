//! Copies: where the tools of the Duplicate tab put them, and what the copies are made of.
use crate::app::*;
use crate::cmds::Ext;
use crate::curve;
use crate::cut::Blade;
use crate::deform::Row;
use crate::extra::{foot, other, path};
use crate::mesh::*;
use crate::more;
use crate::ops;
use crate::scene::What;
use crate::shelf::LeftTab;
use crate::tools::*;
use glam::{Mat3, Mat4, Quat, Vec3};
use std::sync::Arc;

/// What a copying tool makes.
pub const MAKE: &[&str] = &["Geometry", "Instances", "Replicator", "Move Existing Parts"];
/// Turn and shift of one copy.
pub type Place = (Mat3, Vec3);

pub const LIMIT: usize = 4_000_000;

// ---------------------------------------------------------------- the tab

/// The rows of the tab from top to bottom. A group without a name follows a plain line.
pub fn rows() -> Vec<(&'static str, Vec<Row>)> {
    use Row::*;
    let t = |k| One(Cmd::Tool(k));
    vec![
        ("Extend", vec![t(Kind::RadialSweep), t(Kind::Bridge), Some(4)]),
        ("Clone", vec![Some(5), Some(6), Some(7)]),
        ("Array", vec![Some(8), Some(9)]),
        ("Duplicate", vec![Some(10), t(Kind::Symmetrize)]),
        ("", vec![Some(11), t(Kind::Tack), t(Kind::Paste)]),
        ("Commands", vec![One(Cmd::Duplicate), One(Cmd::X(Ext::DupTree))]),
    ]
}
/// Tools that share a row, in the order of the corner menus.
pub fn shared() -> Vec<Vec<Cmd>> {
    use Cmd::Tool as T;
    let l = |k, n: &[&str]| -> Vec<Cmd> { std::iter::once(T(k)).chain(n.iter().map(|n| Cmd::preset(n))).collect() };
    let mut out = l(Kind::CurveExtrude, &["Bezier Extrude", "B-Spline Extrude"]);
    out.push(T(Kind::PenExtrude));
    vec![
        out,
        l(Kind::Clone, &["Instance Clone", "Replica Clone"]),
        l(
            Kind::CurveClone,
            &[
                "Curve Instance", "Curve Replica", "Curve Transform", "Bezier Clone", "Bezier Instance", "Bezier Replica", "Bezier Transform", "B-Spline Clone", "B-Spline Instance", "B-Spline Replica",
                "B-Spline Transform", "Pen Clone", "Pen Instance", "Pen Replicate", "Transform Pen",
            ],
        ),
        l(Kind::Scatter, &["Instance Scatter", "Replica Scatter", "Transform Scatter"]),
        l(Kind::Array, &["Instance Array", "Replica Array", "Transform Array"]),
        l(Kind::RadialArray, &["Instance Radial Array", "Replica Radial Array", "Transform Radial Array"]),
        l(Kind::Mirror, &["Instance Mirror", "Replica Mirror"]),
        l(Kind::MeshPaint, &["Mesh Paint Instance", "Mesh Paint Replica"]),
    ]
}

// ---------------------------------------------------------------- places

/// The path that copies follow: the clicked points, or else a curve that is there already.
fn rail(m: &Mesh, p: &Params, cx: &Cx) -> Result<Vec<Vec3>, String> {
    if !cx.pts.is_empty() {
        return Ok(path(p, &cx.pts, p.b("closed") && cx.pts.len() > 2));
    }
    crate::extra::rail(m, cx)
}
/// Turned and sized round `mid`, then shifted by `d`.
fn about(r: Mat3, mid: Vec3, d: Vec3) -> Place {
    (r, if r == Mat3::IDENTITY { d } else { mid + d - r * mid })
}
/// Does this tool spread the mesh of another item?
pub fn from_other(k: Kind, p: &Params, m: &Mesh) -> bool {
    k == Kind::MeshPaint || k == Kind::Scatter && p.u("on") == 1 && m.sel_p.is_empty()
}

/// Where the cloning tools put their copies.
pub fn places(k: Kind, m: &Mesh, p: &Params, cx: &Cx) -> Result<Vec<Place>, String> {
    let ax = Vec3::AXES[if p.has("axis") { p.u("axis").min(2) } else { 1 }];
    let polys = m.work_polys();
    let verts: Vec<u32> = polys.iter().flat_map(|q| m.polys[*q as usize].v.clone()).collect();
    let (lo, hi) = m.bounds(&verts).unwrap_or_default();
    let mid = (lo + hi) * 0.5;
    let mut l = vec![];
    match k {
        Kind::Array => {
            let n = [p.u("nx"), p.u("ny"), p.u("nz")];
            let mut step = Vec3::new(p.f("ox"), p.f("oy"), p.f("oz"));
            if p.b("between") {
                // The offset is the way to the last copy.
                (0..3).for_each(|i| step[i] /= (n[i].max(2) - 1) as f32);
            }
            let r = Mat3::from_quat(euler(p.v3(ROT))) * Mat3::from_diagonal(p.v3(SCL));
            let jit = Vec3::new(p.f("jx"), p.f("jy"), p.f("jz"));
            for x in 0..n[0] {
                for y in 0..n[1] {
                    for z in 0..n[2] {
                        if x + y + z > 0 {
                            let i = (x * n[1] + y) * n[2] + z;
                            let h = |c: i32| hash(i as i32, c, 7) * 2.0 - 1.0;
                            let d = step * Vec3::new(x as f32, y as f32, z as f32);
                            l.push(about(r, mid, if jit == Vec3::ZERO { d } else { d + jit * Vec3::new(h(0), h(1), h(2)) }));
                        }
                    }
                }
            }
        }
        Kind::RadialArray => {
            let (n, c) = (p.u("count"), p.v3(CEN));
            let (s, e) = (p.f("start"), p.f("end"));
            let whole = ((e - s).abs() - 360.0).abs() < 0.01;
            let step = (e - s) / if whole { n } else { n.max(2) - 1 } as f32;
            l.extend((1..n).map(|i| {
                let r = Mat3::from_axis_angle(ax, (s + step * i as f32).to_radians());
                (r, c - r * c + ax * p.f("offset") * i as f32 / (n - 1) as f32)
            }));
        }
        Kind::Clone => {
            let (c, n) = (p.v3(CEN), p.u("count"));
            let r = Mat3::from_quat(euler(p.v3(ROT))) * p.f("scale");
            let step = if p.b("between") { p.v3(POS) / n.max(1) as f32 } else { p.v3(POS) };
            let d = c + step - r * c;
            let mut t = (Mat3::IDENTITY, Vec3::ZERO);
            for _ in 0..n {
                t = (r * t.0, r * t.1 + d);
                l.push(t);
            }
        }
        Kind::Mirror => {
            let a = p.u("axis");
            let mut s = Vec3::ONE;
            s[a] = -1.0;
            l.push((Mat3::from_diagonal(s), Vec3::AXES[a] * 2.0 * p.f(CEN[a])));
        }
        Kind::CurveClone => {
            if cx.pts.len() == 1 {
                // The first click only begins the path.
                return Ok(l);
            }
            let r = rail(m, p, cx)?;
            // Straight paths carry one copy at every clicked point.
            let at: Vec<Vec3> = if p.u("path") == 0 && !cx.pts.is_empty() { cx.pts.clone() } else { curve::even(&r, p.u("count")) };
            l.extend(curve::stand(&at, p.b("align")).into_iter().map(|(r, at)| (r, at - r * mid)));
        }
        Kind::Scatter if p.u("on") == 0 => {
            let (ang, range, cen) = (p.v3(ROT), Vec3::new(p.f("jx"), p.f("jy"), p.f("jz")), p.v3(CEN));
            for i in 0..p.i("count") {
                let h = |c: i32| hash(i, c, p.i("seed")) * 2.0 - 1.0;
                let r = Mat3::from_quat(euler(ang * Vec3::new(h(3), h(4), h(5)))) * (1.0 + h(6) * p.f("rand"));
                l.push(about(r, mid, cen + range * Vec3::new(h(0), h(1), h(2))));
            }
        }
        Kind::Scatter => {
            // Without a selection the other mesh is spread over this one.
            let (src, on): (Mesh, Vec<u32>) = if m.sel_p.is_empty() {
                (other(cx)?, polys)
            } else {
                let f = m.poly_flags(&m.sel_p);
                (ops::extract(m, &m.sel_p), (0..m.polys.len() as u32).filter(|q| !f[*q as usize]).collect())
            };
            if on.is_empty() {
                return Err("Leave some polygons unselected; the copies land on those".into());
            }
            let foot = foot(&src);
            l.extend(more::scatter(m, &on, p.u("count"), p.u("seed") as u32, p.f("rand"), p.b("align")).into_iter().map(|(r, at)| (r, at - r * foot)));
        }
        Kind::MeshPaint if !cx.pts.is_empty() => {
            let foot = foot(&other(cx)?);
            let blade = Blade::new(m);
            // Far jumps between two points are separate strokes.
            let step = p.f("width");
            let mut at: Vec<Vec3> = vec![cx.pts[0]];
            for w in cx.pts.windows(2) {
                while w[1].distance(*at.last().unwrap()) >= step && w[0].distance(w[1]) < step * 8.0 {
                    let o = *at.last().unwrap();
                    at.push(o + (w[1] - o).normalize_or(Vec3::Y) * step);
                }
                if w[0].distance(w[1]) >= step * 8.0 {
                    at.push(w[1]);
                }
            }
            for (i, q) in at.into_iter().enumerate() {
                let Some((_, t, q)) = blade.bvh.closest(q, f32::INFINITY) else { continue };
                let r = |k: i32| hash(i as i32, k, p.i("seed"));
                let up = if p.b("align") { blade.normal(t) } else { Vec3::Y };
                let turn = Mat3::from_quat(Quat::from_rotation_arc(Vec3::Y, up)) * Mat3::from_rotation_y(if p.i("seed") == 0 { 0.0 } else { r(1) * std::f32::consts::TAU });
                let turn = turn * (p.f("size") * (1.0 - p.f("rand") * r(2)));
                l.push((turn, q - turn * foot));
            }
        }
        _ => {}
    }
    // Compounded turns and sizes can overflow; such a place is refused here, before any copy is made of it.
    if l.iter().any(|(r, d)| !(r.x_axis.is_finite() && r.y_axis.is_finite() && r.z_axis.is_finite() && d.is_finite())) {
        return Err("These values are too extreme for this shape".into());
    }
    Ok(l)
}

/// How a part of its own is brought to its place: the point that is moved, where it goes, and the turn.
struct Move {
    from: Vec3,
    to: Vec3,
    turn: Mat3,
}
/// Spreads parts that are there already over the places, instead of making new ones. `c` are the middles, `low` the feet of the parts.
fn moves(k: Kind, m: &Mesh, p: &Params, cx: &Cx, c: &[Vec3], low: &[Vec3]) -> Result<Vec<Move>, String> {
    let n = c.len();
    let mut p = p.clone();
    if p.has("count") {
        p.set("count", if k == Kind::Clone { n - 1 } else { n } as f32);
    }
    let on_faces = k == Kind::Scatter && p.u("on") == 1;
    let m = if on_faces && m.sel_p.is_empty() {
        return Err("Select the parts to spread; they land on the rest of the mesh".into());
    } else {
        m
    };
    let l = places(k, m, &p, cx)?;
    let to = |t: &Place, q: Vec3| t.0 * q + t.1;
    let verts: Vec<u32> = m.work_polys().iter().flat_map(|q| m.polys[*q as usize].v.clone()).collect();
    let mid = m.bounds(&verts).map(|(a, b)| (a + b) * 0.5).unwrap_or_default();
    Ok(match k {
        Kind::CurveClone => l.iter().zip(c).map(|(t, c)| Move { from: *c, to: to(t, mid), turn: t.0 }).collect(),
        Kind::Scatter if !on_faces => l.iter().zip(c).map(|(t, c)| Move { from: *c, to: *c + to(t, mid) - mid, turn: t.0 }).collect(),
        Kind::Scatter => {
            let foot = foot(&ops::extract(m, &m.sel_p));
            l.iter().zip(low).map(|(t, f)| Move { from: *f, to: to(t, foot), turn: t.0 }).collect()
        }
        // The first part stays where it is and starts the row.
        _ => l.iter().zip(&c[1..]).map(|(t, q)| Move { from: *q, to: to(t, c[0]), turn: t.0 }).collect(),
    })
}
const FEW: &str = "This moves separate parts to their places; it needs at least two of them";

/// The geometry a copying tool leaves behind.
pub fn build(k: Kind, m: &mut Mesh, p: &Params, cx: &Cx) -> Result<(), String> {
    let polys = m.work_polys();
    if p.u("as") == 3 {
        let mode = cx.mode;
        // Whole bodies count, unless parts of them are selected.
        let parts = ops::clusters(m, mode);
        if parts.len() < 2 {
            return Err(FEW.into());
        }
        let b: Vec<(Vec3, Vec3)> = parts.iter().map(|v| m.bounds(v).unwrap_or_default()).collect();
        let c: Vec<Vec3> = b.iter().map(|(a, b)| (*a + *b) * 0.5).collect();
        let low: Vec<Vec3> = b.iter().zip(&c).map(|(b, c)| Vec3::new(c.x, b.0.y, c.z)).collect();
        let l = moves(k, m, p, cx, &c, &low)?;
        // The first part stays, except on paths and when scattered.
        let skip = usize::from(!matches!(k, Kind::CurveClone | Kind::Scatter));
        for (t, v) in l.iter().zip(&parts[skip..]) {
            v.iter().for_each(|v| m.pos[*v as usize] = t.to + t.turn * (m.pos[*v as usize] - t.from));
        }
        return Ok(());
    }
    if k == Kind::Mirror {
        ops::mirror(m, &polys, p.u("axis"), p.f(CEN[p.u("axis")]), p.b("merge"), p.f("dist"));
        return Ok(());
    }
    let l = places(k, m, p, cx)?;
    if from_other(k, p, m) {
        if l.is_empty() {
            return Ok(());
        }
        let src = other(cx)?;
        if l.len() * src.polys.len() > LIMIT {
            return Err("That would make too many polygons".into());
        }
        let all: Vec<u32> = (0..src.polys.len() as u32).collect();
        let mut o = src;
        let n = o.polys.len();
        ops::copies(&mut o, &all, &l);
        let new: Vec<u32> = (n as u32..o.polys.len() as u32).collect();
        m.append(&ops::extract(&o, &new));
        return Ok(());
    }
    if l.len() * polys.len() > LIMIT {
        return Err("That would make too many polygons".into());
    }
    ops::copies(m, &polys, &l);
    Ok(())
}

// ---------------------------------------------------------------- setting one part down

/// The points that the Tack Tool moves, and the polygons that are none of them.
pub fn piece(m: &Mesh, mode: Mode, whole: bool) -> (Vec<u32>, Vec<u32>) {
    let mut f = m.vert_flags(&m.sel_as_verts(mode));
    if whole {
        let mut uf = ops::Uf::new(m.pos.len());
        m.polys.iter().for_each(|p| p.v.iter().for_each(|v| uf.join(p.v[0], *v)));
        let on: std::collections::HashSet<u32> = (0..f.len()).filter(|v| f[*v]).map(|v| uf.find(v as u32)).collect();
        f = (0..f.len() as u32).map(|v| on.contains(&uf.find(v))).collect();
    }
    let rest = (0..m.polys.len() as u32).filter(|p| !m.polys[*p as usize].v.iter().any(|v| f[*v as usize])).collect();
    ((0..f.len() as u32).filter(|v| f[*v as usize]).collect(), rest)
}
/// Everything the piece can be set down on: the rest of its mesh and the other meshes.
pub fn ground(m: &Mesh, mode: Mode, back: Option<&Mesh>) -> Option<Arc<Blade>> {
    let mut g = if m.sel_count(mode) > 0 { ops::extract(m, &piece(m, mode, true).1) } else { m.clone() };
    if m.sel_count(mode) > 0
        && let Some(b) = back
    {
        g.append(b);
    }
    (!g.polys.is_empty()).then(|| Arc::new(Blade::new(&g)))
}
/// Sets the selected part down on the last clicked place, its selected side against the surface.
/// Without a selection a copy of the other mesh is set down instead.
pub fn tack(m: &mut Mesh, p: &Params, cx: &Cx) -> Result<(), String> {
    let Some(at) = cx.pts.last().copied() else { return Ok(()) };
    let up = ground(m, cx.mode, cx.back.as_deref()).and_then(|b| b.bvh.closest(at, f32::INFINITY).map(|c| b.normal(c.1))).unwrap_or(Vec3::Y);
    let up = if p.b("align") { up } else { Vec3::Y };
    let own = Mat3::from_quat(euler(p.v3(ROT))) * p.f("size");
    let at = at + up * p.f("offset");
    if m.sel_count(cx.mode) == 0 {
        let src = other(cx).map_err(|_| "Select the side that should sit on the surface first".to_string())?;
        let r = Mat3::from_quat(Quat::from_rotation_arc(Vec3::Y, up)) * own;
        let f = foot(&src);
        let mut c = src;
        c.pos.iter_mut().for_each(|v| *v = at + r * (*v - f));
        m.append(&c);
        return Ok(());
    }
    let side = m.sel_as_verts(cx.mode);
    let c = m.bounds(&side).map(|(a, b)| (a + b) * 0.5).unwrap_or_default();
    let n = {
        let f = m.vert_flags(&side);
        let l: Vec<u32> = if cx.mode.comp() == Mode::Poly { m.sel_p.clone() } else { (0..m.polys.len() as u32).filter(|q| m.polys[*q as usize].v.iter().all(|v| f[*v as usize])).collect() };
        let n = avg_normal(m, &l);
        // Without a flat side of its own the part keeps standing upright.
        if n == Vec3::ZERO { -Vec3::Y } else { n }
    };
    let r = if p.b("align") { Mat3::from_quat(crate::align::arc(n, -up)) } else { Mat3::IDENTITY };
    let r = Mat3::from_quat(Quat::from_rotation_arc(Vec3::Y, up)) * own * Mat3::from_quat(Quat::from_rotation_arc(up, Vec3::Y)) * r;
    let (v, _) = piece(m, cx.mode, p.b("conn"));
    let go = |q: Vec3| at + r * (q - c);
    if p.b("copy") {
        let f = m.vert_flags(&v);
        let l: Vec<u32> = if p.b("conn") || cx.mode.comp() != Mode::Poly {
            (0..m.polys.len() as u32).filter(|q| m.polys[*q as usize].v.iter().all(|v| f[*v as usize])).collect()
        } else {
            m.sel_p.clone()
        };
        let mut o = ops::extract(m, &l);
        o.pos.iter_mut().for_each(|q| *q = go(*q));
        m.append(&o);
    } else {
        v.iter().for_each(|v| m.pos[*v as usize] = go(m.pos[*v as usize]));
    }
    Ok(())
}

// ---------------------------------------------------------------- pasting

/// The point of the copied geometry that lies on the centre: its middle, moved by the bias towards a side.
pub fn hold(clip: &Mesh, bias: Vec3) -> Vec3 {
    let (a, b) = clip.bounds_all().unwrap_or_default();
    (a + b) * 0.5 + (b - a) * 0.5 * bias
}
pub fn paste(m: &mut Mesh, p: &Params, cx: &Cx) -> Result<(), String> {
    let Some(clip) = &cx.back else { return Err("Copy something first".into()) };
    let (c, s) = (p.v3(CEN), p.v3(SCL));
    let h = hold(clip, p.v3(BIAS));
    let mut o = (**clip).clone();
    o.pos.iter_mut().for_each(|q| *q = c + (*q - h) * s);
    let (_, first) = m.append(&o);
    m.clear_sel();
    m.sel_p = (first..m.polys.len() as u32).collect();
    Ok(())
}
pub const BIAS: [&str; 3] = ["bx", "by", "bz"];

// ---------------------------------------------------------------- items

impl App {
    /// The items that a tool copies: the selected ones, or the one that is worked on.
    fn sources(&self, s: &Session) -> Vec<u32> {
        let ok = |i: &u32| self.scene.shape(*i).is_some();
        let l: Vec<u32> = if self.item_mode() { self.scene.sel.iter().copied().filter(|i| ok(i) && !s.made.contains(i)).collect() } else { vec![] };
        if l.is_empty() { vec![s.item] } else { l }
    }
    /// Copies as items of their own: instances, one replicator, or plain copies.
    pub fn item_copies(&mut self, s: &Session, cx: &Cx) {
        let kind = s.params.u("as");
        let mut base = (*s.base).clone();
        if self.item_mode() {
            base.clear_sel();
        }
        self.scene.get_mut(s.item).unwrap().what = What::Mesh(s.base.clone());
        self.sess.as_mut().unwrap().made.clear();
        let mut cx = cx.clone();
        let from = if from_other(s.kind, &s.params, &base) {
            let Some(of) = s.drivers.first().copied() else { return self.warn("This needs a second mesh to spread") };
            cx.back = self.merged(&[of], s.item);
            vec![of]
        } else {
            self.sources(s)
        };
        let l = match places(s.kind, &base, &s.params, &cx) {
            Ok(l) => l,
            Err(e) => return self.warn(e),
        };
        if l.is_empty() {
            return;
        }
        let home = self.scene.world(s.item);
        let l: Vec<Mat4> = l.iter().map(|(r, d)| home * Mat4::from_translation(*d) * Mat4::from_mat3(*r) * home.inverse()).collect();
        let mut made = vec![];
        for of in from {
            let i = self.scene.get(of).unwrap().clone();
            let world = self.scene.world(of);
            // An instance of an instance shows the first one.
            let root = if let What::Instance(o) = i.what { o } else { of };
            if kind == 2 {
                let n = self.scene.get(root).and_then(|i| i.mesh()).map(|m| m.polys.len());
                let Some(n) = n else {
                    self.warn("A replicator needs a mesh to repeat");
                    continue;
                };
                if n * l.len() > LIMIT {
                    self.warn("That would make too many polygons");
                    continue;
                }
                let at: Vec<Mat4> = l.iter().map(|t| world.inverse() * *t * world).collect();
                let id = self.scene.add(&format!("{} Replicator", i.name), What::Replica(root, Arc::new(at)));
                self.scene.put(id, world);
                made.push(id);
                continue;
            }
            for t in l.iter().take(5000) {
                let (name, what) = if kind == 1 { (format!("{} Instance", i.name), What::Instance(root)) } else { (i.name.clone(), i.what.clone()) };
                let id = self.scene.add(&name, what);
                self.scene.put(id, *t * world);
                self.scene.get_mut(id).unwrap().level = i.level;
                made.push(id);
            }
        }
        self.sess.as_mut().unwrap().made = made;
    }
    /// Spreads the selected items themselves over the places.
    pub fn move_items(&mut self, s: &Session, cx: &Cx) {
        let l: Vec<(u32, Mat4)> = s.items.iter().map(|(i, _)| (*i, self.scene.world(*i))).collect();
        if l.len() < 2 {
            return self.warn("Select two or more items first; they are moved to the places");
        }
        let home = self.scene.world(s.item);
        let back = home.inverse();
        let c: Vec<Vec3> = l.iter().map(|(_, w)| back.transform_point3(w.w_axis.truncate())).collect();
        let mut base = (*s.base).clone();
        base.clear_sel();
        if s.kind == Kind::Scatter && s.params.u("on") == 1 {
            return self.warn("Items are spread in a box; choose that under Spread");
        }
        let go = match moves(s.kind, &base, &s.params, cx, &c, &c) {
            Ok(l) => l,
            Err(e) => return self.warn(e),
        };
        let skip = usize::from(!matches!(s.kind, Kind::CurveClone | Kind::Scatter));
        for (t, (id, w)) in go.iter().zip(&l[skip..]) {
            let t = home * Mat4::from_translation(t.to) * Mat4::from_mat3(t.turn) * Mat4::from_translation(-t.from) * back;
            self.scene.put(*id, t * *w);
        }
        self.scene.follow();
    }
    /// Copies the selected items, with everything below them if `tree`.
    pub fn copy_items(&mut self, name: &str, tree: bool) {
        let mut l = self.scene.sel.clone();
        if l.is_empty() {
            l.extend(self.active());
        }
        if l.is_empty() {
            return self.warn("Select an item in the list first");
        }
        self.remember(name);
        self.drop_tool();
        let top = l.clone();
        if tree {
            let under: Vec<u32> = self.scene.items.iter().map(|i| i.id).filter(|i| !l.contains(i) && l.iter().any(|t| self.scene.is_under(*i, *t))).collect();
            l.extend(under);
        }
        let mut to = std::collections::HashMap::new();
        for id in &l {
            let i = self.scene.get(*id).unwrap().clone();
            let n = self.scene.add(&i.name, i.what.clone());
            let t = self.scene.get_mut(n).unwrap();
            (t.pos, t.rot, t.scl, t.parent, t.level, t.visible) = (i.pos, i.rot, i.scl, i.parent, i.level, i.visible);
            (t.keys, t.cons, t.skin, t.along) = (i.keys, i.cons, i.skin, i.along);
            to.insert(*id, n);
        }
        if tree {
            // What hung on an original hangs on its copy.
            for n in to.values() {
                let t = self.scene.get_mut(*n).unwrap();
                t.parent = t.parent.map(|p| to.get(&p).copied().unwrap_or(p));
                t.cons.iter_mut().for_each(|c| c.to = to.get(&c.to).copied().unwrap_or(c.to));
                t.skin.iter_mut().for_each(|j| j.0 = to.get(&j.0).copied().unwrap_or(j.0));
                // Bone weights go by the number of the bone.
                if let What::Mesh(m) = &mut t.what {
                    let bone = |n: &str| n.strip_prefix(crate::anim::BONE).and_then(|j| j.parse::<u32>().ok()).and_then(|j| to.get(&j)).map(|j| format!("{}{j}", crate::anim::BONE));
                    if m.maps.iter().any(|k| bone(&k.name).is_some()) {
                        Arc::make_mut(m).maps.iter_mut().for_each(|k| k.name = bone(&k.name).unwrap_or(std::mem::take(&mut k.name)));
                    }
                }
                if let What::Instance(o) | What::Replica(o, _) = &mut t.what {
                    *o = to.get(o).copied().unwrap_or(*o);
                }
                if let Some(f) = &mut t.feed {
                    f.from = to.get(&f.from).copied().unwrap_or(f.from);
                }
                if let What::Grains(g) = &mut t.what {
                    for o in [&mut g.of, &mut g.sim] {
                        *o = o.map(|o| to.get(&o).copied().unwrap_or(o));
                    }
                }
            }
        }
        self.scene.sel = top.iter().map(|i| to[i]).collect();
        self.say("The copy lies on the original; press W to move it away");
    }
    /// A button of the tab that means items, whatever is being edited.
    pub fn tab_copy(&mut self, c: Cmd) -> bool {
        let own = self.left == LeftTab::Duplicate && c == Cmd::Duplicate;
        if own {
            self.copy_items("Duplicate", false);
        }
        own
    }
}
