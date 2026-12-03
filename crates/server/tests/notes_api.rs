#![allow(clippy::unwrap_used)]

mod common;

use notes_api::notes::v1::{
    CreateNoteRequest, DeleteNoteRequest, GetNoteRequest, ListNotesRequest, UpdateNoteRequest,
};
use reqwest::StatusCode;
use serde_json::{Value, json};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tonic::Code;

use common::TestServer;

#[tokio::test]
async fn http_crud_round_trip() {
    let server = TestServer::start().await;

    let created = server.post_note("Groceries").await;
    let id = created["id"].as_str().unwrap();
    let fetched: Value = server
        .http
        .get(server.url(&format!("/v1/notes/{id}")))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let updated: Value = server
        .http
        .patch(server.url(&format!("/v1/notes/{id}")))
        .json(&json!({ "title": "Groceries (done)" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let deleted = server
        .http
        .delete(server.url(&format!("/v1/notes/{id}")))
        .send()
        .await
        .unwrap();
    let after_delete = server
        .http
        .get(server.url(&format!("/v1/notes/{id}")))
        .send()
        .await
        .unwrap();

    assert_eq!(fetched, created);
    assert!(OffsetDateTime::parse(created["createTime"].as_str().unwrap(), &Rfc3339).is_ok());
    assert_eq!(updated["title"], "Groceries (done)");
    assert_eq!(updated["body"], "from http");
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    assert_eq!(after_delete.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn grpc_crud_round_trip() {
    let server = TestServer::start().await;
    let mut client = server.grpc().await;

    let created = client
        .create_note(CreateNoteRequest {
            title: "From gRPC".to_owned(),
            body: "body".to_owned(),
        })
        .await
        .unwrap()
        .into_inner();
    let updated = client
        .update_note(UpdateNoteRequest {
            id: created.id.clone(),
            title: None,
            body: Some("new body".to_owned()),
        })
        .await
        .unwrap()
        .into_inner();
    client
        .delete_note(DeleteNoteRequest {
            id: created.id.clone(),
        })
        .await
        .unwrap();
    let missing = client
        .get_note(GetNoteRequest {
            id: created.id.clone(),
        })
        .await
        .unwrap_err();

    assert_eq!(updated.title, "From gRPC");
    assert_eq!(updated.body, "new body");
    assert_eq!(updated.create_time, created.create_time);
    assert_eq!(missing.code(), Code::NotFound);
}

#[tokio::test]
async fn note_created_over_http_is_visible_over_grpc() {
    let server = TestServer::start().await;
    let created = server.post_note("Shared").await;
    let mut client = server.grpc().await;

    let fetched = client
        .get_note(GetNoteRequest {
            id: created["id"].as_str().unwrap().to_owned(),
        })
        .await
        .unwrap()
        .into_inner();

    assert_eq!(fetched.title, "Shared");
    assert_eq!(fetched.body, "from http");
}

#[tokio::test]
async fn list_paginates_on_both_protocols() {
    let server = TestServer::start().await;
    for title in ["one", "two", "three"] {
        server.post_note(title).await;
    }
    let mut client = server.grpc().await;

    let http_page: Value = server
        .http
        .get(server.url("/v1/notes?pageSize=2"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let token = http_page["nextPageToken"].as_str().unwrap().to_owned();
    let grpc_page = client
        .list_notes(ListNotesRequest {
            page_size: 2,
            page_token: token,
        })
        .await
        .unwrap()
        .into_inner();

    let http_titles: Vec<&str> = http_page["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["title"].as_str().unwrap())
        .collect();
    assert_eq!(http_titles, ["three", "two"]);
    assert_eq!(grpc_page.notes.len(), 1);
    assert_eq!(grpc_page.notes[0].title, "one");
    assert_eq!(grpc_page.next_page_token, "");
}

#[tokio::test]
async fn http_errors_use_google_error_envelope() {
    let server = TestServer::start().await;

    let bad_id = server
        .http
        .get(server.url("/v1/notes/not-a-uuid"))
        .send()
        .await
        .unwrap();
    let bad_id_status = bad_id.status();
    let bad_id_body: Value = bad_id.json().await.unwrap();
    let blank_title = server
        .http
        .post(server.url("/v1/notes"))
        .json(&json!({ "title": "  " }))
        .send()
        .await
        .unwrap();
    let blank_title_status = blank_title.status();
    let blank_title_body: Value = blank_title.json().await.unwrap();

    assert_eq!(bad_id_status, StatusCode::BAD_REQUEST);
    assert_eq!(
        bad_id_body,
        json!({ "error": { "code": 400, "status": "INVALID_ARGUMENT", "message": "id must be a valid UUID" } })
    );
    assert_eq!(blank_title_status, StatusCode::BAD_REQUEST);
    assert_eq!(blank_title_body["error"]["message"], "title is required");
}

#[tokio::test]
async fn http_rejects_malformed_json_with_envelope() {
    let server = TestServer::start().await;

    let response = server
        .http
        .post(server.url("/v1/notes"))
        .header("content-type", "application/json")
        .body("{not json")
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["status"], "INVALID_ARGUMENT");
}

#[tokio::test]
async fn unknown_http_route_returns_json_404() {
    let server = TestServer::start().await;

    let response = server
        .http
        .get(server.url("/v1/nope"))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["message"], "route not found");
}

#[tokio::test]
async fn grpc_rejects_invalid_arguments() {
    let server = TestServer::start().await;
    let mut client = server.grpc().await;

    let err = client
        .create_note(CreateNoteRequest {
            title: String::new(),
            body: String::new(),
        })
        .await
        .unwrap_err();

    assert_eq!(err.code(), Code::InvalidArgument);
    assert_eq!(err.message(), "title is required");
}
