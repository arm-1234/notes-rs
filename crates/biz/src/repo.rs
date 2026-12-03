use async_trait::async_trait;

use crate::{BizResult, Note};

#[async_trait]
pub trait NoteRepo: Send + Sync {
    async fn insert(&self, note: &Note) -> BizResult<()>;

    async fn find(&self, id: &str) -> BizResult<Option<Note>>;

    async fn list_before(&self, before_id: Option<&str>, limit: u32) -> BizResult<Vec<Note>>;

    async fn update(&self, note: &Note) -> BizResult<bool>;

    async fn delete(&self, id: &str) -> BizResult<bool>;
}
