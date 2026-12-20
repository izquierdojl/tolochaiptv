//! Compiles the Slint UI with bundled translations (research.md R-11).

fn main() {
    println!("cargo::rerun-if-changed=i18n");
    let config = slint_build::CompilerConfiguration::new()
        .embed_resources(slint_build::EmbedResourcesKind::EmbedFiles)
        .with_bundled_translations(concat!(env!("CARGO_MANIFEST_DIR"), "/i18n"));
    if let Err(err) = slint_build::compile_with_config("ui/app.slint", config) {
        println!("cargo::error=Slint compilation failed: {err}");
    }
}
