//! Word files (DOCX): the text of every paragraph, and what Word knows about where it sits.
//!
//! Text extraction ([`super::extract`]) only needs the text. A teacher's draft worksheet also
//! needs its structure to be cut into tasks (`prep::draft_review::blocks`): the heading level of a
//! paragraph's style, the automatic numbering Word draws before it (「一、」 is often not in the
//! text at all), the table cell it sits in and the empty paragraphs before it.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};

use image::ImageFormat;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use sha2::{Digest, Sha256};

use crate::text::collapse_ws;

/// Each part of the zip is read up to this many bytes (a zip can inflate without bound).
const MAX_XML_BYTES: u64 = 64 * 1024 * 1024;
/// A picture is read up to this many bytes.
const MAX_PICTURE_BYTES: u64 = 32 * 1024 * 1024;
/// No more pictures are read from a file once this many bytes came out of it for them.
const MAX_PICTURES_BYTES: u64 = 256 * 1024 * 1024;
/// Raised when Word files are read differently, so the platform's are read again
/// ([`super::reread`]).
pub const READER_VERSION: i16 = 1;
/// Word list levels run from 0 to 8.
const LEVELS: usize = 9;

/// One non-empty paragraph of a Word file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Paragraph {
    /// The text, whitespace collapsed (tabs and line breaks become spaces).
    pub text: String,
    /// Outline level, 1 for 標題 1 / Heading 1 and 標題 / Title: from the paragraph's own outline
    /// setting or its style (following `basedOn`).
    pub heading: Option<u8>,
    /// The automatic numbering Word draws before the text, rendered: 「一、」, 「(1)」, 「A.」, 「•」.
    pub label: Option<String>,
    /// `[table, row, cell]`, from 0, in the outermost table the paragraph sits in.
    pub cell: Option<[u32; 3]>,
    /// An empty paragraph outside any table came right before it.
    pub after_blank: bool,
}

impl Paragraph {
    /// The text as Word shows it, the automatic numbering in front: 「一、Warm-up」, 「1. Why …」.
    pub fn shown(&self) -> String {
        match self.label.as_deref() {
            None => self.text.clone(),
            Some(label) if label.ends_with(['、', '，', '．', '：', '）']) => {
                format!("{label}{}", self.text)
            }
            Some(label) => format!("{label} {}", self.text),
        }
    }
}

/// The paragraphs of a DOCX, in document order. `None` when it cannot be read (not a zip, no
/// `word/document.xml`, broken XML). Missing or broken styles and numbering only lose the
/// headings and labels.
pub fn paragraphs(data: &[u8]) -> Option<Vec<Paragraph>> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data)).ok()?;
    let document = part(&mut archive, "word/document.xml", MAX_XML_BYTES).ok()??;
    let styles = part(&mut archive, "word/styles.xml", MAX_XML_BYTES)
        .ok()
        .flatten()
        .and_then(|xml| Styles::parse(&xml))
        .unwrap_or_default();
    let numbering = part(&mut archive, "word/numbering.xml", MAX_XML_BYTES)
        .ok()
        .flatten()
        .and_then(|xml| Numbering::parse(&xml))
        .unwrap_or_default();
    read_document(&document, &styles, &numbering)
}

/// A part of the zip: `Ok(None)` when the file has none.
fn part<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
    limit: u64,
) -> Result<Option<Vec<u8>>, ()> {
    let file = match archive.by_name(name) {
        Ok(file) => file,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(_) => return Err(()),
    };
    let mut bytes = Vec::new();
    if file.take(limit + 1).read_to_end(&mut bytes).is_err() || bytes.len() as u64 > limit {
        return Err(());
    }
    Ok(Some(bytes))
}

// ---------------------------------------------------------------- pictures

/// The share of a picture cut off at its left, top, right and bottom.
pub type Crop = [f32; 4];

/// A picture the body of a DOCX shows.
#[derive(Debug)]
pub struct Picture {
    /// The file as stored: the whole picture, also what the document crops off.
    pub bytes: Vec<u8>,
    /// Its format, by its bytes: png, jpg, webp or gif.
    pub ext: &'static str,
    pub crop: Crop,
}

/// The pictures the body of a DOCX shows that the server can draw (PNG, JPEG, WebP, GIF), in
/// document order: each once, those linked from outside left out. Headers and footers are not
/// read (logos). One is read at a time. None when the file cannot be read.
pub fn pictures(data: &[u8]) -> impl Iterator<Item = Picture> + '_ {
    let mut opened = shown_pictures(data);
    let mut left = MAX_PICTURES_BYTES;
    let mut seen = HashSet::new();
    std::iter::from_fn(move || {
        let (archive, shown) = opened.as_mut()?;
        for (target, crop) in shown {
            let (read, picture) = picture_part(archive, &target);
            left = left.checked_sub(read)?;
            let Some((ext, bytes)) = picture else {
                continue;
            };
            if seen.insert(<[u8; 32]>::from(Sha256::digest(&bytes))) {
                return Some(Picture { bytes, ext, crop });
            }
        }
        None
    })
}

type Shown<'a> = (
    zip::ZipArchive<std::io::Cursor<&'a [u8]>>,
    std::vec::IntoIter<(String, Crop)>,
);

/// The zip, and the parts the document shows as pictures, with how each is first cropped.
fn shown_pictures(data: &[u8]) -> Option<Shown<'_>> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data)).ok()?;
    // Entries that share their data would have it inflated again and again.
    if archive.has_overlapping_files().ok()? {
        return None;
    }
    let document = part(&mut archive, "word/document.xml", MAX_XML_BYTES).ok()??;
    let rels = part(&mut archive, "word/_rels/document.xml.rels", MAX_XML_BYTES).ok()??;
    let targets = targets(&rels)?;
    let mut seen = HashSet::new();
    let shown: Vec<_> = picture_ids(&document)?
        .into_iter()
        .filter_map(|(id, crop)| {
            let target = targets.get(&id)?;
            seen.insert(target).then(|| (target.clone(), crop))
        })
        .collect();
    Some((archive, shown.into_iter()))
}

/// How many bytes were read of a part and, when it is a picture the server can draw, its format
/// and content. A part of another format is not read past its first bytes.
fn picture_part<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
) -> (u64, Option<(&'static str, Vec<u8>)>) {
    const HEAD: u64 = 16;
    let Ok(mut file) = archive.by_name(name) else {
        return (0, None);
    };
    let mut bytes = Vec::new();
    let head = (&mut file).take(HEAD).read_to_end(&mut bytes);
    let ext = match image::guess_format(&bytes) {
        Ok(ImageFormat::Png) => "png",
        Ok(ImageFormat::Jpeg) => "jpg",
        Ok(ImageFormat::WebP) => "webp",
        Ok(ImageFormat::Gif) => "gif",
        _ => return (bytes.len() as u64, None),
    };
    let rest = file
        .take(MAX_PICTURE_BYTES + 1 - HEAD)
        .read_to_end(&mut bytes);
    let read = bytes.len() as u64;
    let whole = head.is_ok() && rest.is_ok() && read <= MAX_PICTURE_BYTES;
    (read, whole.then_some((ext, bytes)))
}

/// The part each relationship of the document points at, by id; external ones are left out.
fn targets(xml: &[u8]) -> Option<HashMap<String, String>> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut out = HashMap::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e) | Event::Empty(e))
                if e.local_name().as_ref() == "Relationship"
                    && attr(&e, "TargetMode").as_deref() != Some("External") =>
            {
                if let (Some(id), Some(target)) = (attr(&e, "Id"), attr(&e, "Target")) {
                    let name = match target.strip_prefix('/') {
                        Some(absolute) => absolute.to_string(),
                        None => format!("word/{target}"),
                    };
                    out.insert(id, name);
                }
            }
            Ok(Event::Eof) => return Some(out),
            Ok(_) => {}
            Err(_) => return None,
        }
        buf.clear();
    }
}

/// The relationship ids of the pictures the document shows (DrawingML and VML) and their crops,
/// in order; those in a tracked deletion are gone.
fn picture_ids(xml: &[u8]) -> Option<Vec<(String, Crop)>> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut out = Vec::new();
    let mut deleted = 0usize;
    // The last `blip` added a picture, which a `srcRect` after it crops.
    let mut cropping = false;
    loop {
        let event = reader.read_event_into(&mut buf);
        match &event {
            Ok(Event::Start(e)) if e.name().as_ref() == "w:del" => deleted += 1,
            Ok(Event::End(e)) if e.name().as_ref() == "w:del" => {
                deleted = deleted.saturating_sub(1)
            }
            Ok(Event::Start(e) | Event::Empty(e)) if deleted == 0 => {
                match e.local_name().as_ref() {
                    "blip" => {
                        let id = attr(e, "r:embed");
                        cropping = id.is_some();
                        out.extend(id.map(|id| (id, Crop::default())));
                    }
                    "srcRect" if cropping => {
                        cropping = false;
                        if let Some((_, crop)) = out.last_mut() {
                            *crop =
                                ["l", "t", "r", "b"].map(|side| share(attr(e, side), 100_000.0));
                        }
                    }
                    "imagedata" => {
                        cropping = false;
                        let crop = ["cropleft", "croptop", "cropright", "cropbottom"]
                            .map(|side| share(attr(e, side), 1.0));
                        out.extend(attr(e, "r:id").map(|id| (id, crop)));
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => return Some(out),
            Ok(_) => {}
            Err(_) => return None,
        }
        buf.clear();
    }
}

/// A crop as Word writes it: in `unit`s of the whole (`25000` of 100000 in DrawingML, `0.25`
/// in VML), as `25%`, or as `16384f` of 65536. A negative one adds a margin and crops nothing.
fn share(value: Option<String>, unit: f32) -> f32 {
    let Some(value) = value else { return 0.0 };
    let (number, unit) = match (value.strip_suffix('%'), value.strip_suffix('f')) {
        (Some(number), _) => (number, 100.0),
        (_, Some(number)) => (number, 65536.0),
        _ => (value.as_str(), unit),
    };
    number
        .trim()
        .parse::<f32>()
        .map_or(0.0, |n| (n / unit).clamp(0.0, 1.0))
}

/// The `name` attribute (`w:val`, `w:styleId`, …), unescaped.
fn attr(e: &BytesStart<'_>, name: &str) -> Option<String> {
    let a = e.try_get_attribute(name).ok()??;
    Some(match quick_xml::escape::unescape(&a.value) {
        Ok(v) => v.into_owned(),
        Err(_) => a.value.into_owned(),
    })
}

fn level_attr(e: &BytesStart<'_>) -> Option<u8> {
    attr(e, "w:val")?.trim().parse().ok()
}

// ---------------------------------------------------------------- styles

#[derive(Debug, Default)]
struct Style {
    name: String,
    based_on: Option<String>,
    outline: Option<u8>,
    num_id: Option<String>,
    ilvl: Option<u8>,
}

/// Paragraph styles by id (`styles.xml`).
#[derive(Debug, Default)]
struct Styles(HashMap<String, Style>);

/// The heading level a built-in style name stands for: Word writes them in English whatever the
/// interface language ("heading 1", "Title"); other editors may write 「標題 1」.
fn heading_name(name: &str) -> Option<u8> {
    let name = name.trim().to_lowercase();
    if name == "title" || name == "標題" {
        return Some(1);
    }
    let rest = name
        .strip_prefix("heading")
        .or_else(|| name.strip_prefix("標題"))?;
    rest.trim()
        .parse::<u8>()
        .ok()
        .filter(|level| (1..=9).contains(level))
}

impl Styles {
    fn parse(xml: &[u8]) -> Option<Self> {
        let mut reader = Reader::from_reader(xml);
        let mut buf = Vec::new();
        let mut styles = HashMap::new();
        let mut current: Option<(String, Style)> = None;
        let mut in_ppr = false;
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => match e.name().as_ref() {
                    "w:style" => {
                        current = attr(&e, "w:styleId").map(|id| (id, Style::default()));
                    }
                    "w:pPr" => in_ppr = current.is_some(),
                    _ => {}
                },
                Ok(Event::Empty(e)) => {
                    if let Some((_, style)) = current.as_mut() {
                        match e.name().as_ref() {
                            "w:name" => style.name = attr(&e, "w:val").unwrap_or_default(),
                            "w:basedOn" => style.based_on = attr(&e, "w:val"),
                            "w:outlineLvl" if in_ppr => style.outline = level_attr(&e),
                            "w:numId" if in_ppr => style.num_id = attr(&e, "w:val"),
                            "w:ilvl" if in_ppr => style.ilvl = level_attr(&e),
                            _ => {}
                        }
                    }
                }
                Ok(Event::End(e)) => match e.name().as_ref() {
                    "w:style" => {
                        if let Some((id, style)) = current.take() {
                            styles.insert(id, style);
                        }
                    }
                    "w:pPr" => in_ppr = false,
                    _ => {}
                },
                Ok(Event::Eof) => break,
                Ok(_) => {}
                Err(_) => return None,
            }
            buf.clear();
        }
        Some(Self(styles))
    }

    /// The style and the ones it is based on, nearest first (a cycle stops after ten).
    fn chain<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Style> + 'a {
        let mut next = Some(id);
        std::iter::from_fn(move || {
            let style = self.0.get(next?)?;
            next = style.based_on.as_deref();
            Some(style)
        })
        .take(10)
    }

    fn heading(&self, id: &str) -> Option<u8> {
        for style in self.chain(id) {
            if let Some(level) = style.outline {
                return (level < 9).then_some(level + 1);
            }
            if let Some(level) = heading_name(&style.name) {
                return Some(level);
            }
        }
        None
    }

    fn numbering(&self, id: &str) -> Option<(String, Option<u8>)> {
        self.chain(id)
            .find_map(|style| Some((style.num_id.clone()?, style.ilvl)))
    }
}

// ---------------------------------------------------------------- numbering

#[derive(Debug, Clone)]
struct Level {
    start: i64,
    format: String,
    text: String,
}

impl Default for Level {
    fn default() -> Self {
        Self {
            start: 1,
            format: "decimal".into(),
            text: String::new(),
        }
    }
}

#[derive(Debug, Default)]
struct Num {
    abstract_id: String,
    /// `(level, start)` from `w:lvlOverride/w:startOverride`: the list restarts there.
    restarts: Vec<(usize, i64)>,
}

/// List definitions (`numbering.xml`).
#[derive(Debug, Default)]
struct Numbering {
    abstracts: HashMap<String, [Option<Level>; LEVELS]>,
    nums: HashMap<String, Num>,
}

/// Where numbering stands while the document is read. Lists that share a definition count on
/// together, the way Word numbers them, until a `startOverride` restarts them.
#[derive(Debug, Default)]
struct Counters {
    values: HashMap<String, [Option<i64>; LEVELS]>,
    started: HashSet<String>,
}

impl Numbering {
    fn parse(xml: &[u8]) -> Option<Self> {
        let mut reader = Reader::from_reader(xml);
        let mut buf = Vec::new();
        let mut out = Self::default();
        let mut abstract_id: Option<String> = None;
        let mut level: Option<(usize, Level)> = None;
        let mut num: Option<(String, Num)> = None;
        let mut override_level: Option<usize> = None;
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => match e.name().as_ref() {
                    "w:abstractNum" => abstract_id = attr(&e, "w:abstractNumId"),
                    "w:lvl" if abstract_id.is_some() && num.is_none() => {
                        level = attr(&e, "w:ilvl")
                            .and_then(|l| l.trim().parse::<usize>().ok())
                            .filter(|l| *l < LEVELS)
                            .map(|l| (l, Level::default()));
                    }
                    "w:num" => num = attr(&e, "w:numId").map(|id| (id, Num::default())),
                    "w:lvlOverride" => {
                        override_level = attr(&e, "w:ilvl").and_then(|l| l.trim().parse().ok());
                    }
                    _ => {}
                },
                Ok(Event::Empty(e)) => match e.name().as_ref() {
                    "w:start" => {
                        if let (Some((_, l)), Some(v)) = (level.as_mut(), attr(&e, "w:val")) {
                            l.start = v.trim().parse().unwrap_or(1);
                        }
                    }
                    "w:numFmt" => {
                        if let (Some((_, l)), Some(v)) = (level.as_mut(), attr(&e, "w:val")) {
                            l.format = v;
                        }
                    }
                    "w:lvlText" => {
                        if let Some((_, l)) = level.as_mut() {
                            l.text = attr(&e, "w:val").unwrap_or_default();
                        }
                    }
                    "w:abstractNumId" => {
                        if let (Some((_, n)), Some(v)) = (num.as_mut(), attr(&e, "w:val")) {
                            n.abstract_id = v;
                        }
                    }
                    "w:startOverride" => {
                        if let (Some((_, n)), Some(l), Some(v)) =
                            (num.as_mut(), override_level, attr(&e, "w:val"))
                        {
                            if l < LEVELS {
                                n.restarts.push((l, v.trim().parse().unwrap_or(1)));
                            }
                        }
                    }
                    _ => {}
                },
                Ok(Event::End(e)) => match e.name().as_ref() {
                    "w:lvl" => {
                        if let (Some(id), Some((l, lvl))) = (abstract_id.as_ref(), level.take()) {
                            out.abstracts.entry(id.clone()).or_default()[l] = Some(lvl);
                        }
                    }
                    "w:abstractNum" => abstract_id = None,
                    "w:num" => {
                        if let Some((id, n)) = num.take() {
                            out.nums.insert(id, n);
                        }
                    }
                    "w:lvlOverride" => override_level = None,
                    _ => {}
                },
                Ok(Event::Eof) => break,
                Ok(_) => {}
                Err(_) => return None,
            }
            buf.clear();
        }
        Some(out)
    }

    /// Counts the paragraph in list `num_id` at `ilvl` and renders its label.
    fn label(&self, counters: &mut Counters, num_id: &str, ilvl: u8) -> Option<String> {
        let num = self.nums.get(num_id)?;
        let levels = self.abstracts.get(&num.abstract_id)?;
        let ilvl = usize::from(ilvl).min(LEVELS - 1);
        let level = levels[ilvl].as_ref()?;
        let values = counters
            .values
            .entry(num.abstract_id.clone())
            .or_insert([None; LEVELS]);
        if counters.started.insert(num_id.to_string()) {
            for &(l, start) in &num.restarts {
                values[l] = Some(start - 1);
            }
        }
        values[ilvl] = Some(values[ilvl].map_or(level.start, |n| n + 1));
        for value in values.iter_mut().skip(ilvl + 1) {
            *value = None;
        }
        if level.format == "bullet" {
            return Some("•".into());
        }
        let mut out = String::new();
        let mut chars = level.text.chars().peekable();
        while let Some(c) = chars.next() {
            let placeholder = (c == '%')
                .then(|| chars.peek().and_then(|d| d.to_digit(10)))
                .flatten()
                .filter(|d| (1..=LEVELS as u32).contains(d));
            let Some(d) = placeholder else {
                out.push(c);
                continue;
            };
            chars.next();
            let k = d as usize - 1;
            let (start, format) = levels[k]
                .as_ref()
                .map_or((1, "decimal"), |l| (l.start, l.format.as_str()));
            out.push_str(&format_number(values[k].unwrap_or(start), format));
        }
        let out = out.trim().to_string();
        (!out.is_empty()).then_some(out)
    }
}

fn chinese_number(n: i64, digits: &[char; 10], ten: char) -> Option<String> {
    let digit = |d: i64| digits[d as usize];
    Some(match n {
        1..=9 => digit(n).to_string(),
        10 => ten.to_string(),
        11..=19 => format!("{ten}{}", digit(n - 10)),
        20..=99 if n % 10 == 0 => format!("{}{ten}", digit(n / 10)),
        20..=99 => format!("{}{ten}{}", digit(n / 10), digit(n % 10)),
        _ => return None,
    })
}

fn roman(mut n: i64) -> String {
    const PARTS: [(i64, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for (value, part) in PARTS {
        while n >= value {
            out.push_str(part);
            n -= value;
        }
    }
    out
}

/// A list number in Word's `numFmt`; formats this does not know are written as digits.
fn format_number(n: i64, format: &str) -> String {
    const HAN: [char; 10] = ['〇', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
    const LEGAL: [char; 10] = ['零', '壹', '貳', '參', '肆', '伍', '陸', '柒', '捌', '玖'];
    let nth = |list: &str| {
        usize::try_from(n - 1)
            .ok()
            .and_then(|i| list.chars().nth(i))
            .map(String::from)
    };
    let shifted = |base: u32| {
        u32::try_from(n - 1)
            .ok()
            .filter(|i| *i < 20)
            .and_then(|i| char::from_u32(base + i))
            .map(String::from)
    };
    let rendered = match format {
        "none" => Some(String::new()),
        "upperLetter" | "lowerLetter" if n >= 1 => {
            let letter = char::from(b'A' + ((n - 1) % 26) as u8);
            let text = letter.to_string().repeat(((n - 1) / 26 + 1) as usize);
            Some(if format == "lowerLetter" {
                text.to_lowercase()
            } else {
                text
            })
        }
        "upperRoman" if (1..4000).contains(&n) => Some(roman(n)),
        "lowerRoman" if (1..4000).contains(&n) => Some(roman(n).to_lowercase()),
        "decimalZero" => Some(format!("{n:02}")),
        "decimalFullWidth" | "decimalFullWidth2" => Some(
            n.to_string()
                .chars()
                .map(|c| {
                    c.to_digit(10)
                        .and_then(|d| char::from_u32(0xFF10 + d))
                        .unwrap_or(c)
                })
                .collect(),
        ),
        "decimalEnclosedCircle" | "decimalEnclosedCircleChinese" => shifted(0x2460),
        "decimalEnclosedParen" => shifted(0x2474),
        "ideographTraditional" => nth("甲乙丙丁戊己庚辛壬癸"),
        "ideographZodiac" => nth("子丑寅卯辰巳午未申酉戌亥"),
        "ideographLegalTraditional" => chinese_number(n, &LEGAL, '拾'),
        f if f.starts_with("taiwaneseCounting")
            || f.starts_with("chineseCounting")
            || f == "japaneseCounting" =>
        {
            chinese_number(n, &HAN, '十')
        }
        _ => None,
    };
    rendered.unwrap_or_else(|| n.to_string())
}

// ---------------------------------------------------------------- document

#[derive(Debug, Default)]
struct Open {
    text: String,
    /// The underlined runs read last, not yet in `text`: together they may be a gap.
    stretch: String,
    /// The run being read is underlined.
    underlined: bool,
    /// The text so far ends with a gap.
    after_gap: bool,
    style: Option<String>,
    num_id: Option<String>,
    ilvl: Option<u8>,
    outline: Option<u8>,
    cell: Option<[u32; 3]>,
}

/// A space in a gap: any white space, and the symbol-font space some papers draw gaps with.
fn blank_in_gap(c: char) -> bool {
    c.is_whitespace() || c == '\u{F020}'
}

/// The gap an underlined stretch stands for: spaces alone (two or more, or a wide one), or a
/// question number with space beside it.
fn gap_of(stretch: &str) -> Option<String> {
    if stretch.chars().all(blank_in_gap) {
        let wide = stretch.contains(['\u{3000}', '\u{F020}', '\t']);
        return (wide || stretch.chars().count() >= 2).then(|| "______".to_string());
    }
    let number = stretch.trim_matches(blank_in_gap);
    let is_number = number.len() <= 3 && number.chars().all(|c| c.is_ascii_digit());
    (is_number && number.len() < stretch.len()).then(|| format!("__{number}__"))
}

impl Open {
    fn push(&mut self, text: &str) {
        if self.underlined {
            self.stretch.push_str(text);
            return;
        }
        self.close_stretch();
        self.add(text);
    }

    /// Writes the underlined stretch: a gap as underscores, anything else as it is.
    fn close_stretch(&mut self) {
        if self.stretch.is_empty() {
            return;
        }
        let stretch = std::mem::take(&mut self.stretch);
        match gap_of(&stretch) {
            Some(gap) => {
                if self.text.ends_with(char::is_alphanumeric) {
                    self.text.push(' ');
                }
                self.text.push_str(&gap);
                self.after_gap = true;
            }
            None => self.add(&stretch),
        }
    }

    fn add(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        // A space between a gap and a word, not before a punctuation mark.
        if std::mem::take(&mut self.after_gap) && text.starts_with(char::is_alphanumeric) {
            self.text.push(' ');
        }
        self.text.push_str(text);
    }
}

/// The arrow a Wingdings symbol draws.
fn arrow(e: &BytesStart<'_>) -> Option<&'static str> {
    if !attr(e, "w:font")?.starts_with("Wingdings") {
        return None;
    }
    match attr(e, "w:char")?.to_ascii_uppercase().as_str() {
        "F0DF" => Some("←"),
        "F0E0" => Some("→"),
        "F0E1" => Some("↑"),
        "F0E2" => Some("↓"),
        _ => None,
    }
}

/// Every non-empty `w:p` (body paragraphs, table cells, text boxes), in document order. Tabs
/// and line breaks inside a paragraph become spaces; deleted (tracked) text is skipped.
fn read_document(xml: &[u8], styles: &Styles, numbering: &Numbering) -> Option<Vec<Paragraph>> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut out = Vec::new();
    // Paragraphs can nest (a text box inside a paragraph): keep a stack.
    let mut stack: Vec<Open> = Vec::new();
    let mut in_text = false;
    // Inside the innermost paragraph's own properties, but not the old ones of a tracked change.
    let mut in_ppr = false;
    let mut in_change = 0usize;
    // Inside a run's own properties, not the old ones of a tracked change.
    let mut in_rpr = false;
    let mut in_rpr_change = 0usize;
    // Inside a tracked deletion, whose tabs and symbols are gone too.
    let mut deleted = 0usize;
    let mut table_depth = 0usize;
    let mut tables = 0u32;
    let mut cell = [0u32; 3];
    let mut blank = false;
    let mut counters = Counters::default();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                "w:p" => stack.push(Open {
                    cell: (table_depth > 0).then_some(cell),
                    ..Open::default()
                }),
                "w:t" => in_text = true,
                "w:r" => {
                    if let Some(current) = stack.last_mut() {
                        current.underlined = false;
                    }
                }
                "w:rPr" => in_rpr = !in_ppr && in_rpr_change == 0,
                "w:rPrChange" => in_rpr_change += 1,
                "w:del" => deleted += 1,
                "w:pPr" => in_ppr = !stack.is_empty() && in_change == 0,
                "w:pPrChange" => in_change += 1,
                "w:tbl" => {
                    table_depth += 1;
                    if table_depth == 1 {
                        // Row and cell count up from here: the first `w:tr` makes row 0.
                        cell = [tables, u32::MAX, u32::MAX];
                        tables += 1;
                    }
                }
                "w:tr" if table_depth == 1 => {
                    cell[1] = cell[1].wrapping_add(1);
                    cell[2] = u32::MAX;
                }
                "w:tc" if table_depth == 1 => cell[2] = cell[2].wrapping_add(1),
                _ => {}
            },
            Ok(Event::Empty(e)) => match e.name().as_ref() {
                "w:tab" | "w:br" | "w:cr" | "w:sym" if deleted > 0 => {}
                // A tab makes an underlined gap wide.
                "w:tab" | "w:br" | "w:cr" => {
                    if let Some(current) = stack.last_mut() {
                        let tab = e.name().as_ref() == "w:tab";
                        current.push(if tab { "\t" } else { " " });
                    }
                }
                "w:u" if in_rpr && in_rpr_change == 0 => {
                    if let Some(current) = stack.last_mut() {
                        let kind = attr(&e, "w:val");
                        current.underlined = !matches!(kind.as_deref(), Some("none" | "0"));
                    }
                }
                "w:sym" => {
                    if let (Some(current), Some(arrow)) = (stack.last_mut(), arrow(&e)) {
                        current.push(arrow);
                    }
                }
                "w:p" => {
                    if table_depth == 0 && stack.is_empty() {
                        blank = true;
                    }
                }
                name if in_ppr => {
                    if let Some(current) = stack.last_mut() {
                        match name {
                            "w:pStyle" => current.style = attr(&e, "w:val"),
                            "w:numId" => current.num_id = attr(&e, "w:val"),
                            "w:ilvl" => current.ilvl = level_attr(&e),
                            "w:outlineLvl" => current.outline = level_attr(&e),
                            _ => {}
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::End(e)) => match e.name().as_ref() {
                "w:p" => {
                    if let Some(open) = stack.pop() {
                        let paragraph = finish(open, styles, numbering, &mut counters, &mut blank);
                        match paragraph {
                            Some(p) => out.push(p),
                            None if table_depth == 0 && stack.is_empty() => blank = true,
                            None => {}
                        }
                    }
                }
                "w:t" => in_text = false,
                "w:rPr" if in_rpr_change == 0 => in_rpr = false,
                "w:rPrChange" => in_rpr_change = in_rpr_change.saturating_sub(1),
                "w:del" => deleted = deleted.saturating_sub(1),
                "w:pPr" => in_ppr = false,
                "w:pPrChange" => in_change = in_change.saturating_sub(1),
                "w:tbl" => table_depth = table_depth.saturating_sub(1),
                _ => {}
            },
            Ok(Event::Text(t)) if in_text => {
                if let Some(current) = stack.last_mut() {
                    current.push(&t);
                }
            }
            Ok(Event::GeneralRef(r)) if in_text => {
                let name: String = r.to_string();
                let resolved = match r.resolve_char_ref() {
                    Ok(Some(c)) => Some(c.to_string()),
                    _ => quick_xml::escape::resolve_xml_entity(&name).map(str::to_string),
                };
                if let (Some(current), Some(text)) = (stack.last_mut(), resolved) {
                    current.push(&text);
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => return None,
        }
        buf.clear();
    }
    Some(out)
}

/// The finished paragraph, `None` when it has no text. An empty numbered paragraph still counts
/// in its list, as Word draws a number for it.
fn finish(
    mut open: Open,
    styles: &Styles,
    numbering: &Numbering,
    counters: &mut Counters,
    blank: &mut bool,
) -> Option<Paragraph> {
    open.close_stretch();
    let style = open.style.as_deref();
    let heading = match open.outline {
        Some(level) => (level < 9).then_some(level + 1),
        None => style.and_then(|s| styles.heading(s)),
    };
    let (num_id, ilvl) = match open.num_id {
        Some(id) => (Some(id), open.ilvl),
        None => match style.and_then(|s| styles.numbering(s)) {
            Some((id, style_ilvl)) => (Some(id), open.ilvl.or(style_ilvl)),
            None => (None, open.ilvl),
        },
    };
    let label = num_id
        .filter(|id| id != "0")
        .and_then(|id| numbering.label(counters, &id, ilvl.unwrap_or(0)));
    let text = collapse_ws(&open.text.replace('\u{F020}', " "));
    if text.is_empty() {
        return None;
    }
    Some(Paragraph {
        text,
        heading,
        label,
        cell: open.cell,
        after_blank: std::mem::take(blank),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn texts(xml: &str) -> Vec<String> {
        read_document(xml.as_bytes(), &Styles::default(), &Numbering::default())
            .unwrap()
            .into_iter()
            .map(|p| p.text)
            .collect()
    }

    #[test]
    fn paragraphs_keep_order_entities_and_skip_deleted_text() {
        let xml = r#"<?xml version="1.0"?><w:document xmlns:w="x"><w:body>
            <w:p><w:r><w:t>Tom &amp; Jerry</w:t></w:r><w:r><w:tab/><w:t xml:space="preserve"> ran&#x21;</w:t></w:r></w:p>
            <w:p></w:p>
            <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Cell one</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
            <w:p><w:r><w:t>Line</w:t><w:br/><w:t>two</w:t></w:r><w:del><w:r><w:delText>gone</w:delText></w:r></w:del></w:p>
        </w:body></w:document>"#;
        assert_eq!(texts(xml), ["Tom & Jerry ran!", "Cell one", "Line two"]);
        assert!(paragraphs(b"PK\x03\x04 not a zip").is_none());
    }

    const STYLES: &str = r#"<w:styles xmlns:w="x">
        <w:style w:type="paragraph" w:default="1" w:styleId="a"><w:name w:val="Normal"/></w:style>
        <w:style w:type="paragraph" w:styleId="1"><w:name w:val="heading 1"/><w:basedOn w:val="a"/>
          <w:pPr><w:outlineLvl w:val="0"/></w:pPr></w:style>
        <w:style w:type="paragraph" w:styleId="Mine"><w:name w:val="My section"/><w:basedOn w:val="2"/></w:style>
        <w:style w:type="paragraph" w:styleId="2"><w:name w:val="heading 2"/></w:style>
        <w:style w:type="paragraph" w:styleId="Q"><w:name w:val="Question"/>
          <w:pPr><w:numPr><w:numId w:val="2"/></w:numPr></w:pPr></w:style>
    </w:styles>"#;

    const NUMBERING: &str = r#"<w:numbering xmlns:w="x">
        <w:abstractNum w:abstractNumId="0">
          <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="taiwaneseCountingThousand"/><w:lvlText w:val="%1、"/></w:lvl>
          <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="taiwaneseCountingThousand"/><w:lvlText w:val="(%2)"/></w:lvl>
        </w:abstractNum>
        <w:abstractNum w:abstractNumId="1">
          <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl>
        </w:abstractNum>
        <w:abstractNum w:abstractNumId="2">
          <w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/><w:lvlText w:val="&#xF0B7;"/></w:lvl>
        </w:abstractNum>
        <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
        <w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>
        <w:num w:numId="3"><w:abstractNumId w:val="1"/>
          <w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/></w:lvlOverride></w:num>
        <w:num w:numId="4"><w:abstractNumId w:val="2"/></w:num>
    </w:numbering>"#;

    fn p(props: &str, text: &str) -> String {
        format!("<w:p><w:pPr>{props}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>")
    }

    fn numbered(num: u32, ilvl: u32) -> String {
        format!("<w:numPr><w:ilvl w:val=\"{ilvl}\"/><w:numId w:val=\"{num}\"/></w:numPr>")
    }

    #[test]
    fn headings_numbering_tables_and_blank_lines_are_read() {
        let body = [
            p(r#"<w:pStyle w:val="1"/>"#, "Lesson 3 Worksheet"),
            "<w:p/>".to_string(),
            p(&numbered(1, 0), "Warm-up"),
            p(r#"<w:pStyle w:val="Q"/>"#, "What do you see?"),
            p(r#"<w:pStyle w:val="Q"/>"#, "Who is in it?"),
            p(&numbered(1, 1), "Pair work"),
            "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr></w:p>"
                .to_string(),
            p(&numbered(1, 0), "Reading"),
            p(&numbered(1, 1), "Read the story"),
            p(&numbered(3, 0), "First question"),
            p(&numbered(4, 0), "A bullet"),
            p(r#"<w:pStyle w:val="Mine"/>"#, "My own heading style"),
            p(r#"<w:pStyle w:val="1"/><w:outlineLvl w:val="9"/>"#, "Not a heading after all"),
            p(
                r#"<w:pStyle w:val="Q"/><w:pPrChange><w:pPr><w:pStyle w:val="1"/></w:pPr></w:pPrChange>"#,
                "Changed style",
            ),
            "<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Who</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Why</w:t></w:r></w:p></w:tc></w:tr>\
             <w:tr><w:tc><w:p/></w:tc><w:tc><w:p><w:r><w:t>Because</w:t></w:r></w:p>\
             <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Nested</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:tc></w:tr></w:tbl>"
                .to_string(),
            "<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Second table</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"
                .to_string(),
        ]
        .concat();
        let xml = format!("<w:document xmlns:w=\"x\"><w:body>{body}</w:body></w:document>");
        let styles = Styles::parse(STYLES.as_bytes()).unwrap();
        let numbering = Numbering::parse(NUMBERING.as_bytes()).unwrap();
        let got = read_document(xml.as_bytes(), &styles, &numbering).unwrap();
        let shown: Vec<_> = got.iter().map(Paragraph::shown).collect();
        assert_eq!(
            shown,
            [
                "Lesson 3 Worksheet",
                "一、Warm-up",
                "1. What do you see?",
                "2. Who is in it?",
                "(一) Pair work",
                // The empty 二、 still counts.
                "三、Reading",
                "(一) Read the story",
                "1. First question",
                "• A bullet",
                "My own heading style",
                "Not a heading after all",
                "2. Changed style",
                "Who",
                "Why",
                "Because",
                "Nested",
                "Second table",
            ]
        );
        let headings: Vec<_> = got.iter().map(|p| p.heading).collect();
        assert_eq!(headings[0], Some(1));
        assert_eq!(headings[9], Some(2));
        assert_eq!(headings[10], None);
        assert_eq!(headings[11], None);
        assert!(got[1].after_blank && !got[0].after_blank && !got[2].after_blank);
        let cells: Vec<_> = got[12..].iter().map(|p| p.cell).collect();
        assert_eq!(
            cells,
            [
                Some([0, 0, 0]),
                Some([0, 0, 1]),
                Some([0, 1, 1]),
                Some([0, 1, 1]),
                Some([1, 0, 0])
            ]
        );
        assert!(got[..12].iter().all(|p| p.cell.is_none()));
    }

    /// A DOCX of just the body, the relationships of the document and the media files.
    fn with_pictures(body: &str, rels: &str, media: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let document = format!("<w:document><w:body>{body}</w:body></w:document>");
        let rels = format!("<Relationships>{rels}</Relationships>");
        let parts = [
            ("word/document.xml", document.as_bytes()),
            ("word/_rels/document.xml.rels", rels.as_bytes()),
        ];
        for (name, bytes) in parts.iter().chain(media) {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut zip, bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn the_pictures_of_the_body_come_once_each_in_document_order() {
        let drawing = |id: &str| format!("<w:drawing><a:blip r:embed=\"{id}\"/></w:drawing>");
        let body = [
            drawing("second"),
            // Word writes a picture twice, for new and old readers.
            format!(
                "<mc:AlternateContent><mc:Choice>{}</mc:Choice>\
                 <mc:Fallback><v:imagedata r:id=\"first\"/></mc:Fallback></mc:AlternateContent>",
                drawing("first")
            ),
            drawing("second"),
            drawing("same"),
            drawing("linked"),
            drawing("missing"),
            format!("<w:del>{}</w:del>", drawing("deleted")),
            "<v:shape><v:imagedata r:id=\"old\"></v:imagedata></v:shape>".to_string(),
        ]
        .concat();
        let rel =
            |id: &str, target: &str| format!("<Relationship Id=\"{id}\" Target=\"{target}\"/>");
        let rels = [
            rel("first", "media/image1.png"),
            rel("second", "/word/media/image2.png"),
            rel("same", "media/image3.png"),
            "<Relationship Id=\"linked\" Target=\"media/image4.png\" TargetMode=\"External\"/>"
                .to_string(),
            rel("missing", "media/none.png"),
            rel("deleted", "media/image4.png"),
            rel("old", "media/image5.wmf"),
        ]
        .concat();
        let file = with_pictures(
            &body,
            &rels,
            &[
                ("word/media/image1.png", &png("one")),
                ("word/media/image2.png", &png("two")),
                ("word/media/image3.png", &png("one")),
                ("word/media/image4.png", &png("four")),
                ("word/media/image5.wmf", &png("old")),
            ],
        );
        assert_eq!(files(&file), [png("two"), png("one"), png("old")]);
        assert!(files(b"not a zip").is_empty());
        let broken = with_pictures("<w:p></w:r>", &rels, &[]);
        assert!(files(&broken).is_empty());
    }

    #[test]
    fn a_picture_comes_with_its_crop_and_only_in_a_format_the_server_draws() {
        let body = "<a:blip r:embed=\"emf\"/>\
                    <pic:blipFill><a:blip r:embed=\"cut\"><a:extLst/></a:blip>\
                    <a:srcRect l=\"25000\" b=\"10%\" r=\"-5000\"/></pic:blipFill>\
                    <v:imagedata r:id=\"old\" croptop=\"16384f\" cropright=\"0.5\"/>";
        let rels: String = ["emf", "cut", "old"]
            .map(|id| format!("<Relationship Id=\"{id}\" Target=\"media/{id}\"/>"))
            .concat();
        let file = with_pictures(
            body,
            &rels,
            &[
                ("word/media/emf", b"\x01\x00\x00\x00 a drawing"),
                ("word/media/cut", &png("cut")),
                ("word/media/old", &png("old")),
            ],
        );
        let got: Vec<_> = pictures(&file).map(|p| (p.ext, p.crop)).collect();
        assert_eq!(
            got,
            [
                ("png", [0.25, 0.0, 0.0, 0.1]),
                ("png", [0.0, 0.25, 0.5, 0.0])
            ]
        );
    }

    #[test]
    fn a_zip_whose_entries_share_their_data_gives_no_pictures() {
        let rels = "<Relationship Id=\"a\" Target=\"media/a.png\"/>";
        let file = with_pictures(
            "<a:blip r:embed=\"a\"/>",
            rels,
            &[("word/media/a.png", &png("a"))],
        );
        assert_eq!(files(&file).len(), 1);
        let mut zip = zip::ZipWriter::new_append(std::io::Cursor::new(file)).unwrap();
        zip.shallow_copy_file("word/media/a.png", "word/media/b.png")
            .unwrap();
        assert!(files(&zip.finish().unwrap().into_inner()).is_empty());
    }

    /// Bytes that pass for a PNG; nothing here decodes them.
    fn png(name: &str) -> Vec<u8> {
        [b"\x89PNG\r\n\x1a\n".as_slice(), name.as_bytes()].concat()
    }

    fn files(data: &[u8]) -> Vec<Vec<u8>> {
        pictures(data).map(|p| p.bytes).collect()
    }

    #[test]
    fn list_numbers_follow_word_formats() {
        assert_eq!(format_number(3, "decimal"), "3");
        assert_eq!(format_number(12, "taiwaneseCountingThousand"), "十二");
        assert_eq!(format_number(20, "chineseCounting"), "二十");
        assert_eq!(format_number(23, "taiwaneseCounting"), "二十三");
        assert_eq!(format_number(2, "ideographLegalTraditional"), "貳");
        assert_eq!(format_number(3, "ideographTraditional"), "丙");
        assert_eq!(format_number(4, "upperRoman"), "IV");
        assert_eq!(format_number(28, "upperLetter"), "BB");
        assert_eq!(format_number(2, "lowerLetter"), "b");
        assert_eq!(format_number(1, "decimalEnclosedCircle"), "①");
        assert_eq!(format_number(12, "decimalFullWidth"), "１２");
        assert_eq!(format_number(7, "somethingNew"), "7");
        assert_eq!(heading_name("Heading 3"), Some(3));
        assert_eq!(heading_name("標題 2"), Some(2));
        assert_eq!(heading_name("Title"), Some(1));
        assert_eq!(heading_name("Normal"), None);
    }

    fn run(text: &str) -> String {
        format!("<w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r>")
    }

    fn underlined(text: &str) -> String {
        format!("<w:r><w:rPr><w:u w:val=\"single\"/></w:rPr><w:t xml:space=\"preserve\">{text}</w:t></w:r>")
    }

    #[test]
    fn underlined_spaces_and_numbers_are_gaps() {
        let p = |runs: &[String]| format!("<w:p>{}</w:p>", runs.concat());
        let wide = "\u{3000}";
        let symbol = underlined("\u{F020}");
        let body = [
            p(&[run("using"), underlined(&wide.repeat(5)), run("to draw")]),
            p(&[run("We"), symbol.clone(), symbol, run(", then left")]),
            p(&[run("idea that "), underlined(wide), underlined("21"), underlined(wide), run(" spread")]),
            p(&[run("almost, "), underlined("  11  "), run(", touching")]),
            p(&[run("a"), underlined(" "), run("b\u{F020}c")]),
            p(&[underlined("see"), underlined("  "), underlined("the sea")]),
            p(&[underlined("1996"), run(" "), underlined("7")]),
            p(&[
                run("one "),
                "<w:r><w:tab/></w:r>".into(),
                "<w:r><w:rPr><w:u w:val=\"single\"/></w:rPr><w:tab/></w:r>".into(),
                "<w:r><w:rPr><w:u w:val=\"none\"/><w:rPrChange><w:rPr><w:u w:val=\"single\"/></w:rPr></w:rPrChange></w:rPr><w:t xml:space=\"preserve\">  </w:t></w:r>".into(),
                run("end"),
            ]),
            p(&[
                run("stone "),
                "<w:r><w:sym w:font=\"Wingdings\" w:char=\"F0E0\"/></w:r>".into(),
                run(" iron"),
                "<w:del><w:r><w:rPr><w:u w:val=\"single\"/></w:rPr><w:tab/><w:sym w:font=\"Wingdings\" w:char=\"F0E0\"/></w:r></w:del>".into(),
                "<w:r><w:sym w:font=\"Symbol\" w:char=\"F0E0\"/></w:r>".into(),
            ]),
        ];
        let xml = format!(
            "<w:document><w:body>{}</w:body></w:document>",
            body.concat()
        );
        assert_eq!(
            texts(&xml),
            [
                "using ______ to draw",
                "We ______, then left",
                "idea that __21__ spread",
                "almost, __11__, touching",
                "a b c",
                "see the sea",
                "1996 7",
                "one ______ end",
                "stone → iron",
            ]
        );
    }
}
