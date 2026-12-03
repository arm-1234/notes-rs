use std::sync::Arc;

use notes_api::notes::v1::{self as pb, notes_service_server::NotesService};
use notes_biz::{NewNote, NotePatch, NoteUsecase, PageRequest};
use tonic::{Request, Response, Status};

use crate::{
    error::to_status,
    mapping::{note_to_proto, page_to_proto},
};

pub struct NoteService {
    usecase: Arc<NoteUsecase>,
}

impl NoteService {
    pub fn new(usecase: Arc<NoteUsecase>) -> Self {
        Self { usecase }
    }
}

#[tonic::async_trait]
impl NotesService for NoteService {
    async fn create_note(
        &self,
        request: Request<pb::CreateNoteRequest>,
    ) -> Result<Response<pb::Note>, Status> {
        let req = request.into_inner();
        let input = NewNote {
            title: req.title,
            body: req.body,
        };
        let note = self.usecase.create(input).await.map_err(to_status)?;
        Ok(Response::new(note_to_proto(note)))
    }

    async fn get_note(
        &self,
        request: Request<pb::GetNoteRequest>,
    ) -> Result<Response<pb::Note>, Status> {
        let req = request.into_inner();
        let note = self.usecase.get(&req.id).await.map_err(to_status)?;
        Ok(Response::new(note_to_proto(note)))
    }

    async fn list_notes(
        &self,
        request: Request<pb::ListNotesRequest>,
    ) -> Result<Response<pb::ListNotesResponse>, Status> {
        let req = request.into_inner();
        let size = u32::try_from(req.page_size)
            .map_err(|_| Status::invalid_argument("page_size must not be negative"))?;
        let token = Some(req.page_token).filter(|token| !token.is_empty());
        let page = self
            .usecase
            .list(PageRequest { size, token })
            .await
            .map_err(to_status)?;
        Ok(Response::new(page_to_proto(page)))
    }

    async fn update_note(
        &self,
        request: Request<pb::UpdateNoteRequest>,
    ) -> Result<Response<pb::Note>, Status> {
        let req = request.into_inner();
        let patch = NotePatch {
            title: req.title,
            body: req.body,
        };
        let note = self
            .usecase
            .update(&req.id, patch)
            .await
            .map_err(to_status)?;
        Ok(Response::new(note_to_proto(note)))
    }

    async fn delete_note(
        &self,
        request: Request<pb::DeleteNoteRequest>,
    ) -> Result<Response<pb::DeleteNoteResponse>, Status> {
        let req = request.into_inner();
        self.usecase.delete(&req.id).await.map_err(to_status)?;
        Ok(Response::new(pb::DeleteNoteResponse {}))
    }
}
