use async_trait::async_trait;
use notes_biz::{BizError, BizResult, Note, NoteRepo};
use sqlx::{FromRow, SqlitePool};
use time::OffsetDateTime;
use tracing::instrument;

const DB_SYSTEM: &str = "sqlite";

#[derive(Clone)]
pub struct SqliteNoteRepo {
    pool: SqlitePool,
}

impl SqliteNoteRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[derive(FromRow)]
struct NoteRow {
    id: String,
    title: String,
    body: String,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl From<NoteRow> for Note {
    fn from(row: NoteRow) -> Self {
        Self {
            id: row.id,
            title: row.title,
            body: row.body,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[async_trait]
impl NoteRepo for SqliteNoteRepo {
    #[instrument(skip_all, fields(db.system = DB_SYSTEM, db.operation = "INSERT", db.collection = "notes"))]
    async fn insert(&self, note: &Note) -> BizResult<()> {
        sqlx::query(
            "INSERT INTO notes (id, title, body, created_at, updated_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&note.id)
        .bind(&note.title)
        .bind(&note.body)
        .bind(note.created_at)
        .bind(note.updated_at)
        .execute(&self.pool)
        .await
        .map_err(BizError::storage)?;
        Ok(())
    }

    #[instrument(skip_all, fields(db.system = DB_SYSTEM, db.operation = "SELECT", db.collection = "notes"))]
    async fn find(&self, id: &str) -> BizResult<Option<Note>> {
        let row = sqlx::query_as::<_, NoteRow>(
            "SELECT id, title, body, created_at, updated_at FROM notes WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(BizError::storage)?;
        Ok(row.map(Note::from))
    }

    #[instrument(skip_all, fields(db.system = DB_SYSTEM, db.operation = "SELECT", db.collection = "notes"))]
    async fn list_before(&self, before_id: Option<&str>, limit: u32) -> BizResult<Vec<Note>> {
        let rows = sqlx::query_as::<_, NoteRow>(
            "SELECT id, title, body, created_at, updated_at FROM notes \
             WHERE (?1 IS NULL OR id < ?1) ORDER BY id DESC LIMIT ?2",
        )
        .bind(before_id)
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(BizError::storage)?;
        Ok(rows.into_iter().map(Note::from).collect())
    }

    #[instrument(skip_all, fields(db.system = DB_SYSTEM, db.operation = "UPDATE", db.collection = "notes"))]
    async fn update(&self, note: &Note) -> BizResult<bool> {
        let result =
            sqlx::query("UPDATE notes SET title = ?, body = ?, updated_at = ? WHERE id = ?")
                .bind(&note.title)
                .bind(&note.body)
                .bind(note.updated_at)
                .bind(&note.id)
                .execute(&self.pool)
                .await
                .map_err(BizError::storage)?;
        Ok(result.rows_affected() > 0)
    }

    #[instrument(skip_all, fields(db.system = DB_SYSTEM, db.operation = "DELETE", db.collection = "notes"))]
    async fn delete(&self, id: &str) -> BizResult<bool> {
        let result = sqlx::query("DELETE FROM notes WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(BizError::storage)?;
        Ok(result.rows_affected() > 0)
    }
}
