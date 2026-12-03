use std::{env, error::Error, fs, path::PathBuf};

const PROTO_ROOT: &str = "../../proto";
const THIRD_PARTY_ROOT: &str = "../../third_party";
const PROTO_FILES: &[&str] = &["../../proto/notes/v1/notes.proto"];
const DESCRIPTOR_FILE: &str = "notes_descriptor.bin";
const JSON_PACKAGES: &[&str] = &[".notes"];

fn main() -> Result<(), Box<dyn Error>> {
    let descriptor_path = PathBuf::from(env::var("OUT_DIR")?).join(DESCRIPTOR_FILE);

    tonic_prost_build::configure()
        .file_descriptor_set_path(&descriptor_path)
        .compile_well_known_types(true)
        .extern_path(".google.protobuf", "::pbjson_types")
        .compile_protos(PROTO_FILES, &[PROTO_ROOT, THIRD_PARTY_ROOT])?;

    let descriptor_set = fs::read(&descriptor_path)?;
    pbjson_build::Builder::new()
        .register_descriptors(&descriptor_set)?
        .build(JSON_PACKAGES)?;

    println!("cargo:rerun-if-changed={PROTO_ROOT}");
    println!("cargo:rerun-if-changed={THIRD_PARTY_ROOT}");
    Ok(())
}
