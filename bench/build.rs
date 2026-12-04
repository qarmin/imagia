fn main() {
    #[cfg(feature = "c-reference")]
    {
        use std::path::Path;
        let ojph = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ext/OpenJPH");
        cc::Build::new()
            .cpp(true)
            .std("c++14")
            .opt_level(3)
            .include(ojph.join("src/core"))
            .file("shim/ojph_shim.cpp")
            .compile("ojph_shim");
        println!(
            "cargo:rustc-link-search=native={}",
            ojph.join("build/src/core").display()
        );
        println!("cargo:rustc-link-lib=static=openjph");
        println!("cargo:rerun-if-changed=shim/ojph_shim.cpp");
    }
}
