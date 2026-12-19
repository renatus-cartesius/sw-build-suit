// Builds the vendored Bullet (through its unity files) and the C shim.
fn main() {
    let mut b = cc::Build::new();
    b.cpp(true)
        .include("bullet/src")
        .file("bullet/src/btLinearMathAll.cpp")
        .file("bullet/src/btBulletCollisionAll.cpp")
        .file("bullet/src/btBulletDynamicsAll.cpp")
        .file("shim.cpp")
        .opt_level(2)
        .define("BT_NO_PROFILE", "1")
        .warnings(false)
        .flag_if_supported("-w")
        .flag_if_supported("-fno-strict-aliasing");
    // Windows (MinGW): link the C++ runtime statically, so swb.exe needs no libstdc++-6.dll.
    let windows_gnu = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu");
    if windows_gnu {
        b.cpp_link_stdlib(None);
        let cxx = b.get_compiler();
        let out = std::process::Command::new(cxx.path()).arg("-print-file-name=libstdc++.a").output().expect("run the C++ compiler");
        let lib = std::path::PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        if let Some(dir) = lib.parent().filter(|d| d.is_absolute()) {
            println!("cargo:rustc-link-search=native={}", dir.display());
        }
        println!("cargo:rustc-link-lib=static:-bundle=stdc++");
    }
    b.compile("swb_bullet");
    println!("cargo:rerun-if-changed=shim.cpp");
    println!("cargo:rerun-if-changed=build.rs");
}
