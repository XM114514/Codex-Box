fn main() {
    println!("cargo:rerun-if-changed=src/audio.cpp");
    cc::Build::new()
        .cpp(true)
        .file("src/audio.cpp")
        .flag("/std:c++17")
        .flag("/EHsc")
        .compile("box_audio");
    for lib in ["ole32", "mmdevapi", "uuid"] {
        println!("cargo:rustc-link-lib={lib}");
    }
    tauri_build::build()
}
