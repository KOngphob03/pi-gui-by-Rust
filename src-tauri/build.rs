fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&[
        "bootstrap",
        "choose_engine",
        "set_preferences",
        "open_workspace",
        "update_recent",
        "snapshot",
        "action",
        "attach_image",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("could not build Pi Workspace");
}
