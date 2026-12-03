use std::sync::Arc;

use notes_api::{FILE_DESCRIPTOR_SET, notes::v1::notes_service_server::NotesServiceServer};
use notes_service::NoteService;
use tonic::service::Routes;

use crate::lifecycle::Lifecycle;

pub async fn routes(
    notes: Arc<NoteService>,
    max_message_bytes: usize,
) -> Result<(Routes, Lifecycle), tonic_reflection::server::Error> {
    let (health_reporter, health_service) = tonic_health::server::health_reporter();
    health_reporter
        .set_serving::<NotesServiceServer<NoteService>>()
        .await;

    let reflection_service = tonic_reflection::server::Builder::configure()
        .register_encoded_file_descriptor_set(FILE_DESCRIPTOR_SET)
        .register_encoded_file_descriptor_set(tonic_health::pb::FILE_DESCRIPTOR_SET)
        .build_v1()?;

    let notes_service = NotesServiceServer::from_arc(notes)
        .max_decoding_message_size(max_message_bytes)
        .max_encoding_message_size(max_message_bytes);

    let routes = Routes::new(notes_service)
        .add_service(health_service)
        .add_service(reflection_service);
    Ok((routes, Lifecycle::new(health_reporter)))
}
