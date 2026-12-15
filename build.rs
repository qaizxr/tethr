fn main() {
    println!("cargo:rerun-if-changed=assets/tethr.ico");
    println!("cargo:rerun-if-changed=assets/tethr.rc");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/tethr.rc", embed_resource::NONE)
            .manifest_required()
            .unwrap();
    }
}
