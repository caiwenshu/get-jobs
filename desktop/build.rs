fn main() {
    for path in ["src", "../backend/src", "../frontend/dist", "Cargo.lock"] {
        println!("cargo:rerun-if-changed={path}");
    }
    let epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("build clock")
        .as_secs();
    println!("cargo:rustc-env=GET_JOBS_BUILD_EPOCH={epoch}");
    tauri_build::build()
}
