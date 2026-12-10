fn main() {
    println!("cargo:rerun-if-env-changed=EXACT_GAME_SHADERS");
    let source = std::env::var_os("EXACT_GAME_SHADERS").expect("build through the Exact game bake");
    let source = std::path::PathBuf::from(source);
    println!("cargo:rerun-if-changed={}", source.display());
    let generated = exact_gpu_reflect::generate(&source).unwrap_or_else(|error| panic!("{error}"));
    let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(output.join("shaders.rs"), generated.rust).unwrap();
}
