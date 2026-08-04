fn main() {
    println!("cargo:rerun-if-env-changed=DEBRIX_SIGNING_MODE");
    println!("cargo:rerun-if-env-changed=DEBRIX_POSTHOG_PROJECT_TOKEN");
    println!("cargo:rerun-if-env-changed=DEBRIX_SENTRY_DSN");
    tauri_build::build()
}
