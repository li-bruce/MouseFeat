#![windows_subsystem = "windows"]
mod art;
mod chase;
mod control;
mod desktop;
mod glb;
// Exercise the editor-only transition model with the resident's Rust tests.
#[cfg(test)]
#[path = "scene/handoff.rs"]
mod handoff;
mod leisure;
mod media;
mod model;
mod motion;
mod play;
mod reading;
mod rig;
mod scene;
mod surface;
mod volume;

fn main() {
    let tray = std::env::args_os().any(|a| a == "--tray");
    let probe =
        std::env::args_os().any(|a| a == "--probe") && std::env::var_os("MOUSEFEAT_DATA").is_some();
    if let Err(err) = desktop::run(tray, probe) {
        if !probe {
            desktop::warn(&err)
        }
        std::process::exit(1)
    }
}
