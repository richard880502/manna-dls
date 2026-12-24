//! What a photo a teacher attaches may be: PNG, JPEG or WebP, at most 5 MB, stored as a JPEG.

use crate::error::{AppError, AppResult};

/// Largest upload (before re-encoding).
pub const MAX_BYTES: u64 = 5 * 1024 * 1024;
/// Longest side of the stored (and sent) image.
const MAX_SIDE: u32 = 1568;
const JPEG_QUALITY: u8 = 85;

const MSG_TYPE: &str = "只能附 PNG、JPEG 或 WebP 圖片。";
const MSG_TOO_BIG: &str = "圖片最大 5 MB，這張超過了。";
pub const MSG_UNREADABLE: &str = "這張圖讀不出來（可能已損壞），請換一張。";

/// What an uploaded file may be, checked before the body is read: the size limit and the
/// message for a file that is too big.
pub fn accept(filename: &str) -> AppResult<(u64, String)> {
    match super::picture_type_for_name(filename) {
        Some(_) => Ok((MAX_BYTES, MSG_TOO_BIG.to_string())),
        None => Err(AppError::bad_request(MSG_TYPE)),
    }
}

/// The finished upload: its type, its size, then whether the bytes are what the name says
/// (`unreadable` if not).
pub fn check(filename: &str, data: &[u8], unreadable: &str) -> AppResult<()> {
    let file_type =
        super::picture_type_for_name(filename).ok_or_else(|| AppError::bad_request(MSG_TYPE))?;
    if data.len() as u64 > MAX_BYTES {
        return Err(AppError::bad_request(MSG_TOO_BIG));
    }
    if !super::content_matches(file_type, data) {
        return Err(AppError::bad_request(unreadable));
    }
    Ok(())
}

/// Decodes, turns upright, scales down and writes JPEG (transparency on white). CPU-bound.
pub fn normalize(data: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    super::thumbnail::normalize_jpeg(data, MAX_SIDE, JPEG_QUALITY, MSG_UNREADABLE)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 128]));
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn images_are_scaled_down_and_become_jpeg() {
        let (bytes, w, h) = normalize(&png(3136, 784)).unwrap();
        assert_eq!((w, h), (1568, 392));
        assert!(bytes.starts_with(b"\xFF\xD8\xFF"));
        let (_, w, h) = normalize(&png(40, 30)).unwrap();
        assert_eq!((w, h), (40, 30));
        assert!(normalize(b"not an image").is_err());
    }
}
