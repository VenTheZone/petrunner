fn main() {
    println!("cargo:rerun-if-env-changed=SHERPA_ONNX_LIB_DIR");
    assert!(
        std::env::var_os("SHERPA_ONNX_LIB_DIR").is_some() || std::env::var_os("DOCS_RS").is_some(),
        "SHERPA_ONNX_LIB_DIR is not set, so the sherpa-onnx library would be downloaded and linked unchecked: fetch it as voice/get-lib.sh does and name it there"
    );
}
