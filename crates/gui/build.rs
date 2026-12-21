fn main() {
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=src/mac_open.m");
        cc::Build::new()
            .file("src/mac_open.m")
            .flag("-fobjc-arc")
            .compile("mac_open");
        println!("cargo:rustc-link-lib=framework=AppKit");
    }
}
