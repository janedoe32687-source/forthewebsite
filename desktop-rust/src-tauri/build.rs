fn main() {
    println!("cargo:rerun-if-env-changed=SITE_URL");
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(&["badge", "notify", "open"])),
    )
    .expect("tauri build failed");
}
