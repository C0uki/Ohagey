fn main() {
    println!("cargo:rerun-if-changed=src/guard.c");
    // Checking types needs no C compiler, so having none is not an error here.
    // Nothing can be built without the guard: the link fails.
    if let Err(error) = cc::Build::new().file("src/guard.c").try_compile("ohagey_guard") {
        println!("cargo:warning=guard.c was not compiled, so only `check` and `clippy` will work: {error}");
    }
}
