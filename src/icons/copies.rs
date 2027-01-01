//! The pictures of the copying tools: the original in pale blue, its copies in violet, new surface in green.
//! Members of a family share one picture and carry a small mark for what they make.
use super::*;

/// The place in space that lands on this spot of the picture.
fn spot(x: f32, y: f32) -> Vec3 {
    let d = (x - 16.0) / YAW.cos();
    vec3(d, (16.0 - y) / TILT.cos() + d * YAW.sin() * TILT.tan(), 0.0)
}
/// A block with its middle on a spot of the picture, turned by `a` and leaning by `b`.
fn block(o: &mut Pic, (x, y): P, s: Vec3, a: f32, b: f32, t: T) {
    let q = spot(x, y);
    o.solid(boxy(s, [1; 3]).tint(t, |_| true).map(|p| turn(vec3(p.x * b.cos() - p.y * b.sin(), p.x * b.sin() + p.y * b.cos(), p.z), a) + q));
}
fn dice(o: &mut Pic, p: P, s: f32, a: f32, t: T) {
    block(o, p, Vec3::splat(s), a, 0.0, t);
}
/// Which picture a tool shares, and the mark on it: 0 none, 1 instances, 2 replicator, 3 moves what is there.
fn family(name: &str) -> Option<(&str, u8)> {
    Some(match name {
        "Instance Clone" => ("Clone", 1),
        "Replica Clone" => ("Clone", 2),
        "Instance Scatter" => ("Scatter Clone", 1),
        "Replica Scatter" => ("Scatter Clone", 2),
        "Transform Scatter" => ("Scatter Clone", 3),
        "Instance Array" => ("Array", 1),
        "Replica Array" => ("Array", 2),
        "Transform Array" => ("Array", 3),
        "Instance Radial Array" => ("Radial Array", 1),
        "Replica Radial Array" => ("Radial Array", 2),
        "Transform Radial Array" => ("Radial Array", 3),
        "Instance Mirror" => ("Mirror", 1),
        "Replica Mirror" => ("Mirror", 2),
        "Mesh Paint Instance" => ("Mesh Paint", 1),
        "Mesh Paint Replica" => ("Mesh Paint", 2),
        "Curve Instance" => ("Curve Clone", 1),
        "Curve Replica" => ("Curve Clone", 2),
        "Curve Transform" => ("Curve Clone", 3),
        "Bezier Instance" => ("Bezier Clone", 1),
        "Bezier Replica" => ("Bezier Clone", 2),
        "Bezier Transform" => ("Bezier Clone", 3),
        "B-Spline Instance" => ("B-Spline Clone", 1),
        "B-Spline Replica" => ("B-Spline Clone", 2),
        "B-Spline Transform" => ("B-Spline Clone", 3),
        "Pen Instance" => ("Pen Clone", 1),
        "Pen Replicate" => ("Pen Clone", 2),
        "Transform Pen" => ("Pen Clone", 3),
        "Clone" | "Curve Clone" | "Bezier Clone" | "B-Spline Clone" | "Pen Clone" | "Scatter Clone" | "Array" | "Radial Array" | "Mirror" | "Symmetrize" | "Mesh Paint" | "Tack Tool" | "Paste Tool" | "Duplicate"
        | "Duplicate Hierarchy" | "Radial Sweep" | "Bridge" | "Curve Extrude" => (name, 0),
        _ => return None,
    })
}
pub fn draw(o: &mut Pic, name: &str) -> bool {
    let Some((base, mark)) = family(name) else { return false };
    shape(o, base);
    if mark > 0 {
        o.disc((25.0, 25.5), 6.6, hex(0x2c2f33));
    }
    match mark {
        1 => {
            // Two links of a chain.
            o.arc((22.9, 26.4), (2.7, 1.9), 0.0, TAU, WHITE, 1.4);
            o.arc((27.1, 24.6), (2.7, 1.9), 0.0, TAU, WHITE, 1.4);
        }
        2 => (0..9).for_each(|i| o.disc((21.6 + (i % 3) as f32 * 3.4, 22.1 + (i / 3) as f32 * 3.4), 1.15, WHITE)),
        3 => o.arrow((20.6, 28.6), (29.4, 22.4), GREEN),
        _ => {}
    }
    true
}
fn shape(o: &mut Pic, name: &str) {
    match name {
        "Radial Sweep" => {
            // A horn swept from a wide mouth on the left to its pale end.
            let mut b = Solid::default();
            let (n, k) = (18, 12);
            let q = |i: usize, j: usize| {
                let (t, a) = (i as f32 / n as f32, j as f32 / k as f32 * TAU);
                let w = PI * 1.12 * (1.0 - t) - 0.12;
                let r = 4.4 + 1.6 * (1.0 - t);
                let m = 8.2 + r * a.cos();
                vec3(m * w.cos() * 1.05, m * w.sin() - 2.0, r * a.sin())
            };
            for i in 0..n {
                for j in 0..k {
                    b.face(&[q(i, j), q(i, j + 1), q(i + 1, j + 1), q(i + 1, j)], T::Green);
                }
            }
            b.face(&(0..k).rev().map(|j| q(0, j)).collect::<Vec<_>>(), T::Green);
            b.face(&(0..k).map(|j| q(n, j)).collect::<Vec<_>>(), T::Sky);
            // The outside has to face outward whichever way the ring was walked.
            let c = b.f[0].0.iter().map(|i| b.v[*i]).sum::<Vec3>() / b.f[0].0.len() as f32;
            let w = PI * 1.12 * (1.0 - 0.5 / n as f32) - 0.12;
            let hub = vec3(8.2 * w.cos() * 1.05, 8.2 * w.sin() - 2.0, 0.0);
            if crate::mesh::newell(b.f[0].0.iter().map(|i| b.v[*i])).dot(c - hub) < 0.0 {
                b.f.iter_mut().for_each(|f| f.0.reverse());
            }
            // Leaning back, so that the pale end looks at us.
            let (c, n) = (0.95f32.cos(), 0.95f32.sin());
            o.body(b.map(|p| turn(vec3(p.x, p.y * c + p.z * n, p.z * c - p.y * n), 0.3) * 1.12 + Vec3::Y * 1.5));
            o.line(&[(10.0, 19.5), (25.0, 6.0)], PINK, 1.1);
        }
        "Bridge" => {
            let (a, z) = (8.4, 10.0);
            let from = o.s.len();
            // A quarter bend from the left box down to the right one.
            let n = 5;
            let mut b = Solid::default();
            let q = |i: usize, r: f32, z: f32| {
                let w = PI / 2.0 * (1.0 - i as f32 / n as f32);
                vec3(r * w.cos() - 2.6, r * w.sin() - 3.2, z)
            };
            let (r0, r1, z0, z1) = (3.4, 3.4 + a, -z / 2.0, z / 2.0);
            for i in 0..n {
                for k in 0..2 {
                    let (za, zb) = (z0 + (z1 - z0) * k as f32 / 2.0, z0 + (z1 - z0) * (k + 1) as f32 / 2.0);
                    b.face(&[q(i, r1, za), q(i, r1, zb), q(i + 1, r1, zb), q(i + 1, r1, za)], T::Green);
                    let (ra, rb) = (r0 + (r1 - r0) * k as f32 / 2.0, r0 + (r1 - r0) * (k + 1) as f32 / 2.0);
                    b.face(&[q(i, ra, z1), q(i + 1, ra, z1), q(i + 1, rb, z1), q(i, rb, z1)], T::Green);
                }
            }
            let end = |s: Vec3, x: f32, y: f32| boxy(s, [1; 3]).tint(T::Sky, |_| true).at(x, y, 0.0);
            o.body(end(vec3(6.0, a, z), -5.6, r0 + a / 2.0 - 3.2));
            o.body(end(vec3(a, 6.4, z), r0 + a / 2.0 - 2.6, -6.4));
            o.solid(b.lined());
            let to = egui::emath::TSTransform::new(vec2(16.0, 16.5) * (1.0 - 1.38), 1.38);
            o.s[from..].iter_mut().for_each(|s| s.transform(to));
        }
        "Curve Extrude" => {
            let l = smooth(&[(2.5, 14.0), (8.5, 6.0), (15.0, 9.0), (25.5, 28.0)]);
            let far: Vec<P> = l.iter().enumerate().map(|(i, p)| (p.0 + 6.4 - 1.6 * (1.0 - i as f32 / l.len() as f32), p.1 - 4.4 - 3.0 * (i as f32 / l.len() as f32))).collect();
            o.shadow(16.0, 25.0, 9.0, 3.0);
            o.strip(&l, &far, GREEN);
            o.line(&far, INK, 0.8);
            o.line(&[l[0], far[0]], INK, 0.8);
            o.line(&[*l.last().unwrap(), *far.last().unwrap()], INK, 0.8);
            o.line(&l, WHITE, 1.3);
        }
        "Clone" => {
            o.shadow(17.0, 24.0, 11.0, 3.5);
            dice(o, (25.6, 7.6), 9.0, 0.0, T::Violet);
            dice(o, (20.0, 11.6), 11.0, 0.0, T::Violet);
            dice(o, (10.6, 20.0), 13.6, 0.0, T::Sky);
        }
        "Curve Clone" | "Bezier Clone" | "B-Spline Clone" | "Pen Clone" => {
            let p = [(6.0, 15.0), (15.5, 6.0), (27.0, 23.5)];
            o.shadow(17.0, 20.0, 8.0, 3.0);
            let l = match name {
                "Pen Clone" | "Curve Clone" => p.to_vec(),
                "Bezier Clone" => smooth(&[p[0], (9.5, 6.8), p[1], (23.5, 9.0), p[2]]),
                _ => smooth(&[p[0], (13.0, 9.0), (20.0, 10.5), p[2]]),
            };
            if name == "Curve Clone" {
                o.soft(&l, GREEN, 1.5);
            } else {
                o.line(&l, GREEN, 1.5);
            }
            dice(o, p[0], 7.6, 0.0, T::Violet);
            dice(o, p[1], 8.6, 0.0, T::Violet);
            dice(o, p[2], 8.4, 0.0, T::Violet);
            dice(o, (10.8, 25.2), 9.0, 0.25, T::Sky);
            match name {
                "Bezier Clone" => {
                    o.line(&[(8.0, 2.6), (23.5, 2.6)], WHITE, 1.0);
                    [(8.0, 2.6), (23.5, 2.6)].into_iter().for_each(|p| o.disc(p, 1.5, WHITE));
                }
                "B-Spline Clone" => {
                    o.dash(p[0], (15.5, 1.8), WHITE);
                    o.dash((15.5, 1.8), p[2], WHITE);
                }
                "Pen Clone" => p.into_iter().for_each(|p| o.dot(p, WHITE)),
                _ => {}
            }
        }
        "Scatter Clone" => {
            o.shadow(12.0, 26.0, 8.0, 2.6);
            o.shadow(23.0, 28.5, 8.0, 2.4);
            block(o, (17.5, 8.8), vec3(6.6, 14.0, 6.6), 0.2, 0.5, T::Violet);
            block(o, (9.0, 22.0), vec3(7.5, 3.6, 5.0), 0.0, 0.1, T::Violet);
            block(o, (8.4, 14.5), Vec3::splat(7.4), 0.3, 0.12, T::Sky);
            block(o, (22.4, 22.0), Vec3::splat(11.6), 0.3, -0.12, T::Violet);
        }
        "Array" => {
            o.shadow(18.0, 27.0, 12.0, 3.0);
            // Back to front, so that the near ones cover the far ones.
            for (z, y, x) in (0..8).map(|i| (i / 4, i / 2 % 2, i % 2)) {
                let own = z == 1 && y == 0 && x == 1;
                o.solid(cube(10.0).at(x as f32 * 10.8 - 5.4, y as f32 * 10.8 - 5.4, z as f32 * 10.8 - 5.4).tint(if own { T::Sky } else { T::Violet }, |_| true));
            }
        }
        "Radial Array" => {
            o.shadow(17.0, 25.0, 11.0, 4.0);
            let mut l: Vec<(P, bool)> = (0..6).map(|i| (i as f32 + 0.75) * TAU / 6.0).map(|a| (16.0 + 10.6 * a.cos(), 16.0 + 10.0 * a.sin())).enumerate().map(|(i, p)| (p, i == 0)).collect();
            l.sort_by(|a, b| a.0.1.total_cmp(&b.0.1));
            for (i, (p, own)) in l.into_iter().enumerate() {
                block(o, p, Vec3::splat(8.3), i as f32 * 0.25, 0.22 - i as f32 * 0.1, if own { T::Sky } else { T::Violet });
            }
        }
        "Mirror" => {
            // Two rings with a pane of glass between them.
            let ring = |t: T, x: f32, y: f32, a: f32| {
                let (n, k, mut b) = (22, 10, Solid::default());
                let q = |i: usize, j: usize| {
                    let (u, v) = (i as f32 / n as f32 * TAU, j as f32 / k as f32 * TAU);
                    let r = 5.6 + 2.5 * v.cos();
                    vec3(r * u.cos(), r * u.sin(), 2.5 * v.sin())
                };
                for i in 0..n {
                    for j in 0..k {
                        b.face(&[q(i, j), q(i + 1, j), q(i + 1, j + 1), q(i, j + 1)], t);
                    }
                }
                b.map(|p| turn(p, a) + spot(x, y))
            };
            o.shadow(25.5, 22.5, 5.5, 3.0);
            o.solid(ring(T::Green, 8.6, 13.5, 0.2));
            o.s.push(Shape::convex_polygon([(12.4, 11.0), (20.6, 2.0), (20.6, 20.5), (12.4, 30.0)].map(pos).to_vec(), Color32::from_rgba_unmultiplied(0x86, 0x9c, 0xe8, 150), Stroke::new(0.7, hex(0x5a64b0))));
            o.solid(ring(T::Sky, 25.6, 15.2, 1.5));
        }
        "Symmetrize" => {
            let l: Vec<P> = (0..=6).map(|i| (i as f32 / 6.0 - 0.5) * PI).map(|a| (13.4 * a.cos(), 13.4 * a.sin())).collect();
            // The seam runs straight down the picture.
            o.body(lathe(&l, 12).tint(T::Sky, |_| true).tint(T::Green, |c| c.x * YAW.cos() - c.z * YAW.sin() < 0.0).lined());
        }
        "Mesh Paint" => {
            o.shadow(17.0, 22.0, 11.0, 3.4);
            o.solid(can(9.2, 17.5).tint(T::Sky, |_| true).at(-1.0, 3.6, 0.0));
            dice(o, (6.0, 10.5), 7.8, 0.1, T::Green);
            dice(o, (24.0, 7.6), 7.4, 0.5, T::Green);
            dice(o, (15.5, 18.2), 7.6, 0.3, T::Green);
            o.line(&[(30.5, 10.0), (18.5, 21.5)], INK, 2.6);
            o.line(&[(29.6, 10.2), (20.0, 19.4)], hex(0x59626b), 0.8);
            o.line(&[(18.5, 21.5), (12.5, 26.5)], hex(0xc4d2de), 2.4);
            o.line(&[(12.5, 26.5), (6.6, 29.6)], WHITE, 1.6);
        }
        "Tack Tool" => {
            o.shadow(17.0, 28.0, 9.0, 2.6);
            o.solid(can(8.8, 18.0).tint(T::Sky, |_| true).at(-3.6, 4.8, 0.0));
            o.solid(cone(5.4, 11.5).tint(T::Sky, |_| true).map(|p| p + spot(16.4, 25.6)));
            o.swing((18.5, 17.5), (7.6, 9.0), 1.15, -1.25, GREEN);
        }
        "Paste Tool" => {
            o.shadow(18.0, 27.0, 11.0, 3.2);
            block(o, (21.0, 9.0), Vec3::splat(11.5), 0.4, 0.35, T::Green);
            dice(o, (6.8, 8.4), 8.0, 0.3, T::Sky);
            dice(o, (25.2, 15.0), 8.2, 0.4, T::Green);
            dice(o, (10.8, 21.6), 13.2, 0.15, T::Green);
        }
        "Duplicate" => {
            o.shadow(18.0, 26.5, 11.0, 3.4);
            dice(o, (22.2, 9.6), 11.6, 0.0, T::Sky);
            dice(o, (12.4, 19.4), 16.0, 0.0, T::Violet);
        }
        "Duplicate Hierarchy" => {
            o.shadow(18.0, 28.0, 11.0, 3.0);
            dice(o, (21.0, 6.4), 9.4, 0.0, T::Sky);
            dice(o, (26.0, 16.6), 9.0, 0.0, T::Sky);
            dice(o, (7.4, 20.0), 10.6, 0.0, T::Violet);
            dice(o, (14.4, 11.4), 12.0, 0.0, T::Violet);
            dice(o, (20.0, 23.6), 11.8, 0.0, T::Violet);
        }
        _ => {}
    }
}
