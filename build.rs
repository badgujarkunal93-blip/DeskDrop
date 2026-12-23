fn main() {
    println!("cargo:rerun-if-changed=packaging/DropDock.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");
    winresource::WindowsResource::new()
        .set_icon("packaging/DropDock.ico")
        .set("ProductName", "DropDock")
        .set("FileDescription", "DropDock")
        .set("CompanyName", "DropDock contributors")
        .set("LegalCopyright", "Copyright 2026 DropDock contributors")
        .compile()
        .expect("Compiling DropDock resources requires a Windows SDK");
}
