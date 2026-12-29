fn main() {
    println!("cargo:rerun-if-env-changed=SHERPA_ONNX_LIB_DIR");
    assert!(
        std::env::var_os("SHERPA_ONNX_LIB_DIR").is_some() || std::env::var_os("DOCS_RS").is_some(),
        "SHERPA_ONNX_LIB_DIR is not set, so the sherpa-onnx library would be downloaded and linked unchecked: fetch it as voice/get-lib.sh does and name it there"
    );
    let var = |name| std::env::var(name).unwrap_or_default();
    assert!(
        var("CARGO_CFG_TARGET_ENV") != "msvc" || var("CARGO_CFG_TARGET_FEATURE").split(',').any(|f| f == "crt-static"),
        "on Windows nr-voice is built with RUSTFLAGS=\"-C target-feature=+crt-static\""
    );
}
