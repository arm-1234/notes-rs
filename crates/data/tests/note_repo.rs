#![allow(clippy::unwrap_used)]

use notes_biz::{Note, NoteRepo};
use notes_data::{SqliteNoteRepo, connect};
use time::OffsetDateTime;
use uuid::Uuid;

async fn repo() -> SqliteNoteRepo {
    let pool = connect("sqlite::memory:", 1).await.unwrap();
    SqliteNoteRepo::new(pool)
}

fn note(title: &str) -> Note {
    let clock = OffsetDateTime::now_utc();
    let now = clock.replace_millisecond(clock.millisecond()).unwrap();
    Note {
        id: Uuid::now_v7().to_string(),
        title: title.to_owned(),
        body: format!("{title} body"),
        created_at: now,
        updated_at: now,
    }
}

#[tokio::test]
async fn insert_then_find_round_trips_every_field() {
    let repo = repo().await;
    let original = note("first");

    repo.insert(&original).await.unwrap();
    let found = repo.find(&original.id).await.unwrap();

    assert_eq!(found, Some(original));
}

#[tokio::test]
async fn find_unknown_id_returns_none() {
    let repo = repo().await;

    let found = repo.find(&Uuid::now_v7().to_string()).await.unwrap();

    assert_eq!(found, None);
}

#[tokio::test]
async fn list_before_returns_newest_first_after_cursor() {
    let repo = repo().await;
    let notes: Vec<Note> = ["a", "b", "c"].iter().map(|t| note(t)).collect();
    for n in &notes {
        repo.insert(n).await.unwrap();
    }

    let all = repo.list_before(None, 10).await.unwrap();
    let after_newest = repo.list_before(Some(&notes[2].id), 10).await.unwrap();
    let limited = repo.list_before(None, 1).await.unwrap();

    let titles = |list: &[Note]| list.iter().map(|n| n.title.clone()).collect::<Vec<_>>();
    assert_eq!(titles(&all), ["c", "b", "a"]);
    assert_eq!(titles(&after_newest), ["b", "a"]);
    assert_eq!(titles(&limited), ["c"]);
}

#[tokio::test]
async fn update_reports_whether_a_row_changed() {
    let repo = repo().await;
    let original = note("before");
    repo.insert(&original).await.unwrap();
    let changed = Note {
        title: "after".to_owned(),
        ..original.clone()
    };

    let hit = repo.update(&changed).await.unwrap();
    let miss = repo.update(&note("ghost")).await.unwrap();

    assert!(hit);
    assert!(!miss);
    assert_eq!(repo.find(&original.id).await.unwrap(), Some(changed));
}

#[tokio::test]
async fn delete_reports_whether_a_row_was_removed() {
    let repo = repo().await;
    let original = note("doomed");
    repo.insert(&original).await.unwrap();

    let first = repo.delete(&original.id).await.unwrap();
    let second = repo.delete(&original.id).await.unwrap();

    assert!(first);
    assert!(!second);
    assert_eq!(repo.find(&original.id).await.unwrap(), None);
}
