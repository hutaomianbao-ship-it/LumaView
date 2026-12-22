fn main() {
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-changed=assets/grab.cur");
    println!("cargo:rerun-if-changed=assets/grabbing.cur");
    println!("cargo:rerun-if-changed=assets/luma.ico");
    println!("cargo:rerun-if-changed=assets/app.rc");
    embed_resource::compile("assets/app.rc", embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
