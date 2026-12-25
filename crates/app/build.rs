fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=../../assets/logo/favicon.ico");
    #[cfg(windows)]
    let _ = embed_resource::compile("app.rc", embed_resource::NONE).manifest_optional();
}
