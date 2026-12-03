use std::sync::Arc;

use axum::{
    Json,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, QueryRejection},
    },
    http::StatusCode,
};
use notes_api::notes::v1::{
    CreateNoteRequest, DeleteNoteRequest, GetNoteRequest, ListNotesRequest, ListNotesResponse,
    Note, UpdateNoteRequest, notes_service_server::NotesService,
};
use notes_service::NoteService;
use serde::Deserialize;
use tonic::Request;

use super::ApiError;

type Notes = State<Arc<NoteService>>;

#[derive(Debug, Default, Deserialize)]
pub struct ListParams {
    #[serde(alias = "pageSize")]
    page_size: Option<i32>,
    #[serde(alias = "pageToken")]
    page_token: Option<String>,
}

pub async fn create(
    State(svc): Notes,
    payload: Result<Json<CreateNoteRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<Note>), ApiError> {
    let Json(req) = payload?;
    let note = svc.create_note(Request::new(req)).await?.into_inner();
    Ok((StatusCode::CREATED, Json(note)))
}

pub async fn get(State(svc): Notes, Path(id): Path<String>) -> Result<Json<Note>, ApiError> {
    let note = svc
        .get_note(Request::new(GetNoteRequest { id }))
        .await?
        .into_inner();
    Ok(Json(note))
}

pub async fn list(
    State(svc): Notes,
    params: Result<Query<ListParams>, QueryRejection>,
) -> Result<Json<ListNotesResponse>, ApiError> {
    let Query(params) = params?;
    let req = ListNotesRequest {
        page_size: params.page_size.unwrap_or_default(),
        page_token: params.page_token.unwrap_or_default(),
    };
    let page = svc.list_notes(Request::new(req)).await?.into_inner();
    Ok(Json(page))
}

pub async fn update(
    State(svc): Notes,
    Path(id): Path<String>,
    payload: Result<Json<UpdateNoteRequest>, JsonRejection>,
) -> Result<Json<Note>, ApiError> {
    let Json(body) = payload?;
    let req = UpdateNoteRequest { id, ..body };
    let note = svc.update_note(Request::new(req)).await?.into_inner();
    Ok(Json(note))
}

pub async fn delete(State(svc): Notes, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    svc.delete_note(Request::new(DeleteNoteRequest { id }))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
