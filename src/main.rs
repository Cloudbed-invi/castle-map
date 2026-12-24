#[cfg(target_arch = "wasm32")]
fn main() {
    castle_map::app::start();
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("castle-map is a browser app: run `trunk serve` and open http://localhost:8080/castle-map/");
}
