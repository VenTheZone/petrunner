use std::env;

fn main() {
    println!("cargo::rerun-if-changed=../icon/petrunner.rc");
    if env::var("CARGO_CFG_WINDOWS").is_ok() { embed_resource::compile("../icon/petrunner.rc", embed_resource::NONE).manifest_required().expect("her icon"); }
}
