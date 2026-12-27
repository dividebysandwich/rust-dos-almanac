#![recursion_limit = "256"]
//! Rust-DOS Almanac: game compatibility reports and recommended settings
//! for the Rust-DOS emulator, as a web UI and a JSON API.

pub mod app;
pub mod gamepad;
pub mod model;
pub mod settings_schema;
pub mod speed_range;
pub mod touch;
#[cfg(feature = "ssr")]
pub mod server;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(app::App);
}
