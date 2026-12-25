fn main() {
    println!("cargo:rerun-if-changed=assets/risha.ico");
    // The system being built for, which is not always the one building.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        winresource::WindowsResource::new().set_icon("assets/risha.ico").compile().expect("icon");
    }
}
