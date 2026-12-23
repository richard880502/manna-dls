//! Turning an uploaded file into page images for the OCR model.
//!
//! * **PDF**: `pdftoppm` (poppler-utils, installed in the Docker image) renders one page at a
//!   time to PNG, 1400 px wide (about 170 dpi for A4: what the probe read cleanly in ~10 s), in
//!   a temporary directory that is removed when the job ends. `pdfinfo` counts the pages when
//!   the text extraction could not.
//! * **Images**: decoded (first frame of a GIF), turned upright by their EXIF orientation and
//!   scaled down to at most 1600 px on the long side. A small PNG or JPEG that needs neither is
//!   sent as it is; one the decoder cannot read is sent as it is when under 4 MB.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Duration;

use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};

use super::client::PageImage;

/// Width of a rendered PDF page.
pub const PAGE_WIDTH_PX: u32 = 1400;
/// Longest side of an image sent to the model.
pub const MAX_IMAGE_SIDE: u32 = 1600;
/// An image that cannot be decoded is sent as it is only below this size.
pub const MAX_RAW_IMAGE_BYTES: usize = 4 * 1024 * 1024;
/// Memory the decoder may use for one image (a 108-megapixel photo fits).
const MAX_DECODE_BYTES: u64 = 320 * 1024 * 1024;
const RENDER_TIMEOUT: Duration = Duration::from_secs(90);
const JPEG_QUALITY: u8 = 90;

pub const MSG_IMAGE_UNREADABLE: &str = "這張圖片讀不出來（檔案可能已損壞）。";

/// A temporary directory, removed with everything in it when dropped.
pub struct WorkDir(PathBuf);

impl WorkDir {
    pub fn new() -> std::io::Result<Self> {
        let dir = std::env::temp_dir().join(format!("manna-ocr-{}", crate::auth::new_token()));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A PDF written to a new temporary folder, for poppler; the bytes are freed on return. Bind
/// the folder by name: with `_` it is removed at once.
pub async fn pdf_on_disk(data: Vec<u8>) -> anyhow::Result<(WorkDir, PathBuf)> {
    let dir = WorkDir::new()?;
    let file = dir.path().join("source.pdf");
    tokio::fs::write(&file, &data).await?;
    Ok((dir, file))
}

/// Whether `pdftoppm` can be started at all.
pub async fn have_pdftoppm() -> bool {
    tokio::process::Command::new("pdftoppm")
        .arg("-v")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .await
        .is_ok()
}

async fn run(program: &str, args: &[&std::ffi::OsStr]) -> Result<std::process::Output, String> {
    let child = tokio::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    match tokio::time::timeout(RENDER_TIMEOUT, child).await {
        Ok(Ok(out)) => Ok(out),
        Ok(Err(e)) => Err(format!("{program} could not start: {e}")),
        Err(_) => Err(format!("{program} timed out")),
    }
}

/// Pages of a PDF, by `pdfinfo`.
pub async fn pdf_page_count(pdf: &Path) -> Result<i32, String> {
    let out = run("pdfinfo", &[pdf.as_os_str()]).await?;
    if !out.status.success() {
        return Err(format!("pdfinfo failed ({})", out.status));
    }
    parse_pdfinfo_pages(&String::from_utf8_lossy(&out.stdout))
        .ok_or_else(|| "pdfinfo printed no page count".to_string())
}

pub fn parse_pdfinfo_pages(stdout: &str) -> Option<i32> {
    stdout
        .lines()
        .find_map(|l| l.strip_prefix("Pages:"))
        .and_then(|n| n.trim().parse().ok())
}

/// Page `page` (from 1) of `pdf` as a PNG `width` pixels wide, however tall the page makes it:
/// OCR and the previews of worksheets, whose PDFs this server made itself.
pub async fn render_pdf_page_at(
    pdf: &Path,
    dir: &Path,
    page: i32,
    width: u32,
) -> Result<Vec<u8>, String> {
    pdftoppm(
        pdf,
        dir,
        page,
        &scale_args(Scale::Width { width, crop: None }),
    )
    .await
}

/// Page `page` (from 1) of `pdf` as a PNG `width` pixels wide, with its long side at most
/// `max_side` (the 知識庫 previews and the pages of 看原檔, which any teacher can ask for). At a
/// fixed width a page 10 pt wide and 1000 pt tall is 100 000 px tall, about 400 MB in poppler; so
/// the first pass crops the render at `max_side` × `max_side` (poppler then draws only that
/// slice), and a page that reaches the crop is rendered again whole, scaled down to `max_side` on
/// its long side. An ordinary page takes one pass and comes out exactly as
/// [`render_pdf_page_at`] draws it.
pub async fn render_pdf_page_within(
    pdf: &Path,
    dir: &Path,
    page: i32,
    width: u32,
    max_side: u32,
) -> Result<Vec<u8>, String> {
    let crop = Some(max_side);
    let first = pdftoppm(pdf, dir, page, &scale_args(Scale::Width { width, crop })).await?;
    if png_size(&first).is_some_and(|size| !reaches(size, max_side)) {
        return Ok(first);
    }
    pdftoppm(pdf, dir, page, &scale_args(Scale::LongSide(max_side))).await
}

/// How `pdftoppm` sizes a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scale {
    /// `width` px wide (height to match), optionally cropped to `crop` × `crop` px.
    Width { width: u32, crop: Option<u32> },
    /// The long side this many px (the page's shape kept).
    LongSide(u32),
}

fn scale_args(scale: Scale) -> Vec<String> {
    match scale {
        Scale::Width { width, crop } => {
            let mut args = vec![
                "-scale-to-x".to_string(),
                width.to_string(),
                "-scale-to-y".to_string(),
                "-1".to_string(),
            ];
            if let Some(side) = crop {
                args.extend(["-W".to_string(), side.to_string()]);
                args.extend(["-H".to_string(), side.to_string()]);
            }
            args
        }
        Scale::LongSide(side) => vec!["-scale-to".to_string(), side.to_string()],
    }
}

/// Whether a render of this size may have been cut by the crop at `max_side`.
fn reaches((width, height): (u32, u32), max_side: u32) -> bool {
    width >= max_side || height >= max_side
}

/// Width and height of a PNG, from its header.
fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    let signature = png.get(..8)? == b"\x89PNG\r\n\x1a\n";
    let header = png.get(12..16)? == b"IHDR";
    let number = |at: usize| Some(u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?));
    (signature && header).then_some((number(16)?, number(20)?))
}

async fn pdftoppm(pdf: &Path, dir: &Path, page: i32, scale: &[String]) -> Result<Vec<u8>, String> {
    let prefix = dir.join(format!("page-{page}"));
    let page_arg = page.to_string();
    let mut args: Vec<&std::ffi::OsStr> = vec![
        "-png".as_ref(),
        "-f".as_ref(),
        page_arg.as_ref(),
        "-l".as_ref(),
        page_arg.as_ref(),
    ];
    args.extend(scale.iter().map(std::ffi::OsStr::new));
    args.extend(["-singlefile".as_ref(), pdf.as_os_str(), prefix.as_os_str()]);
    let out = run("pdftoppm", &args).await?;
    let file = prefix.with_extension("png");
    let bytes = tokio::fs::read(&file).await;
    let _ = tokio::fs::remove_file(&file).await;
    if !out.status.success() {
        return Err(format!("pdftoppm failed ({})", out.status));
    }
    bytes.map_err(|e| format!("pdftoppm wrote no page: {e}"))
}

/// What is sent for an uploaded image (see the module comment). CPU-bound: call it from
/// `spawn_blocking`.
pub fn prepare_image(data: &[u8], ext: &str) -> Result<PageImage, String> {
    raw_mime(ext)?;
    match decode(data) {
        Ok((image, orientation)) => prepare_decoded(image, orientation, ext, Some(data)),
        Err(_) => as_is(data, ext),
    }
}

/// [`prepare_image`] for an image already decoded. `file` is what it was decoded from, sent as
/// it is where that will do; `None` when the image is no longer that of the file (cropped).
pub(crate) fn prepare_decoded(
    mut image: DynamicImage,
    orientation: Orientation,
    ext: &str,
    file: Option<&[u8]>,
) -> Result<PageImage, String> {
    let too_big = image.width().max(image.height()) > MAX_IMAGE_SIDE;
    let upright = orientation == Orientation::NoTransforms;
    let small = |data: &&[u8]| data.len() <= MAX_RAW_IMAGE_BYTES;
    if !too_big && upright && matches!(ext, "png" | "jpg") {
        if let Some(data) = file.filter(small) {
            return as_is(data, ext);
        }
    }
    image.apply_orientation(orientation);
    if too_big {
        image = image.resize(MAX_IMAGE_SIDE, MAX_IMAGE_SIDE, FilterType::Triangle);
    }
    encode(&image, ext).map_err(|_| MSG_IMAGE_UNREADABLE.to_string())
}

fn raw_mime(ext: &str) -> Result<&'static str, String> {
    match ext {
        "png" => Ok("image/png"),
        "jpg" => Ok("image/jpeg"),
        "webp" => Ok("image/webp"),
        "gif" => Ok("image/gif"),
        _ => Err(MSG_IMAGE_UNREADABLE.to_string()),
    }
}

/// The file itself, when it is small enough to send.
fn as_is(data: &[u8], ext: &str) -> Result<PageImage, String> {
    if data.len() > MAX_RAW_IMAGE_BYTES {
        return Err(MSG_IMAGE_UNREADABLE.to_string());
    }
    Ok(PageImage {
        bytes: data.to_vec(),
        mime: raw_mime(ext)?,
    })
}

/// Decodes an image within the memory limit, with its EXIF orientation (not yet applied).
pub(crate) fn decode(data: &[u8]) -> image::ImageResult<(DynamicImage, Orientation)> {
    let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder()?;
    // `from_decoder` allocates the whole image without asking the limits.
    limits.reserve(decoder.total_bytes())?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    Ok((DynamicImage::from_decoder(decoder)?, orientation))
}

/// PNG for drawings and screenshots (png, gif), JPEG for photos (jpg, webp).
fn encode(image: &DynamicImage, ext: &str) -> image::ImageResult<PageImage> {
    let mut out = Cursor::new(Vec::new());
    if matches!(ext, "png" | "gif") {
        image.write_to(&mut out, ImageFormat::Png)?;
        Ok(PageImage {
            bytes: out.into_inner(),
            mime: "image/png",
        })
    } else {
        let rgb = DynamicImage::ImageRgb8(image.to_rgb8());
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY);
        rgb.write_with_encoder(encoder)?;
        Ok(PageImage {
            bytes: out.into_inner(),
            mime: "image/jpeg",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let image = DynamicImage::ImageRgb8(image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 128])
        }));
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn size_of(bytes: &[u8]) -> (u32, u32) {
        let image = image::load_from_memory(bytes).unwrap();
        (image.width(), image.height())
    }

    #[test]
    fn small_images_go_as_they_are_and_large_ones_are_scaled_down() {
        let small = png(200, 100);
        let sent = prepare_image(&small, "png").unwrap();
        assert_eq!(sent.bytes, small);
        assert_eq!(sent.mime, "image/png");

        let large = prepare_image(&png(2400, 1200), "png").unwrap();
        assert_eq!(large.mime, "image/png");
        assert_eq!(size_of(&large.bytes), (1600, 800));

        let tall = prepare_image(&png(900, 3200), "png").unwrap();
        assert_eq!(size_of(&tall.bytes), (450, 1600));
    }

    #[test]
    fn photos_become_jpeg_and_unreadable_images_go_raw_when_small() {
        let mut jpeg = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(image::RgbImage::new(2000, 1000))
            .write_to(&mut jpeg, ImageFormat::Jpeg)
            .unwrap();
        let sent = prepare_image(&jpeg.into_inner(), "jpg").unwrap();
        assert_eq!(sent.mime, "image/jpeg");
        assert_eq!(size_of(&sent.bytes), (1600, 800));

        let junk = b"\x89PNG\r\n\x1a\n not really a png".to_vec();
        let raw = prepare_image(&junk, "png").unwrap();
        assert_eq!(raw.bytes, junk, "small undecodable images are sent as is");
        let big_junk = [b"\x89PNG\r\n\x1a\n".as_slice(), &vec![0u8; 5 * 1024 * 1024]].concat();
        assert_eq!(
            prepare_image(&big_junk, "png"),
            Err(MSG_IMAGE_UNREADABLE.to_string())
        );
    }

    #[test]
    fn an_image_too_large_to_decode_is_refused() {
        let mut jpeg = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(image::RgbImage::new(8, 8))
            .write_to(&mut jpeg, ImageFormat::Jpeg)
            .unwrap();
        let mut jpeg = jpeg.into_inner();
        // The frame header says 20000 × 20000: 1.2 GB decoded.
        let frame = jpeg.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
        jpeg[frame + 5..frame + 9].copy_from_slice(&[0x4e, 0x20, 0x4e, 0x20]);
        assert!(matches!(decode(&jpeg), Err(image::ImageError::Limits(_))));
    }

    #[test]
    fn a_bounded_render_crops_first_and_scales_the_long_side_after() {
        assert_eq!(
            scale_args(Scale::Width {
                width: 1000,
                crop: Some(2000)
            }),
            [
                "-scale-to-x",
                "1000",
                "-scale-to-y",
                "-1",
                "-W",
                "2000",
                "-H",
                "2000"
            ]
        );
        assert_eq!(
            scale_args(Scale::Width {
                width: 1400,
                crop: None
            }),
            ["-scale-to-x", "1400", "-scale-to-y", "-1"]
        );
        assert_eq!(scale_args(Scale::LongSide(2000)), ["-scale-to", "2000"]);
        // An A4 page at 1000 px wide is drawn once; a tall or turned page reaches the crop.
        assert!(!reaches((1000, 1416), 2000));
        assert!(reaches((1000, 2000), 2000));
        assert!(reaches((2000, 1000), 2000));
    }

    #[test]
    fn png_size_reads_the_header() {
        assert_eq!(png_size(&png(37, 21)), Some((37, 21)));
        assert_eq!(png_size(b"\x89PNG\r\n\x1a\n short"), None);
        assert_eq!(png_size(b"GIF89a not a png at all, long enough"), None);
    }

    #[test]
    fn pdfinfo_page_count() {
        let out = "Title:          x\nPages:          12\nEncrypted:      no\n";
        assert_eq!(parse_pdfinfo_pages(out), Some(12));
        assert_eq!(parse_pdfinfo_pages("Title: x\n"), None);
    }

    #[test]
    fn the_work_dir_is_removed() {
        let dir = WorkDir::new().unwrap();
        let path = dir.path().to_path_buf();
        std::fs::write(path.join("page-1.png"), b"x").unwrap();
        drop(dir);
        assert!(!path.exists());
    }
}
