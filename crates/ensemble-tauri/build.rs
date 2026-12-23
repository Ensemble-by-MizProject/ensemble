fn main() {
    println!("cargo:rerun-if-env-changed=ENSEMBLE_APP_VERSION");
    tauri_build::build();
}
