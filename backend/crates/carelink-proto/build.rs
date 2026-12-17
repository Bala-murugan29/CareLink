fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Use vendored protoc so local developers and CI do not need a system-wide protoc binary.
    if std::env::var_os("PROTOC").is_none() {
        let protoc_path = protoc_bin_vendored::protoc_bin_path()?;
        std::env::set_var("PROTOC", protoc_path);
    }

    println!("cargo:rerun-if-changed=proto/carelink_a2a_v1.proto");

    tonic_build::configure()
        .build_server(true)
        .build_client(true)
        .compile_protos(&["proto/carelink_a2a_v1.proto"], &["proto"])?;

    Ok(())
}
