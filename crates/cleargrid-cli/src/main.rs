#![forbid(unsafe_code)]

fn main() {
    println!("{{\"status\":\"ok\",\"engine\":\"cleargrid\",\"version\":\"{}\"}}", env!("CARGO_PKG_VERSION"));
}
