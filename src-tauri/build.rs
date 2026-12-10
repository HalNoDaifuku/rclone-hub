fn main() {
    // iOS: CI で作った Go の静的ライブラリ(librclone.a)をリンクする。
    // Xcode のビルドスクリプト経由では環境変数が渡らないので、
    // 既定の置き場所 src-tauri/ios-lib/ も見る。
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("ios") {
        println!("cargo:rerun-if-env-changed=RCLONE_IOS_LIB_DIR");
        let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
        let default_dir = std::path::Path::new(&manifest).join("ios-lib");
        let dir = std::env::var("RCLONE_IOS_LIB_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or(default_dir);
        println!("cargo:rerun-if-changed={}", dir.join("librclone.a").display());
        if dir.join("librclone.a").exists() {
            println!("cargo:rustc-link-search=native={}", dir.display());
            println!("cargo:rustc-link-lib=static=rclone");
            println!("cargo:rustc-link-lib=framework=CoreFoundation");
            println!("cargo:rustc-link-lib=framework=Security");
            println!("cargo:rustc-link-lib=resolv");
        } else {
            println!("cargo:warning=librclone.a が見つかりません({})", dir.display());
        }
    }
    tauri_build::build()
}
