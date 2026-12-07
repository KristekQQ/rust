use std::path::PathBuf;

fn main() {
    let vision = std::env::var_os("CANON_VISION_DIR").map(PathBuf::from).unwrap_or_else(|| {
        let package = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
        package.ancestors().nth(6).unwrap().join("output/canon-preview/filter")
    });
    println!("cargo:rustc-link-search=native={}", vision.display());
    println!("cargo:rustc-link-lib=dylib=canonvision");
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", vision.display());
    println!("cargo:rerun-if-env-changed=CANON_VISION_DIR");
}
