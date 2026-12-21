fn main() {
    // Embed the application icon into the Windows executable.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let _ = embed_resource::compile("assets/oxiboot.rc", embed_resource::NONE);
    }
    println!("cargo:rerun-if-changed=assets/oxiboot.rc");
    println!("cargo:rerun-if-changed=assets/oxiboot.ico");
}
