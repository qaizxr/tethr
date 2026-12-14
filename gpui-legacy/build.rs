fn main() {
    println!("cargo:rerun-if-changed=assets/tethr.ico");
    println!("cargo:rerun-if-changed=assets/tethr.rc");
    embed_resource::compile("assets/tethr.rc", embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
