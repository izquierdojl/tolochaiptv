//! Compiles the Slint UI with bundled translations (research.md R-11).

fn main() {
    println!("cargo::rerun-if-changed=i18n");
    // The element lookup of tests/form_scroll.rs needs debug info; release builds do without it.
    let debug = std::env::var("PROFILE").is_ok_and(|profile| profile == "debug");
    let config = slint_build::CompilerConfiguration::new()
        .with_debug_info(debug)
        .embed_resources(slint_build::EmbedResourcesKind::EmbedFiles)
        .with_bundled_translations(concat!(env!("CARGO_MANIFEST_DIR"), "/i18n"));
    if let Err(err) = slint_build::compile_with_config("ui/app.slint", config) {
        println!("cargo::error=Slint compilation failed: {err}");
    }
}
