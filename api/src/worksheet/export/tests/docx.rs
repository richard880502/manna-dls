use super::*;

use super::super::docx::longest_token_chars;
#[test]
fn longest_token_chars_counts_the_widest_unbreakable_piece() {
    // WHY: the Word column is sized from this count, so whitespace must not glue
    // two words together and empty input must not panic.
    let texts = ["communication", "n.", "interj.", "a b c"];
    assert_eq!(longest_token_chars(texts.iter().copied()), 13);
    assert_eq!(longest_token_chars(["  spaced   out  "].iter().copied()), 6);
    assert_eq!(longest_token_chars(std::iter::empty()), 0);
}

#[test]
fn docx_is_a_zip_with_the_document_and_no_answers_for_students() {
    let bytes = docx(&sheet(Audience::Student)).unwrap();
    assert_eq!(&bytes[..2], b"PK");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml)
        .unwrap();
    assert!(xml.contains("Question 1: why"));
    assert!(!xml.contains("Answer:") && !xml.contains("every umbrella would be gone."));
    let teacher = docx(&sheet(Audience::Teacher)).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(teacher)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml)
        .unwrap();
    assert!(xml.contains("Answer: ") && xml.contains("先找出關鍵句"));
}

#[test]
fn docx_embeds_pictures_and_prints_boxes_for_the_missing_ones() {
    let bank = ImageBank::from([(
        7,
        ExportImage {
            bytes: jpeg(300, 200),
            width: 300,
            height: 200,
        },
    )]);
    let bytes = docx_with_images(&with_pictures(Audience::Teacher), &bank).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes.clone())).unwrap();
    let mut media = Vec::new();
    std::io::Read::read_to_end(
        &mut zip.by_name("word/media/image1.jpeg").unwrap(),
        &mut media,
    )
    .unwrap();
    assert_eq!(media, bank[&7].bytes);
    let mut rels = String::new();
    std::io::Read::read_to_string(
        &mut zip.by_name("word/_rels/document.xml.rels").unwrap(),
        &mut rels,
    )
    .unwrap();
    assert!(rels.contains("Id=\"rIdImg1\"") && rels.contains("Target=\"media/image1.jpeg\""));
    let mut types = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("[Content_Types].xml").unwrap(), &mut types)
        .unwrap();
    assert!(types.contains("Extension=\"jpeg\""));
    let xml = document(bytes);
    assert!(xml.contains("xmlns:wp="));
    assert!(xml.contains("<a:blip r:embed=\"rIdImg1\"/>"));
    // 4.2 in wide, aspect kept: 3:2.
    assert!(
        xml.contains("<wp:extent cx=\"3840480\" cy=\"2560320\"/>"),
        "{xml}"
    );
    assert!(xml.contains("descr=\"A girl &amp; an umbrella\""));
    assert!(xml.contains("Look at the umbrella."));
    assert!(xml.contains(AI_LABEL));
    // The picture that is not there: an empty box with the purpose (teacher version).
    assert!(xml.contains("請放一張圖：幫助學生想像情境"));
    assert!(xml.contains("<w:trHeight w:val=\"2600\" w:hRule=\"exact\"/>"));
    assert!(xml.contains("w:val=\"dashed\""));

    // Student version: the picture and its caption, an empty box, no purpose, no label.
    let student = document(docx_with_images(&with_pictures(Audience::Student), &bank).unwrap());
    assert!(student.contains("rIdImg1") && student.contains("Look at the umbrella."));
    assert!(!student.contains("請放一張圖") && !student.contains(AI_LABEL));
    // Without the bytes, both print as boxes and nothing is embedded.
    let none = docx_with_images(&with_pictures(Audience::Student), &ImageBank::new()).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(none)).unwrap();
    assert!(zip.by_name("word/media/image1.jpeg").is_err());
    // A sheet without pictures is what it was.
    assert!(!document(docx(&sheet(Audience::Student)).unwrap()).contains("w:drawing"));
}

// Issue #544: the reading text must be printed only when the sheet actually asks for it.
#[test]
fn the_reading_text_is_printed_only_when_asked() {
    use crate::worksheet::assemble::SheetText;

    let mut s = sheet(Audience::Student);

    let plain = document(docx(&s).unwrap());
    assert!(!plain.contains("Mrs. Lin opened a small stand"));

    s.end_text = Some(SheetText {
        title: "The Umbrella Stand".into(),
        paragraphs: vec![
            "Mrs. Lin opened a small stand.".into(),
            "Everyone laughed.".into(),
        ],
    });

    let xml = document(docx(&s).unwrap());
    assert!(xml.contains("The Umbrella Stand"));
    assert!(xml.contains("[1] Mrs. Lin opened a small stand."));
    assert!(xml.contains("[2] Everyone laughed."));
    // A page of its own: the page break comes after the questions, right before the title.
    let at = xml.find("The Umbrella Stand<").unwrap();
    let last_question = xml.find("Question 30:").unwrap();
    let page_break = xml[..at].rfind("w:type=\"page\"").unwrap();
    assert!(
        page_break > last_question,
        "the reading text starts on a new page"
    );
}
