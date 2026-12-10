fn main() {
    // iOS: CI で作った Go の静的ライブラリ(librclone.a)をリンクする
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("ios") {
        println!("cargo:rerun-if-env-changed=RCLONE_IOS_LIB_DIR");
        if let Ok(dir) = std::env::var("RCLONE_IOS_LIB_DIR") {
            println!("cargo:rustc-link-search=native={dir}");
            println!("cargo:rustc-link-lib=static=rclone");
            println!("cargo:rustc-link-lib=framework=CoreFoundation");
            println!("cargo:rustc-link-lib=framework=Security");
            println!("cargo:rustc-link-lib=resolv");
        }
    }
    tauri_build::build()
}
