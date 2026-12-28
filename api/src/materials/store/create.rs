use super::*;
use crate::materials::docx;

// ---------------------------------------------------------------- creating

pub fn check_meta(title: &str, source_note: &str) -> AppResult<()> {
    max_chars_400("教材標題", title, super::MAX_TITLE_CHARS)?;
    max_chars_400("來源說明", source_note, super::MAX_SOURCE_NOTE_CHARS)?;
    Ok(())
}

pub fn check_pasted(text: &str) -> AppResult<()> {
    max_chars_400("教材", text, MAX_PASTED_CHARS)?;
    Ok(())
}

/// Inserts a pasted-text material of the teacher's own library (我的教材). `previous` continues
/// another material's paragraph ids (a paragraph with the same text keeps its id), `None`
/// starts at `p1`.
pub async fn insert_text(
    tx: &mut Transaction<'_, Postgres>,
    teacher_id: i64,
    title: &str,
    source_note: &str,
    text: &str,
    previous: Option<(&[Paragraph], i32)>,
) -> sqlx::Result<MaterialRow> {
    insert_text_placed(
        tx,
        teacher_id,
        title,
        source_note,
        text,
        previous,
        &Placement::personal(PURPOSE_MATERIAL),
    )
    .await
}

/// [`insert_text`] into any area.
pub async fn insert_text_placed(
    tx: &mut Transaction<'_, Postgres>,
    teacher_id: i64,
    title: &str,
    source_note: &str,
    text: &str,
    previous: Option<(&[Paragraph], i32)>,
    placement: &Placement,
) -> sqlx::Result<MaterialRow> {
    let (prev, seq) = previous.unwrap_or((&[], 0));
    let (paragraphs, seq) = assign_paragraph_ids(prev, seq, split_paragraphs(text));
    let title = if title.trim().is_empty() {
        title_from_text(text)
    } else {
        title.to_string()
    };
    sqlx::query_as(&format!(
        "INSERT INTO materials (teacher_id, kind, origin, title, source_note, size_bytes, sha256,
                                text_status, text, paragraphs, paragraph_seq, looks_like_worksheet,
                                scope, purpose, category, tags, word_count)
         VALUES ($1, 'text', 'paste', $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
         RETURNING {COLS}"
    ))
    .bind(teacher_id)
    .bind(&title)
    .bind(source_note)
    .bind(text.len() as i64)
    .bind(sha256_hex(text))
    .bind(if paragraphs.is_empty() {
        TextStatus::NoText.as_str()
    } else {
        TextStatus::Ready.as_str()
    })
    .bind(text)
    .bind(Json(&paragraphs))
    .bind(seq)
    .bind(detect::looks_like_worksheet(text))
    .bind(placement.scope)
    .bind(placement.purpose)
    .bind(&placement.category)
    .bind(&placement.tags)
    .bind(words(text))
    .fetch_one(&mut **tx)
    .await
}

/// Remove footnote markers from a line so they don't bleed into a title.
///
/// Three kinds are stripped:
/// 1. 1–3 ASCII digits glued to a word of ≥3 lowercase letters when the digits
///    are followed by whitespace, punctuation, or end-of-line ("theory1" -> "theory").
///    Tokens like "COVID19", "B2B", "mp3", "2026", "Grade 10" are kept: the letters
///    before the digits are not three lowercase ones.
/// 2. Unicode superscript digits (¹²³⁴⁵⁶⁷⁸⁹⁰) anywhere.
/// 3. Bracketed numeric markers like "[1]", "[12]" together with a preceding
///    space.
fn without_footnote_marks(line: &str) -> String {
    const SUPERSCRIPTS: &str = "¹²³⁴⁵⁶⁷⁸⁹⁰";
    let chars: Vec<char> = line.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < len {
        // Strip bracketed numeric markers (and the space before them).
        if chars[i] == '[' {
            let mut j = i + 1;
            while j < len && chars[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1 && j < len && chars[j] == ']' {
                if out.ends_with(' ') && j + 1 < len && chars[j + 1].is_whitespace() {
                    out.pop();
                }
                i = j + 1;
                continue;
            }
        }
        if SUPERSCRIPTS.contains(chars[i]) {
            i += 1;
            continue;
        }
        // A run of letters, and the digits glued to its end.
        if chars[i].is_alphabetic() {
            let mut j = i;
            while j < len && chars[j].is_alphabetic() {
                j += 1;
            }
            let mut d = j;
            while d < len && chars[d].is_ascii_digit() {
                d += 1;
            }
            out.extend(&chars[i..j]);
            let marker = (1..=3).contains(&(d - j))
                && j - i >= 3
                && chars[i..j].iter().all(|c| c.is_lowercase())
                && (d >= len || !chars[d].is_alphanumeric());
            i = if marker { d } else { j };
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// A title for pasted text that came without one (「未命名教材」 told the teacher nothing
/// about which text it was).
///
/// The first non-empty line is chosen after stripping footnote markers
/// (trailing digit-glued markers, superscript digits, bracketed numbers)
/// so that a body sentence like "…theory1…" does not produce a title
/// with a stray footnote number glued to a word (issue #289).
///
/// A line of at most 80 characters (after stripping) is a heading and is
/// used whole. A longer line yields its first sentence (up to and
/// including the first '.', '!' or '?' followed by a space or end-of-line)
/// without the final punctuation, if that sentence fits in 80 characters.
/// Otherwise the line is cut at a word boundary to 60 characters and
/// "…" is appended.
pub fn title_from_text(text: &str) -> String {
    const MAX: usize = 60;
    const HEADING_MAX: usize = 80;

    let raw = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    let line = without_footnote_marks(raw);

    if line.chars().count() <= HEADING_MAX {
        return line;
    }

    // Try the first sentence (up to and including the first sentence-ending
    // punctuation that is followed by a space or end-of-line).
    let mut sent_end: Option<usize> = None;
    for (ci, c) in line.char_indices() {
        if c == '.' || c == '!' || c == '?' {
            let next_byte = ci + c.len_utf8();
            if next_byte >= line.len() || line.as_bytes()[next_byte].is_ascii_whitespace() {
                sent_end = Some(next_byte);
                break;
            }
        }
    }

    if let Some(end) = sent_end {
        let sentence = &line[..end];
        if sentence.chars().count() <= HEADING_MAX {
            // Drop the final punctuation mark.
            return sentence.trim_end_matches(['.', '!', '?']).to_string();
        }
    }

    // Fall back: cut at a word boundary to MAX characters.
    let cut: String = line.chars().take(MAX).collect();
    let at = cut
        .rfind(' ')
        .filter(|&i| i >= MAX / 2)
        .unwrap_or(cut.len());
    format!("{}…", cut[..at].trim_end())
}

/// Pasted text into the teacher's own library (我的教材).
pub async fn create_text(
    db: &PgPool,
    teacher_id: i64,
    title: &str,
    source_note: &str,
    text: &str,
) -> AppResult<MaterialRow> {
    create_text_placed(
        db,
        teacher_id,
        title,
        source_note,
        text,
        &Placement::personal(PURPOSE_MATERIAL),
    )
    .await
}

/// Pasted text into any area. The per-teacher count applies to personal rows only.
pub async fn create_text_placed(
    db: &PgPool,
    teacher_id: i64,
    title: &str,
    source_note: &str,
    text: &str,
    placement: &Placement,
) -> AppResult<MaterialRow> {
    check_meta(title, source_note)?;
    check_pasted(text)?;
    if text.trim().is_empty() {
        return Err(AppError::bad_request("請貼上教材文字。"));
    }
    if !placement.is_platform() {
        check_count(db, teacher_id).await?;
    }
    let mut tx = db.begin().await?;
    let row = insert_text_placed(
        &mut tx,
        teacher_id,
        title,
        source_note,
        text,
        None,
        placement,
    )
    .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "material_created",
        json!({ "material_id": row.id, "kind": "text", "origin": "paste",
                "scope": row.scope, "purpose": row.purpose }),
    )
    .await?;
    tx.commit().await?;
    Ok(row)
}

/// A link the teacher wants to keep with the lesson. Only the address, a title and a note are
/// stored: nothing is fetched or copied from the site.
pub async fn create_link(
    db: &PgPool,
    teacher_id: i64,
    title: &str,
    source_note: &str,
    url: &str,
    purpose: &str,
) -> AppResult<MaterialRow> {
    check_meta(title, source_note)?;
    if !super::valid_link(url) {
        return Err(AppError::bad_request(
            "網址需以 http:// 或 https:// 開頭，且不能有空白。",
        ));
    }
    check_count(db, teacher_id).await?;
    let mut tx = db.begin().await?;
    let row: MaterialRow = sqlx::query_as(&format!(
        "INSERT INTO materials (teacher_id, kind, origin, title, source_note, url, text_status,
                                looks_like_worksheet, purpose, word_count)
         VALUES ($1, 'link', 'url', $2, $3, $4, 'not_applicable', FALSE, $5, 0)
         RETURNING {COLS}"
    ))
    .bind(teacher_id)
    .bind(title)
    .bind(source_note)
    .bind(url)
    .bind(purpose)
    .fetch_one(&mut *tx)
    .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "material_created",
        json!({ "material_id": row.id, "kind": "link", "origin": "url" }),
    )
    .await?;
    tx.commit().await?;
    Ok(row)
}

pub(super) fn megabytes(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 10.0 || mb.fract() == 0.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{mb:.1} MB")
    }
}

/// An uploaded file and what the uploader said about it.
pub struct Upload<'a> {
    pub filename: &'a str,
    /// Blank: the file name without its extension.
    pub title: &'a str,
    pub source_note: &'a str,
    pub data: Bytes,
}

/// Accepts every extraction result (the usual upload).
pub fn accept_any(_: Kind, _: &Extracted) -> AppResult<()> {
    Ok(())
}

/// What an upload became: a new row, or (a file the teacher already has in her library for the
/// same purpose) that row again.
#[derive(Debug, Clone)]
pub struct Uploaded {
    pub row: MaterialRow,
    /// The same file was already there: nothing was stored, `row` is the existing one.
    pub reused: bool,
}

/// Stores an uploaded file: type and size checks, quota (the teacher's for a personal row, the
/// platform library's for a platform row), SHA-256, text extraction, `accept` (a caller's check
/// of the extracted text, e.g. that a worksheet sample has text), then the object and the row.
/// Nothing is left behind when a step fails.
///
/// The same file again: in the teacher's own library for the same purpose it is not stored twice,
/// the existing row is returned (`reused`), so uploading a worksheet sample again simply reads it
/// again; for another purpose (a 教材 she now uploads as a sample, or the other way round) it is
/// stored as a new row. The platform library refuses a file it already has (409).
pub async fn create_upload(
    state: &AppState,
    teacher_id: i64,
    upload: Upload<'_>,
    placement: &Placement,
    accept: &(dyn Fn(Kind, &Extracted) -> AppResult<()> + Sync),
) -> AppResult<Uploaded> {
    let Upload {
        filename,
        title,
        source_note,
        data,
    } = upload;
    let storage = state.storage()?;
    let (filename, file_type) = validate_upload(filename, title, source_note, &data)?;
    let size = data.len() as u64;
    let db = &state.db;
    check_room(state, teacher_id, placement, size).await?;

    let (sha256, extracted) = {
        let data = data.clone();
        tokio::task::spawn_blocking(move || {
            let sha256 = sha256_hex(&data);
            // Not a document: `extract` answers `NotApplicable`.
            (sha256, extract::extract(file_type, &data))
        })
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("extraction task failed: {e}")))?
    };
    let mut conn = db.acquire().await?;
    let existing = find_duplicate(&mut conn, teacher_id, placement, &sha256).await?;
    drop(conn);
    if let Some(row) = existing {
        return Ok(Uploaded { row, reused: true });
    }
    accept(file_type.kind, &extracted)?;

    let text = extracted.text();
    let (paragraphs, seq) = extract::number_blocks(&extracted.blocks, &[], 0);
    let title = if title.trim().is_empty() {
        // The file name's stem, its underscores read as spaces.
        let stem = filename
            .rsplit_once('.')
            .map_or(filename.as_str(), |(s, _)| s);
        let spaced = stem
            .replace('_', " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if spaced.is_empty() {
            stem.to_string()
        } else {
            spaced
        }
    } else {
        title.to_string()
    };

    let key = object_key(teacher_id, placement, file_type.ext);
    storage
        .put(&key, file_type.content_type, data)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "storing an uploaded material failed");
            crate::storage::write_failed()
        })?;
    let new = NewUpload {
        teacher_id,
        file_type,
        title: &title,
        source_note,
        filename: &filename,
        size,
        sha256: &sha256,
        key: &key,
        extracted: &extracted,
        text: &text,
        paragraphs: &paragraphs,
        seq,
        placement,
    };
    let saved = insert_upload_row(state, &new).await;
    if !matches!(&saved, Ok(uploaded) if !uploaded.reused) {
        // The row is what makes the object reachable and deletable: without it, remove it.
        if let Err(cleanup) = storage.delete(&key).await {
            tracing::error!(key, error = %cleanup, "orphaned object after a failed insert");
        }
    }
    saved
}

/// Whether anything is built on a material's paragraphs: annotations, lessons it is linked to
/// or whose SOP quotes it, prep sessions, worksheet templates, and worksheets or draft reviews that
/// took it as their text. Replacing its text (an OCR run) would move or break their references.
/// Worksheets and reviews are looked up among the owner's: nobody else uses her materials.
pub async fn in_use(db: &PgPool, id: i64, teacher_id: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM material_annotations WHERE material_id = $1)
             OR EXISTS (SELECT 1 FROM material_links WHERE material_id = $1)
             OR EXISTS (SELECT 1 FROM lesson_sop_versions WHERE material_id = $1)
             OR EXISTS (SELECT 1 FROM prep_sessions WHERE material_id = $1)
             OR EXISTS (SELECT 1 FROM worksheet_templates WHERE source_material_id = $1)
             OR EXISTS (SELECT 1 FROM worksheets
                         WHERE teacher_id = $2 AND material #>> '{source,material_id}' = $1::text)
             OR EXISTS (SELECT 1 FROM draft_reviews
                         WHERE teacher_id = $2 AND passage #>> '{source,material_id}' = $1::text)",
    )
    .bind(id)
    .bind(teacher_id)
    .fetch_one(db)
    .await
}

/// The cleaned file name and type of an upload, after the checks on its metadata, type, size
/// and content.
fn validate_upload(
    filename: &str,
    title: &str,
    source_note: &str,
    data: &[u8],
) -> AppResult<(String, FileType)> {
    check_meta(title, source_note)?;
    let filename = clean_filename(filename);
    let Some(file_type) = file_type_for_name(&filename) else {
        return Err(AppError::bad_request(format!(
            "不支援這種檔案。可以上傳：{}。",
            allowed_extensions_label()
        )));
    };
    let size = data.len() as u64;
    if size == 0 {
        return Err(AppError::bad_request("這個檔案是空的。"));
    }
    if size > file_type.kind.max_bytes() {
        return Err(AppError::bad_request(format!(
            "{}檔案最大 {}，這個檔案是 {}。",
            file_type.kind.label(),
            megabytes(file_type.kind.max_bytes()),
            megabytes(size)
        )));
    }
    if !content_matches(file_type, data) {
        return Err(AppError::bad_request(format!(
            "檔案內容不是 .{} 格式，可能是副檔名被改過或檔案已損壞。",
            file_type.ext
        )));
    }
    Ok((filename, file_type))
}

/// The quota: the platform library's for a platform row, the teacher's own otherwise.
async fn check_room(
    state: &AppState,
    teacher_id: i64,
    placement: &Placement,
    size: u64,
) -> AppResult<()> {
    let db = &state.db;
    if placement.is_platform() {
        let used = platform_used_bytes(db).await?.max(0) as u64;
        let cap = state.config.platform_library_bytes;
        if used + size > cap {
            return Err(AppError::bad_request(format!(
                "平台教材庫的空間不夠：上限 {}，已使用 {}，這個檔案 {}。請先刪除不再使用的教材。",
                megabytes(cap),
                megabytes(used),
                megabytes(size)
            )));
        }
    } else {
        let usage = check_count(db, teacher_id).await?;
        if usage.used_bytes as u64 + size > TEACHER_QUOTA_BYTES {
            return Err(AppError::bad_request(format!(
                "教材庫的空間不夠：上限 {}，已使用 {}，這個檔案 {}。請先刪除不再使用的教材。",
                megabytes(TEACHER_QUOTA_BYTES),
                megabytes(usage.used_bytes as u64),
                megabytes(size)
            )));
        }
    }
    Ok(())
}

/// The same file twice in one library: the teacher's own, or the platform's. One with the same
/// purpose first. The teacher's own copy for the same purpose is returned to be used again; the
/// platform's copy is a 409; her own copy for another purpose is stored again, as this purpose.
async fn find_duplicate(
    db: &mut PgConnection,
    teacher_id: i64,
    placement: &Placement,
    sha256: &str,
) -> AppResult<Option<MaterialRow>> {
    let existing: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT id, title, purpose FROM materials
          WHERE sha256 = $2 AND storage_key IS NOT NULL
            AND CASE WHEN $3 = 'platform' THEN scope = 'platform'
                     ELSE scope = 'personal' AND teacher_id = $1 END
          ORDER BY (purpose = $4) DESC, id DESC
          LIMIT 1",
    )
    .bind(teacher_id)
    .bind(sha256)
    .bind(placement.scope)
    .bind(placement.purpose)
    .fetch_optional(&mut *db)
    .await?;
    let existing = match existing {
        Some((id, _, purpose)) if !placement.is_platform() && purpose == placement.purpose => {
            if let Some(row) = by_id(db, id).await? {
                return Ok(Some(row));
            }
            None
        }
        Some(_) if !placement.is_platform() => None,
        Some((_, title, _)) => Some(title),
        None => None,
    };
    if let Some(existing) = existing {
        return Err(AppError::Conflict(format!(
            "這個檔案已經在{}裡了（{}）。",
            if placement.is_platform() {
                "平台教材庫"
            } else {
                "教材庫"
            },
            shown_title(&existing)
        )));
    }
    Ok(None)
}

/// A fresh storage key under the platform's or the teacher's prefix.
fn object_key(teacher_id: i64, placement: &Placement, ext: &str) -> String {
    if placement.is_platform() {
        format!("platform/{}.{ext}", crate::auth::new_token())
    } else {
        format!("t{teacher_id}/{}.{ext}", crate::auth::new_token())
    }
}

/// Everything the row of an upload is made of.
struct NewUpload<'a> {
    teacher_id: i64,
    file_type: FileType,
    title: &'a str,
    source_note: &'a str,
    filename: &'a str,
    size: u64,
    sha256: &'a str,
    key: &'a str,
    extracted: &'a Extracted,
    text: &'a str,
    paragraphs: &'a [Paragraph],
    seq: i32,
    placement: &'a Placement,
}

/// The row, its usage log and, for a scan or a broken text layer, the queued OCR run: one
/// transaction. Uploads of one file into one library take turns here, and the later one gets the
/// row of the earlier: both may have passed the first look for a duplicate.
async fn insert_upload_row(state: &AppState, new: &NewUpload<'_>) -> AppResult<Uploaded> {
    let NewUpload {
        teacher_id,
        file_type,
        extracted,
        placement,
        ..
    } = *new;
    let mut tx = state.db.begin().await?;
    let library = if placement.is_platform() {
        0
    } else {
        teacher_id
    };
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("upload {library} {}", new.sha256))
        .execute(&mut *tx)
        .await?;
    if let Some(row) = find_duplicate(&mut tx, teacher_id, placement, new.sha256).await? {
        return Ok(Uploaded { row, reused: true });
    }
    let row: MaterialRow = sqlx::query_as(&format!(
        "INSERT INTO materials
           (teacher_id, kind, origin, title, source_note, filename, ext, content_type,
            size_bytes, sha256, storage_key, text_status, text, text_truncated, paragraphs,
            paragraph_seq, page_count, looks_like_worksheet, scope, purpose, category, tags,
            word_count, reader_version)
         VALUES ($1, $2, 'upload', $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                 $17, $18, $19, $20, $21, $22, $23)
         RETURNING {COLS}"
    ))
    .bind(teacher_id)
    .bind(file_type.kind.as_str())
    .bind(new.title)
    .bind(new.source_note)
    .bind(new.filename)
    .bind(file_type.ext)
    .bind(file_type.content_type)
    .bind(new.size as i64)
    .bind(new.sha256)
    .bind(new.key)
    .bind(extracted.status.as_str())
    .bind(new.text)
    .bind(extracted.truncated)
    .bind(Json(new.paragraphs))
    .bind(new.seq)
    .bind(extracted.page_count)
    .bind(detect::looks_like_worksheet(new.text))
    .bind(placement.scope)
    .bind(placement.purpose)
    .bind(&placement.category)
    .bind(&placement.tags)
    .bind(words(new.text))
    .bind(docx::READER_VERSION)
    .fetch_one(&mut *tx)
    .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "material_created",
        json!({ "material_id": row.id, "kind": row.kind, "origin": "upload",
                "ext": file_type.ext, "size_bytes": new.size, "text_status": row.text_status,
                "scope": row.scope, "purpose": row.purpose }),
    )
    .await?;
    // A scan, a photo or a broken text layer: OCR is queued now and started by the route
    // once it has read its response (docs/API.md「Phase 2.10」).
    let max_pages = state.ocr.config().max_pages;
    let row = if state.ocr.enabled() && ocr::wants_auto(file_type, extracted, max_pages) {
        let pages = ocr::known_pages(file_type.kind.as_str(), extracted.page_count, max_pages);
        ocr::open_run(&mut *tx, row.id, pages).await?.unwrap_or(row)
    } else {
        row
    };
    tx.commit().await?;
    Ok(Uploaded { row, reused: false })
}
