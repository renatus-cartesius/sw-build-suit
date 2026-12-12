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
    b.compile("swb_bullet");
    println!("cargo:rerun-if-changed=shim.cpp");
    println!("cargo:rerun-if-changed=build.rs");
}
