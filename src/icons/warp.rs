//! The pictures of the deforming tools: pale blue bodies with a grid, checkered green blocks for
//! everything that turns, gold for the part that is moved.
use super::*;

const GRID: Color32 = hex(0x5a69a6);
const GOLD: Color32 = hex(0xf2bd45);

/// A checkered block; every field is cut finer so that it can be bent smoothly.
fn checked(s: Vec3, fields: usize) -> Solid {
    let mut b = boxy(s, [fields * 5; 3]);
    for i in 0..b.f.len() {
        let c = b.f[i].0.iter().map(|k| b.v[*k]).sum::<Vec3>() / b.f[i].0.len() as f32;
        let k: usize = (0..3).map(|a| ((c[a] / s[a] + 0.5) * fields as f32 - 1e-3).max(0.0) as usize).sum();
        b.f[i].1 = if k % 2 == 0 { T::Green } else { T::Sky };
    }
    b
}
/// A cloth of `n` by `n` fields seen from the front. `f` gives place and height over the picture for 0..1 across and down.
fn cloth(o: &mut Pic, n: usize, f: impl Fn(f32, f32) -> Vec3, tint: impl Fn(usize, usize) -> T) {
    const FINE: usize = 3;
    let k = n * FINE;
    let g = |i: usize, j: usize| f(i as f32 / k as f32, j as f32 / k as f32);
    let lit = |i: usize, j: usize| {
        let (a, b) = (g((i + 1).min(k), j) - g(i.saturating_sub(1), j), g(i, (j + 1).min(k)) - g(i, j.saturating_sub(1)));
        let n = a.cross(b).normalize_or(Vec3::Z);
        // The picture counts downward, light comes from above.
        vec3(n.x, 0.42 - n.y, n.z).normalize_or(Vec3::Z)
    };
    let low = g(k / 2, k);
    o.shadow(low.x + 2.0, low.y - 0.5, 11.0, 2.6);
    for i in 0..k {
        for j in 0..k {
            let t = tint(i / FINE, j / FINE);
            let mut m = egui::Mesh::default();
            for (a, b) in [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)] {
                let p = g(a, b);
                m.colored_vertex(pos((p.x, p.y)), shade(t, lit(a, b)));
            }
            m.add_triangle(0, 1, 2);
            m.add_triangle(0, 2, 3);
            o.s.push(Shape::mesh(m));
        }
    }
    for i in 0..=n {
        let (c, w) = if i == 0 || i == n { (INK, 0.9) } else { (GRID, 0.7) };
        for up in [true, false] {
            let l: Vec<P> = (0..=k).map(|j| if up { g(i * FINE, j) } else { g(j, i * FINE) }).map(|p| (p.x, p.y)).collect();
            o.line(&l, c, w);
        }
    }
}
/// Lines round a body, drawn on the two sides that are seen.
fn belts(o: &mut Pic, s: Vec3, ys: &[f32], c: Color32, f: &dyn Fn(Vec3) -> Vec3) {
    let (x, z) = (s.x / 2.0, s.z / 2.0);
    for y in ys {
        let l: Vec<P> = (0..=16).map(|i| i as f32 / 8.0).map(|t| if t < 1.0 { vec3(-x + t * s.x, *y, z) } else { vec3(x, *y, z - (t - 1.0) * s.z) }).map(|p| at(f(p))).collect();
        o.line(&l, c, 0.8);
    }
}
const HUB: Vec3 = Vec3::new(16.0, 15.5, 0.0);
fn flat(u: f32, v: f32) -> Vec3 {
    vec3(4.5 + 23.0 * u, 4.5 + 22.0 * v, 0.0)
}
/// A gold hill in the middle of a cloth; `f` moves what belongs to it, most in its middle.
fn soft(o: &mut Pic, f: impl Fn(Vec3) -> Vec3) {
    let place = |u: f32, v: f32| {
        let p = flat(u, v);
        let k = (1.0 - p.distance_squared(HUB) / 100.0).max(0.0).powf(0.8);
        p.lerp(f(p), k) + Vec3::Z * k * 5.0
    };
    cloth(o, 6, place, |i, j| if (1..5).contains(&i) && (1..5).contains(&j) { T::Gold } else { T::Sky });
}

/// Draws the picture of this name, if it is one of these, and fills the button with it.
pub fn draw(o: &mut Pic, name: &str) -> bool {
    if !shape(o, name) {
        return false;
    }
    let k = if name == "Flex" { 1.2 } else { 1.18 };
    let to = egui::emath::TSTransform::new(vec2(16.0, 16.0) * (1.0 - k), k);
    o.s.iter_mut().for_each(|s| s.transform(to));
    true
}
fn shape(o: &mut Pic, name: &str) -> bool {
    let sky = |_: usize, _: usize| T::Sky;
    let blue = |s: Solid| s.tint(T::Sky, |_| true);
    match name {
        "Element Move" => {
            let f = |p: Vec3| if p.x > 0.0 && p.y > 0.0 { p + vec3(4.0, 3.0, 0.0) } else { p };
            o.body(blue(cube(15.0)).map(f).at(-1.5, 1.0, 0.0));
            let (a, b) = (at(vec3(10.0, 11.5, 7.5)), at(vec3(10.0, 11.5, -7.5)));
            o.line(&[a, b], GOLD, 2.4);
            o.arrow((12.0, 21.0), (25.0, 27.0), GREEN);
        }
        "Element Push" => {
            let cap = |p: Vec3| if p.y > 0.0 { vec3(p.x * 0.55, p.y, p.z * 0.55) } else { p };
            o.body(blue(boxy(vec3(18.0, 9.0, 18.0), [1; 3])).at(0.0, -7.5, 0.0));
            o.solid(blue(boxy(vec3(18.0, 6.0, 18.0), [1; 3])).tint(T::Gold, |c| c.y > 2.5).map(cap));
            let p = at(vec3(1.0, 3.0, 0.0));
            o.arrow(p, (p.0 + 7.0, 2.0), GREEN);
        }
        "Flex" => {
            let s = vec3(9.0, 26.0, 10.0);
            let f = |p: Vec3| {
                let (t, r) = (((p.y + 5.0) / 18.0).clamp(0.0, 1.0), 11.5);
                let (a, low) = (t * 1.5, (p.y + 5.0).min(0.0));
                vec3(r - (r - p.x) * a.cos() - 7.0, (r - p.x) * a.sin() - 2.0 + low, p.z)
            };
            o.body(blue(boxy(s, [1, 26, 1])).tint(T::Gold, |c| c.y > -4.6).map(f));
            belts(o, s, &[-5.0, -2.0, 1.0, 4.0, 7.0, 10.0], hex(0x9a7420), &f);
        }
        "Soft Drag" => cloth(
            o,
            6,
            |u, v| {
                let x = 2.5 + 21.0 * u + 5.0 * (1.0 - v).powi(2) - 1.5 * v;
                vec3(x, 4.0 + 21.0 * v + 5.0 * (u * PI).sin() * (0.35 + 0.4 * v), 9.0 * (1.0 - (2.0 * v - 1.0).powi(2)))
            },
            sky,
        ),
        "Soft Move" => {
            soft(o, |p| p + vec3(1.0, -5.0, 0.0));
            o.arrow((17.0, 13.0), (17.0, 1.5), GREEN);
        }
        "Shear" => cloth(o, 5, |u, v| vec3(3.0 + 16.0 * u + 10.0 * (1.0 - v), 6.0 + 20.0 * v, 0.0), sky),
        "Smooth" | "Jitter" => {
            let all = name == "Jitter";
            let h = |i: f32, j: f32| vec3((i * 5.3 + j * 2.7).sin(), (i * 3.1 + j * 7.9).cos(), 1.8 * (i * 8.1 + j * 4.3).sin());
            let place = |u: f32, v: f32| {
                // Rough at the upper left (or everywhere), even on the right.
                let k = if all { 1.9 } else { (1.0 - u * 1.9 - v * 0.35).max(0.0) * 4.0 };
                let (i, j) = ((u * 5.0).floor(), (v * 5.0).floor());
                let (s, t) = (u * 5.0 - i, v * 5.0 - j);
                let n = h(i, j).lerp(h(i + 1.0, j), s).lerp(h(i, j + 1.0).lerp(h(i + 1.0, j + 1.0), s), t);
                let side = if all { 0.0 } else { (v * PI).sin() * (u - 0.4) * 5.0 };
                vec3(4.0 + 22.0 * u + side, 5.5 + 20.0 * v + (u * PI).sin() * v * 3.0, 7.0 * (u * PI).sin()) + n * k
            };
            cloth(o, 5, place, sky);
        }
        "Soft Selection Move" => soft(o, |p| p + vec3(2.5, -2.0, 0.0)),
        "Soft Selection Rotate" => soft(o, |p| {
            let (d, a) = (p - HUB, 0.9f32);
            HUB + vec3(d.x * a.cos() - d.y * a.sin(), d.x * a.sin() + d.y * a.cos(), 0.0)
        }),
        "Soft Selection Scale" => soft(o, |p| HUB + (p - HUB) * 1.55),
        "Soft Selection Transform" => {
            soft(o, |p| p + vec3(1.5, -1.5, 0.0));
            o.arrow((16.0, 15.5), (16.0, 3.5), LIME);
            o.arrow((16.0, 15.5), (28.0, 15.5), RED);
        }
        "Twist" => o.body(checked(vec3(15.0, 18.0, 15.0), 3).map(|p| turn(p, p.y * 0.045 - 0.2))),
        "Bend" => o.body(checked(vec3(13.0, 23.0, 15.0), 3).map(|p| {
            let (a, r) = ((p.y + 11.5) * 0.055, 15.0);
            vec3(r - (r - p.x) * a.cos() - 6.5, (r - p.x) * a.sin() - 9.5, p.z)
        })),
        // Turned round the upright line, most in the middle.
        "Vortex" => o.body(checked(vec3(18.0, 13.0, 18.0), 3).map(|p| turn(p, (1.0 - p.x.hypot(p.z) / 13.0).max(0.0) * 1.3))),
        // Turned round a middle, less the further away.
        "Swirl" => o.body(checked(Vec3::splat(17.0), 3).map(|p| {
            let a = (1.0 - p.x.hypot(p.y) / 12.0).max(0.0) * 1.3;
            vec3(p.x * a.cos() - p.y * a.sin(), p.x * a.sin() + p.y * a.cos(), p.z)
        })),
        "Push" => {
            let l = [(0.0, -10.0), (5.5, -10.0), (7.0, -6.5), (12.0, -2.5), (12.0, 2.5), (9.0, 7.5), (0.0, 7.5)];
            o.body(blue(lathe(&l, 14)).lined());
        }
        "Sculpt" => {
            let place = |u: f32, v: f32| {
                let p = flat(u, v);
                let k = (-p.distance_squared(HUB) / 45.0).exp();
                p + (p - HUB) * k * 0.55 + Vec3::Z * k * 9.0
            };
            cloth(o, 7, place, sky);
            o.arc((16.0, 15.5), (11.5, 11.5), 0.0, TAU, GREEN, 2.4);
        }
        "Taper" => cloth(o, 6, |u, v| vec3(16.0 + (u - 0.5) * (9.0 + 14.0 * v), 5.0 + 21.0 * v, 0.0), sky),
        "Bulge" => {
            let place = |u: f32, v: f32| {
                let p = flat(u, v);
                let k = (1.0 - p.distance_squared(HUB) / 105.0).max(0.0);
                p + (p - HUB) * k * 0.8 + Vec3::Z * k.sqrt() * 8.0
            };
            cloth(o, 6, place, sky);
        }
        "Flare" => cloth(o, 6, |u, v| vec3(16.0 + (u - 0.5) * (9.0 + 16.0 * (1.0 - v).powi(3)), 5.0 + 21.0 * v, 6.0 * (u * PI).sin()), sky),
        "Quick Align" => {
            o.body(blue(cube(14.0)).at(-3.0, 1.5, 0.0));
            o.arrow((30.0, 24.0), (17.0, 24.0), GREEN);
        }
        "Radial Align" => {
            // The square ring half way out is rounded.
            let place = |u: f32, v: f32| {
                let d = flat(u, v) - HUB;
                let q = d.x.abs().max(d.y.abs()) / 11.5;
                let k = (1.0 - (q - 0.55).abs() * 2.6).max(0.0);
                HUB + d.lerp(d.normalize_or_zero() * q * 13.5, k)
            };
            cloth(o, 4, place, sky);
            o.arc((16.0, 15.5), (7.6, 7.6), 0.0, TAU, RED, 1.8);
        }
        "Linear Align" => {
            // The lines beside the middle one are still bent.
            let place = |u: f32, v: f32| {
                let side = (1.0 - (u - 0.5).abs() * 4.0).abs();
                flat(u, v) + Vec3::X * (1.0 - (v * 4.0 - 2.0).abs()) * 2.2 * (1.0 - side)
            };
            cloth(o, 4, place, sky);
            o.line(&[(16.0, 4.0), (16.0, 27.0)], RED, 1.8);
        }
        _ => return false,
    }
    true
}
