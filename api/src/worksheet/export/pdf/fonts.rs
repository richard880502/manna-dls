use super::super::*;
// ================================================================ PDF

use krilla::text::Font;

static LIBERTINUS_REGULAR: &[u8] =
    include_bytes!("../../../../assets/fonts/LibertinusSerif-Regular.otf");
static LIBERTINUS_BOLD: &[u8] = include_bytes!("../../../../assets/fonts/LibertinusSerif-Bold.otf");
static LIBERTINUS_ITALIC: &[u8] =
    include_bytes!("../../../../assets/fonts/LibertinusSerif-Italic.otf");

/// Where a CJK font is looked for when `WORKSHEET_CJK_FONT` is not set.
const CJK_FONT_PATHS: [&str; 6] = [
    "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc",
    "/System/Library/Fonts/STHeiti Light.ttc",
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
    "/Library/Fonts/Arial Unicode.ttf",
];

/// The CJK font file, read once. `None`: there is none on this machine.
pub(crate) fn cjk_font_data() -> Option<&'static [u8]> {
    static DATA: OnceLock<Option<&'static [u8]>> = OnceLock::new();
    *DATA.get_or_init(|| {
        let configured = std::env::var("WORKSHEET_CJK_FONT").ok().filter(|p| !p.trim().is_empty());
        let candidates = configured.into_iter().chain(CJK_FONT_PATHS.iter().map(|p| p.to_string()));
        for path in candidates {
            if let Ok(bytes) = std::fs::read(&path) {
                if ttf_parser::Face::parse(&bytes, 0).is_ok() {
                    tracing::info!(path, "worksheet PDF export: CJK font loaded");
                    return Some(&*Box::leak(bytes.into_boxed_slice()));
                }
            }
        }
        tracing::warn!("worksheet PDF export: no CJK font found; sheets with Chinese text cannot be exported as PDF");
        None
    })
}

/// Whether PDFs with Chinese text can be made here.
pub fn pdf_supports_cjk() -> bool {
    cjk_font_data().is_some()
}

pub(super) struct Face {
    parsed: ttf_parser::Face<'static>,
    pub(super) font: Font,
    upem: f32,
}

impl Face {
    fn new(data: &'static [u8]) -> anyhow::Result<Self> {
        let parsed = ttf_parser::Face::parse(data, 0).map_err(|e| anyhow::anyhow!("font: {e}"))?;
        let font = Font::new(data.into(), 0).ok_or_else(|| anyhow::anyhow!("font not usable"))?;
        let upem = f32::from(parsed.units_per_em());
        Ok(Self { parsed, font, upem })
    }

    fn has(&self, c: char) -> bool {
        self.parsed.glyph_index(c).is_some()
    }

    pub(super) fn advance(&self, c: char, size: f32) -> f32 {
        let gid = self
            .parsed
            .glyph_index(c)
            .or_else(|| self.parsed.glyph_index('?'));
        let units = gid
            .and_then(|g| self.parsed.glyph_hor_advance(g))
            .unwrap_or(500);
        f32::from(units) / self.upem * size
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Weight {
    Regular,
    Bold,
    Italic,
}

pub(crate) struct Fonts {
    regular: Face,
    bold: Face,
    italic: Face,
    cjk: Option<Face>,
    /// Set by `pick` when a CJK character met no CJK font: the sheet cannot be printed.
    pub(crate) missing_cjk: Cell<bool>,
}

impl Fonts {
    pub(crate) fn new(cjk: Option<&'static [u8]>) -> anyhow::Result<Self> {
        Ok(Self {
            regular: Face::new(LIBERTINUS_REGULAR)?,
            bold: Face::new(LIBERTINUS_BOLD)?,
            italic: Face::new(LIBERTINUS_ITALIC)?,
            cjk: cjk.map(Face::new).transpose()?,
            missing_cjk: Cell::new(false),
        })
    }

    fn face(&self, w: Weight) -> &Face {
        match w {
            Weight::Regular => &self.regular,
            Weight::Bold => &self.bold,
            Weight::Italic => &self.italic,
        }
    }

    /// The face a character is drawn with: the Latin face when it has the glyph, otherwise the
    /// CJK face. Returns the id used in [`Op::Text`] (0–2 Latin, 3 CJK).
    pub(super) fn pick(&self, w: Weight, c: char) -> (u8, &Face) {
        let latin = self.face(w);
        if latin.has(c) || c.is_whitespace() {
            return (w as u8, latin);
        }
        match &self.cjk {
            Some(cjk) if cjk.has(c) => (3, cjk),
            _ => {
                if self.cjk.is_none() && is_cjk(c) {
                    self.missing_cjk.set(true);
                }
                (w as u8, latin)
            }
        }
    }

    pub(super) fn by_id(&self, id: u8) -> &Face {
        match id {
            0 => &self.regular,
            1 => &self.bold,
            2 => &self.italic,
            _ => self.cjk.as_ref().unwrap_or(&self.regular),
        }
    }

    pub(crate) fn width(&self, w: Weight, text: &str, size: f32) -> f32 {
        text.chars()
            .map(|c| self.pick(w, c).1.advance(c, size))
            .sum()
    }
}
