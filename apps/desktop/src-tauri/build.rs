fn main() {
    println!("cargo:rerun-if-env-changed=DEBRIX_SIGNING_MODE");
    tauri_build::build()
}
