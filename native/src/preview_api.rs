//! Only the editor loads this library. The resident never loads WPF or this DLL.
#![allow(dead_code)]
mod art;
mod chase;
mod control;
mod glb;
mod leisure;
mod media;
mod model;
mod motion;
mod play;
mod reading;
mod rig;
mod surface;
mod volume;
mod scene {
    include!("scene.rs");
    mod studio;
}
