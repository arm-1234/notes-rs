use notes_api::notes::v1 as pb;
use notes_biz::{Note, NotePage};
use pbjson_types::Timestamp;
use time::OffsetDateTime;

pub fn note_to_proto(note: Note) -> pb::Note {
    pb::Note {
        create_time: Some(timestamp(note.created_at)),
        update_time: Some(timestamp(note.updated_at)),
        id: note.id,
        title: note.title,
        body: note.body,
    }
}

pub fn page_to_proto(page: NotePage) -> pb::ListNotesResponse {
    pb::ListNotesResponse {
        notes: page.notes.into_iter().map(note_to_proto).collect(),
        next_page_token: page.next_page_token.unwrap_or_default(),
    }
}

fn timestamp(at: OffsetDateTime) -> Timestamp {
    Timestamp {
        seconds: at.unix_timestamp(),
        nanos: i32::try_from(at.nanosecond()).unwrap_or(i32::MAX),
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;

    fn sample_note() -> Note {
        let at = OffsetDateTime::from_unix_timestamp(1_700_000_000)
            .map(|t| t + Duration::milliseconds(250))
            .unwrap_or(OffsetDateTime::UNIX_EPOCH);
        Note {
            id: "id-1".to_owned(),
            title: "Title".to_owned(),
            body: "Body".to_owned(),
            created_at: at,
            updated_at: at,
        }
    }

    #[test]
    fn note_maps_every_field() {
        let proto = note_to_proto(sample_note());

        assert_eq!(proto.id, "id-1");
        assert_eq!(proto.title, "Title");
        assert_eq!(proto.body, "Body");
        assert_eq!(
            proto.create_time,
            Some(Timestamp {
                seconds: 1_700_000_000,
                nanos: 250_000_000
            })
        );
    }

    #[test]
    fn last_page_has_empty_token() {
        let page = NotePage {
            notes: vec![sample_note()],
            next_page_token: None,
        };

        let proto = page_to_proto(page);

        assert_eq!(proto.notes.len(), 1);
        assert_eq!(proto.next_page_token, "");
    }
}
