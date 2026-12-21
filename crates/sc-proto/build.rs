// Compiles the official .proto files with protox (pure Rust): no protoc install required.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let files = ["proto/sc/game/telemetry/v1/api.proto", "proto/sc/game/telemetry/v1/types.proto"];
    let fds = protox::compile(files, ["proto"])?;
    tonic_build::configure()
        .build_server(true) // used by the mock server
        .build_client(true)
        .compile_fds(fds)?;
    println!("cargo:rerun-if-changed=proto");
    Ok(())
}
