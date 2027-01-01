//! The surface as it is shown: subdivided, cut into triangles and with smooth normals.
use crate::bvh::Bvh;
use crate::mesh::*;
use crate::subdiv;
use glam::{Vec2, Vec3};
use std::sync::OnceLock;

#[derive(Default)]
pub struct Disp {
    pub pos: Vec<Vec3>,
    pub tris: Vec<[u32; 3]>,
    pub nrm: Vec<[Vec3; 3]>,
    /// Which polygon each triangle belongs to.
    pub poly: Vec<u32>,
    /// Every visible cage edge as a line on the surface.
    pub lines: Vec<(E, Vec<u32>)>,
    /// Where each cage point sits on the surface.
    pub vert: Vec<u32>,
    pub hidden: Vec<bool>,
    /// Texture positions per triangle; empty when nothing is mapped.
    pub uv: Vec<[Vec2; 3]>,
    pub curves: Vec<Vec<Vec3>>,
    bvh: OnceLock<Bvh>,
}

impl Disp {
    /// `angles` holds the smoothing angle of each material in degrees.
    pub fn build(m: &Mesh, level: u32, angles: &[f32]) -> Disp {
        let subd = m.has_subd();
        // Very dense results would only slow the view down.
        let mut lv = level.clamp(1, 6);
        let quads: usize = m.polys.iter().filter(|p| p.subd).map(|p| p.v.len()).sum();
        while lv > 1 && quads << (2 * (lv - 1)) > 3_000_000 {
            lv -= 1;
        }
        let fine = subd.then(|| subdiv::subdivide(m, lv));
        let mut d = Disp { hidden: m.hidden_verts(), ..Default::default() };
        let off = fine.as_ref().map(|f| f.pos.len()).unwrap_or(0) as u32;
        d.vert = (0..m.pos.len() as u32).map(|v| v + off).collect();
        let mut faces: Vec<u32> = vec![];
        let mut start = vec![0u32];
        let mut parent = vec![];
        let mut seen: Set<E> = Set::default();
        let mapped = m.has_uv();
        let mut fuv: Vec<Vec2> = vec![];
        d.curves = m.curves.iter().map(|c| crate::curve::sample(m, c, 12)).collect();
        if let Some(f) = fine {
            fuv = f.uv;
            for p in m.polys.iter().filter(|p| p.subd && !p.hidden) {
                p.v.iter().for_each(|v| d.vert[*v as usize] = *v);
            }
            d.pos = f.pos;
            faces.extend(f.quads.iter().flatten());
            start.extend((1..=f.quads.len() as u32).map(|i| i * 4));
            parent = f.parent;
            seen.extend(f.lines.iter().map(|l| l.0));
            d.lines = f.lines;
        }
        d.pos.extend(&m.pos);
        for (i, p) in m.polys.iter().enumerate().filter(|(_, p)| !p.hidden && !(p.subd && p.v.len() >= 3)) {
            let k = p.v.len();
            for j in 0..k {
                let e = ek(p.v[j], p.v[(j + 1) % k]);
                if k > 1 && seen.insert(e) {
                    d.lines.push((e, vec![e.0 + off, e.1 + off]));
                }
            }
            if k >= 3 {
                faces.extend(p.v.iter().map(|v| v + off));
                if mapped {
                    fuv.extend(p.uvs().unwrap_or_else(|| vec![Vec2::splat(f32::NAN); k]));
                }
                start.push(faces.len() as u32);
                parent.push(i as u32);
            }
        }
        // Face normals weighted by area, then averaged over neighbours that are flat enough.
        let nf = parent.len();
        let face = |f: usize| &faces[start[f] as usize..start[f + 1] as usize];
        let raw: Vec<Vec3> = (0..nf).map(|f| newell(face(f).iter().map(|v| d.pos[*v as usize]))).collect();
        let unit: Vec<Vec3> = raw.iter().map(|n| n.normalize_or_zero()).collect();
        let mut cs = vec![0u32; d.pos.len() + 1];
        faces.iter().for_each(|v| cs[*v as usize + 1] += 1);
        (1..cs.len()).for_each(|i| cs[i] += cs[i - 1]);
        let mut fill = cs.clone();
        let mut at = vec![0u32; faces.len()];
        for f in 0..nf {
            for v in face(f) {
                at[fill[*v as usize] as usize] = f as u32;
                fill[*v as usize] += 1;
            }
        }
        let cosines: Vec<f32> = angles.iter().map(|a| a.min(180.0).to_radians().cos() - 1e-5).collect();
        let mut pts: Vec<Vec3> = vec![];
        for f in 0..nf {
            let v = face(f);
            let c = cosines.get(m.polys[parent[f] as usize].mat as usize).copied().unwrap_or(0.76);
            let n: Vec<Vec3> = v
                .iter()
                .map(|v| {
                    let l = &at[cs[*v as usize] as usize..cs[*v as usize + 1] as usize];
                    let s: Vec3 = l.iter().filter(|q| unit[**q as usize].dot(unit[f]) >= c).map(|q| raw[*q as usize]).sum();
                    s.try_normalize().unwrap_or(unit[f])
                })
                .collect();
            pts.clear();
            pts.extend(v.iter().map(|v| d.pos[*v as usize]));
            for t in triangulate(&pts) {
                d.tris.push(t.map(|i| v[i]));
                d.nrm.push(t.map(|i| n[i]));
                d.poly.push(parent[f]);
                if mapped {
                    d.uv.push(t.map(|i| fuv[start[f] as usize + i]));
                }
            }
        }
        d
    }
    pub fn bvh(&self) -> &Bvh {
        self.bvh.get_or_init(|| {
            let t: Vec<[Vec3; 3]> = self.tris.iter().map(|t| t.map(|v| self.pos[v as usize])).collect();
            Bvh::build(&t)
        })
    }
    pub fn at(&self, v: u32) -> Vec3 {
        self.pos[self.vert[v as usize] as usize]
    }
}
