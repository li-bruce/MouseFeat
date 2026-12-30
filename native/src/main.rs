#![windows_subsystem = "windows"]
mod art;
mod chase;
mod control;
mod desktop;
mod glb;
mod leisure;
mod media;
mod model;
mod motion;
mod play;
mod reading;
mod rig;
#[cfg(not(test))]
mod scene;
// Match preview_api.rs for tests only. Exercise the Studio renderer and
// its transition model without linking the preview ABI into the resident.
#[cfg(test)]
mod scene {
    include!("scene.rs");
    mod studio;
}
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
