fn main() {
    // Slint 1.19 gates MouseCursor.custom behind this experimental feature.
    // Reel needs it for the coloured pointer drawn at the current position.
    std::env::set_var("SLINT_ENABLE_EXPERIMENTAL_FEATURES", "custom-mouse-cursor");
    println!("cargo:rustc-env=SLINT_ENABLE_EXPERIMENTAL_FEATURES=custom-mouse-cursor");
    slint_build::compile("ui/app.slint").expect("compile ui/app.slint");
}
