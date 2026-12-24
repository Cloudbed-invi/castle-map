//! SunFire Castle Map editor.
//!
//! `grid`, `borders`, `state`, `history` and `view` are plain Rust with unit
//! tests (`cargo test`). `app` and `export` are the browser layer and are only
//! compiled for WebAssembly.

pub mod borders;
pub mod grid;
pub mod history;
pub mod schedule;
pub mod state;
pub mod view;

#[cfg(target_arch = "wasm32")]
pub mod app;
#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod export;
