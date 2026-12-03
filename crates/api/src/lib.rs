#![allow(clippy::all, clippy::pedantic)]

pub mod notes {
    pub mod v1 {
        tonic::include_proto!("notes.v1");
        include!(concat!(env!("OUT_DIR"), "/notes.v1.serde.rs"));
    }
}

pub const FILE_DESCRIPTOR_SET: &[u8] = tonic::include_file_descriptor_set!("notes_descriptor");
