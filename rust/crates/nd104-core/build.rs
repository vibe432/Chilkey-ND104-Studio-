// Bundle every pet picture (assets/pet/*.png) and fish-tank picture (assets/tank/*.png) into the program as lookup tables.
fn bundle(folder: &str, table: &str, file: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(folder);
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<String> = std::fs::read_dir(&dir).map(|r| r.flatten()
        .map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".png")).collect()).unwrap_or_default();
    names.sort();
    let mut out = format!("pub static {table}: &[(&str, &[u8])] = &[\n");
    for n in names {
        out += &format!("    ({:?}, include_bytes!({:?})),\n", n.trim_end_matches(".png"), dir.join(&n).display().to_string());
    }
    out += "];\n";
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join(file), out).unwrap();
}

fn main() {
    bundle("assets/pet", "PET_ASSETS", "pet_assets.rs");
    bundle("assets/tank", "TANK_ASSETS", "tank_assets.rs");
}
