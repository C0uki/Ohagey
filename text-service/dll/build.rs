fn main() {
    println!("cargo:rerun-if-changed=src/guard.c");
    println!("cargo:rerun-if-changed=resources");
    // Checking types needs neither a C compiler nor a resource compiler, so
    // having none is not an error here. Nothing can be built without the
    // guard: the link fails.
    if let Err(error) = cc::Build::new().file("src/guard.c").try_compile("ohagey_guard") {
        println!("cargo:warning=guard.c was not compiled, so only `check` and `clippy` will work: {error}");
        return;
    }
    embed_resource::compile("resources/ohagey.rc", embed_resource::NONE)
        .manifest_required()
        .expect("the icons and the version of the DLL");
}
