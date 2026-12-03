use notes_biz::BizError;
use tonic::Status;

const INTERNAL_MESSAGE: &str = "internal error";

pub fn to_status(err: BizError) -> Status {
    match err {
        BizError::InvalidArgument(message) => Status::invalid_argument(message),
        BizError::NotFound(_) => Status::not_found(err.to_string()),
        BizError::Storage(source) => {
            tracing::error!(error = %source, "storage failure");
            Status::internal(INTERNAL_MESSAGE)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use tonic::Code;

    use super::*;

    #[test]
    fn invalid_argument_keeps_message() {
        let status = to_status(BizError::invalid("title is required"));

        assert_eq!(status.code(), Code::InvalidArgument);
        assert_eq!(status.message(), "title is required");
    }

    #[test]
    fn not_found_names_the_note() {
        let status = to_status(BizError::NotFound("abc".to_owned()));

        assert_eq!(status.code(), Code::NotFound);
        assert_eq!(status.message(), "note abc not found");
    }

    #[test]
    fn storage_failure_hides_details() {
        let status = to_status(BizError::storage(io::Error::other("disk on fire")));

        assert_eq!(status.code(), Code::Internal);
        assert_eq!(status.message(), INTERNAL_MESSAGE);
    }
}
