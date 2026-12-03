use std::sync::Arc;

use time::OffsetDateTime;
use tracing::instrument;
use uuid::Uuid;

use crate::{BizError, BizResult, NewNote, Note, NotePage, NotePatch, NoteRepo, PageRequest};

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_BODY_CHARS: usize = 10_000;
pub const DEFAULT_PAGE_SIZE: u32 = 20;
pub const MAX_PAGE_SIZE: u32 = 100;

pub struct NoteUsecase {
    repo: Arc<dyn NoteRepo>,
}

impl NoteUsecase {
    pub fn new(repo: Arc<dyn NoteRepo>) -> Self {
        Self { repo }
    }

    #[instrument(skip_all, fields(note.id = tracing::field::Empty))]
    pub async fn create(&self, input: NewNote) -> BizResult<Note> {
        let now = now();
        let note = Note {
            id: Uuid::now_v7().to_string(),
            title: validate_title(&input.title)?,
            body: validate_body(&input.body)?,
            created_at: now,
            updated_at: now,
        };
        tracing::Span::current().record("note.id", note.id.as_str());
        self.repo.insert(&note).await?;
        Ok(note)
    }

    #[instrument(skip(self))]
    pub async fn get(&self, id: &str) -> BizResult<Note> {
        let id = parse_id(id, "id")?;
        self.repo.find(&id).await?.ok_or(BizError::NotFound(id))
    }

    #[instrument(skip(self))]
    pub async fn list(&self, page: PageRequest) -> BizResult<NotePage> {
        let size = effective_page_size(page.size);
        let before_id = match page.token.as_deref() {
            Some(token) => Some(parse_id(token, "page_token")?),
            None => None,
        };
        let rows = self
            .repo
            .list_before(before_id.as_deref(), size + 1)
            .await?;
        let has_more = rows.len() > size as usize;
        let notes: Vec<Note> = rows.into_iter().take(size as usize).collect();
        let next_page_token = has_more
            .then(|| notes.last().map(|note| note.id.clone()))
            .flatten();
        Ok(NotePage {
            notes,
            next_page_token,
        })
    }

    #[instrument(skip(self, patch))]
    pub async fn update(&self, id: &str, patch: NotePatch) -> BizResult<Note> {
        if patch.is_empty() {
            return Err(BizError::invalid("provide title or body to update"));
        }
        let clean_patch = NotePatch {
            title: patch.title.as_deref().map(validate_title).transpose()?,
            body: patch.body.as_deref().map(validate_body).transpose()?,
        };
        let current = self.get(id).await?;
        let updated = current.with_patch(&clean_patch, now());
        if !self.repo.update(&updated).await? {
            return Err(BizError::NotFound(updated.id));
        }
        Ok(updated)
    }

    #[instrument(skip(self))]
    pub async fn delete(&self, id: &str) -> BizResult<()> {
        let id = parse_id(id, "id")?;
        if !self.repo.delete(&id).await? {
            return Err(BizError::NotFound(id));
        }
        Ok(())
    }
}

fn now() -> OffsetDateTime {
    let now = OffsetDateTime::now_utc();
    now.replace_millisecond(now.millisecond()).unwrap_or(now)
}

fn parse_id(raw: &str, field: &str) -> BizResult<String> {
    Uuid::parse_str(raw.trim())
        .map(|id| id.to_string())
        .map_err(|_| BizError::invalid(format!("{field} must be a valid UUID")))
}

fn validate_title(raw: &str) -> BizResult<String> {
    let title = raw.trim();
    if title.is_empty() {
        return Err(BizError::invalid("title is required"));
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(BizError::invalid(format!(
            "title must be at most {MAX_TITLE_CHARS} characters"
        )));
    }
    Ok(title.to_owned())
}

fn validate_body(raw: &str) -> BizResult<String> {
    if raw.chars().count() > MAX_BODY_CHARS {
        return Err(BizError::invalid(format!(
            "body must be at most {MAX_BODY_CHARS} characters"
        )));
    }
    Ok(raw.to_owned())
}

fn effective_page_size(requested: u32) -> u32 {
    match requested {
        0 => DEFAULT_PAGE_SIZE,
        size => size.min(MAX_PAGE_SIZE),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;

    use super::*;

    #[derive(Default)]
    struct MemoryRepo {
        notes: Mutex<Vec<Note>>,
    }

    #[async_trait]
    impl NoteRepo for MemoryRepo {
        async fn insert(&self, note: &Note) -> BizResult<()> {
            self.notes.lock().unwrap().push(note.clone());
            Ok(())
        }

        async fn find(&self, id: &str) -> BizResult<Option<Note>> {
            Ok(self
                .notes
                .lock()
                .unwrap()
                .iter()
                .find(|n| n.id == id)
                .cloned())
        }

        async fn list_before(&self, before_id: Option<&str>, limit: u32) -> BizResult<Vec<Note>> {
            let notes = self.notes.lock().unwrap();
            let mut sorted: Vec<Note> = notes
                .iter()
                .filter(|n| before_id.is_none_or(|before| n.id.as_str() < before))
                .cloned()
                .collect();
            sorted.sort_by(|a, b| b.id.cmp(&a.id));
            Ok(sorted.into_iter().take(limit as usize).collect())
        }

        async fn update(&self, note: &Note) -> BizResult<bool> {
            let mut notes = self.notes.lock().unwrap();
            let Some(slot) = notes.iter_mut().find(|n| n.id == note.id) else {
                return Ok(false);
            };
            *slot = note.clone();
            Ok(true)
        }

        async fn delete(&self, id: &str) -> BizResult<bool> {
            let mut notes = self.notes.lock().unwrap();
            let before = notes.len();
            notes.retain(|n| n.id != id);
            Ok(notes.len() < before)
        }
    }

    fn usecase() -> NoteUsecase {
        NoteUsecase::new(Arc::new(MemoryRepo::default()))
    }

    fn new_note(title: &str) -> NewNote {
        NewNote {
            title: title.to_owned(),
            body: "body".to_owned(),
        }
    }

    #[tokio::test]
    async fn create_trims_title_and_assigns_uuid() {
        let uc = usecase();

        let note = uc.create(new_note("  Groceries  ")).await.unwrap();

        assert_eq!(note.title, "Groceries");
        assert!(Uuid::parse_str(&note.id).is_ok());
        assert_eq!(note.created_at, note.updated_at);
    }

    #[tokio::test]
    async fn create_rejects_blank_title() {
        let err = usecase().create(new_note("   ")).await.unwrap_err();

        assert!(matches!(err, BizError::InvalidArgument(msg) if msg == "title is required"));
    }

    #[tokio::test]
    async fn create_rejects_title_over_limit() {
        let long_title = "a".repeat(MAX_TITLE_CHARS + 1);

        let err = usecase().create(new_note(&long_title)).await.unwrap_err();

        assert!(matches!(err, BizError::InvalidArgument(_)));
    }

    #[tokio::test]
    async fn create_rejects_body_over_limit() {
        let input = NewNote {
            title: "t".to_owned(),
            body: "b".repeat(MAX_BODY_CHARS + 1),
        };

        let err = usecase().create(input).await.unwrap_err();

        assert!(matches!(err, BizError::InvalidArgument(_)));
    }

    #[tokio::test]
    async fn get_returns_not_found_for_unknown_id() {
        let err = usecase()
            .get(&Uuid::now_v7().to_string())
            .await
            .unwrap_err();

        assert!(matches!(err, BizError::NotFound(_)));
    }

    #[tokio::test]
    async fn get_rejects_malformed_id() {
        let err = usecase().get("not-a-uuid").await.unwrap_err();

        assert!(matches!(err, BizError::InvalidArgument(msg) if msg == "id must be a valid UUID"));
    }

    #[tokio::test]
    async fn update_changes_only_given_fields_and_keeps_original() {
        let uc = usecase();
        let original = uc.create(new_note("Old")).await.unwrap();
        let patch = NotePatch {
            title: Some("New".to_owned()),
            body: None,
        };

        let updated = uc.update(&original.id, patch).await.unwrap();

        assert_eq!(updated.title, "New");
        assert_eq!(updated.body, original.body);
        assert_eq!(updated.created_at, original.created_at);
        assert_eq!(original.title, "Old");
        assert_eq!(uc.get(&original.id).await.unwrap(), updated);
    }

    #[tokio::test]
    async fn update_rejects_empty_patch() {
        let uc = usecase();
        let note = uc.create(new_note("x")).await.unwrap();

        let err = uc.update(&note.id, NotePatch::default()).await.unwrap_err();

        assert!(matches!(err, BizError::InvalidArgument(_)));
    }

    #[tokio::test]
    async fn delete_twice_returns_not_found() {
        let uc = usecase();
        let note = uc.create(new_note("x")).await.unwrap();

        uc.delete(&note.id).await.unwrap();
        let err = uc.delete(&note.id).await.unwrap_err();

        assert!(matches!(err, BizError::NotFound(_)));
    }

    #[tokio::test]
    async fn list_pages_newest_first_with_token() {
        let uc = usecase();
        let mut created = Vec::new();
        for i in 0..5 {
            created.push(uc.create(new_note(&format!("n{i}"))).await.unwrap());
        }

        let first = uc
            .list(PageRequest {
                size: 2,
                token: None,
            })
            .await
            .unwrap();
        let second = uc
            .list(PageRequest {
                size: 2,
                token: first.next_page_token.clone(),
            })
            .await
            .unwrap();
        let last = uc
            .list(PageRequest {
                size: 2,
                token: second.next_page_token.clone(),
            })
            .await
            .unwrap();

        let titles = |page: &NotePage| {
            page.notes
                .iter()
                .map(|n| n.title.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(titles(&first), ["n4", "n3"]);
        assert_eq!(titles(&second), ["n2", "n1"]);
        assert_eq!(titles(&last), ["n0"]);
        assert_eq!(last.next_page_token, None);
    }

    #[tokio::test]
    async fn list_rejects_malformed_token() {
        let err = usecase()
            .list(PageRequest {
                size: 1,
                token: Some("bogus".to_owned()),
            })
            .await
            .unwrap_err();

        assert!(matches!(err, BizError::InvalidArgument(msg) if msg.starts_with("page_token")));
    }

    #[test]
    fn page_size_defaults_and_clamps() {
        assert_eq!(effective_page_size(0), DEFAULT_PAGE_SIZE);
        assert_eq!(effective_page_size(7), 7);
        assert_eq!(effective_page_size(MAX_PAGE_SIZE + 50), MAX_PAGE_SIZE);
    }
}
