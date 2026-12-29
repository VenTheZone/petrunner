use std::{env, fmt::Write, fs, path::Path};

fn main() {
    let art = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR")).join("netrunner/art").canonicalize().expect("the folder art of Netrunner");
    let mut names: Vec<String> = ["parts", "parts/chibi", "whale", "whale/chibi", "."].iter().flat_map(|folder| {
        println!("cargo::rerun-if-changed={}", art.join(folder).display());
        fs::read_dir(art.join(folder)).expect("her pictures").filter_map(move |f| {
            let name = f.ok()?.file_name().into_string().ok()?;
            (name.ends_with(".webp") || name.ends_with(".json")).then(|| if *folder == "." { name } else { format!("{folder}/{name}") })
        })
    }).collect();
    names.sort();
    let mut code = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for n in names { writeln!(code, "({n:?}, include_bytes!({:?})),", art.join(&n)).expect("a string"); }
    fs::write(Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).join("her.rs"), code + "];").expect("her.rs");
}
