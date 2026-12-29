use std::{env, fmt::Write, fs, path::Path};

fn main() {
    println!("cargo::rerun-if-changed=icon/petrunner.rc");
    if env::var("CARGO_CFG_WINDOWS").is_ok() { embed_resource::compile("icon/petrunner.rc", embed_resource::NONE).manifest_required().expect("her icon"); }
    let art = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR")).join("netrunner/art");
    let mut names: Vec<String> = ["parts", "parts/chibi", "whale", "whale/chibi", "."].iter().flat_map(|folder| {
        println!("cargo::rerun-if-changed={}", art.join(folder).display());
        fs::read_dir(art.join(folder)).expect("the folder art of Netrunner").filter_map(move |f| {
            let name = f.ok()?.file_name().into_string().ok()?;
            (name.ends_with(".webp") || name.ends_with(".json")).then(|| if *folder == "." { name } else { format!("{folder}/{name}") })
        })
    }).collect();
    names.sort();
    let mut code = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for n in names { writeln!(code, "({n:?}, include_bytes!({:?})),", art.join(&n)).expect("a string"); }
    fs::write(Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).join("her.rs"), code + "];").expect("her.rs");
}
