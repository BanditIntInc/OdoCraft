#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! A polygon and subdivision surface modeler.
/// Tests may only use so much memory.
#[cfg(test)]
#[global_allocator]
static MEMORY: cap::Capped = cap::Capped;

mod align;
mod anim;
mod app;
mod bvh;
#[cfg(test)]
mod cap;
mod cmds;
mod curve;
mod deform;
mod dup;
mod desk;
mod cut;
mod deck;
mod disp;
mod extra;
mod flat;
mod forms;
mod gl;
mod comb;
mod grains;
mod hair;
mod sand;
mod wool;
mod icons;
mod io;
mod kitdo;
mod kits;
mod lay;
mod lxo;
mod menu;
mod mesh;
mod more;
mod ops;
mod paint;
mod pick;
#[cfg(test)]
mod play;
mod prims;
mod props;
mod render;
mod rows;
mod scene;
mod script;
mod sdf;
mod sel;
mod select;
mod shade;
mod shelf;
mod subdiv;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests2;
#[cfg(test)]
mod tests3;
#[cfg(test)]
mod tests4;
#[cfg(test)]
mod tests5;
#[cfg(test)]
mod tests6;
#[cfg(test)]
mod tests7;
#[cfg(test)]
mod tests8;
#[cfg(test)]
mod tests9;
#[cfg(test)]
mod tests10;
#[cfg(test)]
mod tests11;
mod tools;
mod tree;
mod ui;
mod uv;
mod view;
mod viewport;
mod way;

use eframe::egui;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

/// 0 waiting, 1 picture written, 2 failed
static SHOT: AtomicU8 = AtomicU8::new(0);
const SHOT_FRAMES: u32 = 120;

impl eframe::App for app::App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        if !ctx.egui_wants_keyboard_input() && self.ask.is_none() && self.how.ask.is_none() {
            self.keys(input);
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.frame(ui);
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty && !self.quit && self.shot.is_none() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.ask = Some(app::Cmd::Quit);
        }
        if self.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if let Some(p) = self.shot.clone() {
            self.frames += 1;
            if self.frames == SHOT_FRAMES {
                ctx.request_screenshot(move |img| {
                    let px: Vec<u8> = img.pixels().iter().flat_map(|c| [c.r(), c.g(), c.b(), 255]).collect();
                    let ok = render::save_png(&p, img.resolution()[0], img.resolution()[1], &px).is_ok();
                    SHOT.store(if ok { 1 } else { 2 }, Relaxed);
                });
            }
            if SHOT.load(Relaxed) > 0 || self.frames > SHOT_FRAMES * 8 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            // Keeps drawing although the window has no focus.
            ctx.request_repaint();
        }
    }
}

/// The program's own logo.
pub const LOGO: &[u8] = include_bytes!("../assets/logo.png");

fn main() -> eframe::Result {
    let mut args = std::env::args_os().skip(1);
    let (mut shot, mut open, mut demo) = (None, None, None);
    let mut size = [1600.0f32, 900.0];
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--screenshot") => shot = args.next().map(PathBuf::from),
            // The size of the picture, like 1912x1017.
            Some("--size") => {
                if let Some((w, h)) = args.next().and_then(|d| d.into_string().ok()).and_then(|d| d.split_once('x').map(|(w, h)| (w.parse(), h.parse())))
                    && let (Ok(w), Ok(h)) = (w, h)
                {
                    size = [w, h].map(|v: f32| v.clamp(320.0, 7680.0));
                }
            }
            Some("--demo") => demo = args.next().and_then(|d| d.into_string().ok()),
            _ => open = Some(PathBuf::from(a)),
        }
    }
    let mut v = egui::ViewportBuilder::default().with_title("OdoCraft").with_inner_size(size).with_min_inner_size([900.0, 560.0]).with_drag_and_drop(true);
    if let Ok(i) = eframe::icon_data::from_png_bytes(LOGO) {
        v = v.with_icon(i);
    }
    if shot.is_some() {
        v = v.with_active(false);
        #[cfg(windows)]
        {
            v = v.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    } else {
        v = v.with_maximized(true);
    }
    #[allow(unused_mut)]
    let mut opt = eframe::NativeOptions { viewport: v, depth_buffer: 24, multisampling: 4, renderer: eframe::Renderer::Glow, ..Default::default() };
    #[cfg(target_os = "macos")]
    if shot.is_some() {
        opt.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    let wanted = shot.is_some();
    let r = eframe::run_native(
        "OdoCraft",
        opt,
        Box::new(move |cc| {
            ui::theme(&cc.egui_ctx);
            let gpu = match cc.gl.as_ref().map(|g| gl::Gpu::new(g)) {
                Some(Ok(g)) => Some(g),
                Some(Err(e)) => return Err(format!("The graphics driver refused the 3D view: {e}").into()),
                None => None,
            };
            let mut a = app::App::new(cc.egui_ctx.clone(), gpu);
            a.shot = shot;
            if let Some(p) = open {
                a.open_path(p, false);
            }
            if let Some(d) = demo {
                a.demo(&d);
            }
            Ok(Box::new(a))
        }),
    );
    if wanted && SHOT.load(Relaxed) != 1 {
        eprintln!("No picture could be written");
        std::process::exit(1);
    }
    r
}
