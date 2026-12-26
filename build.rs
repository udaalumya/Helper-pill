fn main() {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        println!("cargo:rerun-if-changed=assets/app.ico");
        let mut res = winres::WindowsResource::new();
        res.set_icon_with_id("assets/app.ico", "1");
        res.compile().expect("failed to compile Windows icon resource");
    }
}
