//! Shared pieces of the multipart upload handlers (helpers only, no routes).

use axum::extract::multipart::{Field, MultipartError};
use axum::extract::Multipart;
use bytes::{Bytes, BytesMut};

use crate::error::{AppError, AppResult};
use crate::materials::{self, file_type_for_name};
use crate::AppState;

/// Uploads are buffered: only a few at a time (the others wait their turn).
pub async fn upload_slot(state: &AppState) -> AppResult<tokio::sync::OwnedSemaphorePermit> {
    state
        .upload_slots
        .clone()
        .acquire_owned()
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("upload slots closed: {e}")))
}

pub fn multipart_error(e: MultipartError) -> AppError {
    AppError::bad_request(format!("上傳的內容讀不出來：{}", e.body_text()))
}

/// A text field of an upload form, without NUL characters: PostgreSQL cannot store them, and text
/// copied from a PDF can carry them.
pub async fn field_text(field: Field<'_>) -> AppResult<String> {
    let mut text = field.text().await.map_err(multipart_error)?;
    text.retain(|c| c != '\0');
    Ok(text)
}

/// Reads a field's bytes, refusing it with `too_big_msg` as soon as it passes `max_bytes`
/// (before it is all received).
pub async fn read_capped(
    field: &mut Field<'_>,
    max_bytes: u64,
    too_big_msg: &str,
) -> AppResult<BytesMut> {
    let mut data = BytesMut::new();
    while let Some(chunk) = field.chunk().await.map_err(multipart_error)? {
        if (data.len() + chunk.len()) as u64 > max_bytes {
            return Err(AppError::bad_request(too_big_msg));
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

/// The size limit and its message for a file `accept` let through.
pub type Limit = (u64, String);

/// The `file` field of a form (other fields are skipped; the last `file` wins): its name and
/// bytes. `accept` sees the file name before the body is read and refuses a wrong type or says
/// how big the file may be.
pub async fn single_file(
    form: &mut Multipart,
    accept: impl Fn(&str) -> AppResult<Limit>,
) -> AppResult<Option<(String, Bytes)>> {
    let mut file = None;
    while let Some(mut field) = form.next_field().await.map_err(multipart_error)? {
        if field.name() == Some("file") {
            file = Some(read_file_field(&mut field, &accept).await?);
        }
    }
    Ok(file)
}

/// A `file` field read through `accept` (see [`single_file`]).
pub async fn read_file_field(
    field: &mut Field<'_>,
    accept: impl Fn(&str) -> AppResult<Limit>,
) -> AppResult<(String, Bytes)> {
    let filename = field.file_name().unwrap_or_default().to_string();
    let (max, too_big) = accept(&filename)?;
    let data = read_capped(field, max, &too_big).await?;
    Ok((filename, data.freeze()))
}

/// Accepts any file type the library knows, with the size limit of its kind.
pub fn any_material(filename: &str) -> AppResult<Limit> {
    let Some(file_type) = file_type_for_name(filename) else {
        return Err(AppError::bad_request(format!(
            "不支援這種檔案。可以上傳：{}。",
            materials::allowed_extensions_label()
        )));
    };
    let max = file_type.kind.max_bytes();
    Ok((
        max,
        format!(
            "{}檔案最大 {} MB，這個檔案超過了。",
            file_type.kind.label(),
            max / (1024 * 1024)
        ),
    ))
}
