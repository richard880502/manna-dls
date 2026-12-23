mod docx;
mod pdf;
use super::*;
use crate::worksheet::assemble::{SheetSupport, SheetWord};
use crate::worksheet::{Level, ScaffoldType, SupportKind};

fn sheet(audience: Audience) -> Sheet {
    let teacher = audience == Audience::Teacher;
    Sheet {
        title: "The Umbrella Stand: Worksheet".into(),
        level: Level::Standard,
        audience,
        version_code: None,
        tiering_note: None,
        design_reason: None,
        objectives: vec!["I can explain why Mrs. Lin started the stand.".into()],
        blocks: vec![SheetBlock {
            id: "b1".into(),
            kind: BlockKind::Activity,
            label: "A".into(),
            title: "Paragraph 1: Find".into(),
            instructions: "Read paragraph 1 again, then answer.".into(),
            steps: vec!["Read on your own.".into(), "Check with a partner.".into()],
            steps_lead: crate::worksheet::assemble::STEPS_LEAD.into(),
            vocabulary: vec![SheetWord { word: "stand".into(), level: Some(1), pos: "n.".into(), definition: "a small table".into(), task_word: false }],
            supports: vec![SheetSupport { words: Vec::new(), kind_type: ScaffoldType::Verbal, kind: "句型框架".into(), heading: "Sentence frames".into(), content: "She started it because ___.".into(), layout: None, added: None }],
            items: (1..=30)
                .map(|no| SheetItem {
                    id: format!("b1-i{no}"),
                    no,
                    answer_format: Some(if no % 3 == 0 { FMT_TABLE.to_string() } else { "簡答題".to_string() }),
                    prompt: format!("Question {no}: why did the neighbours laugh at the idea of a free umbrella stand outside the station on rainy mornings?"),
                    options: if no == 2 { vec!["Yes".into(), "No".into()] } else { vec![] },
                    lines: 3,
                    table: (no % 3 == 0).then(|| SheetTable {
                        columns: match no {
                            3 => vec!["Who?".into(), "What happened?".into(), "Why?".into()],
                            6 => vec![String::new(), "Path A".into(), "Path B".into()],
                            _ => vec![String::new(); 2],
                        },
                        rows: 3,
                        row_labels: if no == 6 { vec!["Claim".into(), "Supporting detail".into(), String::new()] } else { Vec::new() },
                    }),
                    answer: teacher.then(|| "Because they thought every umbrella would be gone.".to_string()),
                    evidence: teacher.then(|| "They were sure every umbrella would be gone.".to_string()),
                    bloom: None,
                    hint: None,
                    frame: None,
                    start: Vec::new(),
                    share: None,
                    support: None,
                    scoring: None,
                    organizer: None,
                    added: Vec::new(),
                })
                .collect(),
            teacher_notes: teacher.then(|| "先找出關鍵句再推論。".to_string()),
            bloom_summary: None,
            images: Vec::new(),
            original_text: vec![],
            glosses: vec![],
        }],
        end_words: Vec::new(),
        overlay: None,
        last_page: None,
        end_text: None,
    }
}

fn document(bytes: Vec<u8>) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml)
        .unwrap();
    xml
}

/// A JPEG of `w`×`h`, as the server stores pictures.
fn jpeg(w: u32, h: u32) -> Vec<u8> {
    let png = {
        let image = image::RgbImage::from_pixel(w, h, image::Rgb([200, 120, 40]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    };
    crate::worksheet::images::normalize(&png).unwrap().bytes
}

fn picture(image_id: Option<i64>, teacher: bool) -> SheetImage {
    SheetImage {
        slot_id: format!("b1-p{}", image_id.unwrap_or(9)),
        status: if image_id.is_some() { "done" } else { "failed" }.into(),
        image_id,
        width: image_id.map(|_| 300),
        height: image_id.map(|_| 200),
        alt: "A girl & an umbrella".into(),
        caption: "Look at the umbrella.".into(),
        ai_generated: image_id.is_some(),
        purpose: teacher.then(|| "幫助學生想像情境".to_string()),
        message: None,
    }
}

fn with_pictures(audience: Audience) -> Sheet {
    let teacher = audience == Audience::Teacher;
    let mut s = sheet(audience);
    s.blocks[0].images = vec![picture(Some(7), teacher), picture(None, teacher)];
    s
}

// ------------------------------------------------------------ Key Vocabulary

fn vocab_content(
    lang: crate::worksheet::VocabLang,
    with_academic: bool,
    with_content: bool,
) -> crate::worksheet::Content {
    use crate::worksheet::{Block, BlockKind, Content, Vocab};
    let mut vocabulary = Vec::new();
    if with_content {
        vocabulary.push(Vocab {
            word: "umbrella".into(),
            level: Some(2),
            pos: "n.".into(),
            definition: "a thing that keeps rain off you".into(),
            meaning_zh: "雨傘".into(),
            ..Vocab::default()
        });
        vocabulary.push(Vocab {
            word: "trust".into(),
            level: Some(3),
            pos: "v.".into(),
            definition: "to believe someone is honest".into(),
            // no Chinese yet: the English one is printed in its place
            ..Vocab::default()
        });
    }
    if with_academic {
        let t = crate::worksheet::task_words::lookup("compare").unwrap();
        vocabulary.push(Vocab {
            word: t.word.into(),
            pos: t.pos.into(),
            definition: t.definition_en.into(),
            meaning_zh: t.meaning_zh.into(),
            task_word: true,
            ..Vocab::default()
        });
    }
    Content {
        blocks: vec![Block {
            id: "warmup".into(),
            kind: BlockKind::Warmup,
            title: "Warm-up".into(),
            vocabulary,
            ..Block::default()
        }],
        levels: Level::ALL.to_vec(),
        vocabulary_language: lang,
        ..Content::default()
    }
}

fn vocab_sheet(content: &crate::worksheet::Content, audience: Audience) -> Sheet {
    crate::worksheet::assemble::project("T", content, Level::Standard, audience)
}

/// Every drawn piece of text of the PDF layout: (page, x, y, text).
fn pdf_texts(sheet: &Sheet) -> Vec<(usize, f32, f32, String)> {
    let fonts = Fonts::new(cjk_font_data()).unwrap();
    let bank = ImageBank::new();
    let mut layout = Layout::new(&fonts, &bank);
    layout_sheet(&mut layout, sheet);
    let mut out = Vec::new();
    for (page, ops) in layout.pages.iter().enumerate() {
        for op in ops {
            if let Op::Text { x, y, text, .. } = op {
                out.push((page, *x, *y, text.clone()));
            }
        }
    }
    out
}

/// Whether laying `sheet` out without a CJK font meets a Chinese character.
fn needs_cjk(sheet: &Sheet) -> bool {
    let fonts = Fonts::new(None).unwrap();
    let bank = ImageBank::new();
    layout_sheet(&mut Layout::new(&fonts, &bank), sheet);
    fonts.missing_cjk.get()
}
