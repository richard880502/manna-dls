use super::*;
use std::io::Write as _;

// ================================================================ DOCX

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' => out.push(' '),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

#[derive(Clone, Copy, Default)]
pub(super) struct RunStyle {
    bold: bool,
    italic: bool,
    /// hex colour without '#'
    color: Option<&'static str>,
    /// half-points
    size: Option<u32>,
}

impl RunStyle {
    pub(super) const BOLD: Self = Self {
        bold: true,
        italic: false,
        color: None,
        size: None,
    };
    pub(super) const ITALIC: Self = Self {
        bold: false,
        italic: true,
        color: None,
        size: None,
    };

    pub(super) const fn color(self, c: &'static str) -> Self {
        Self {
            color: Some(c),
            ..self
        }
    }

    pub(super) const fn size(self, half_points: u32) -> Self {
        Self {
            size: Some(half_points),
            ..self
        }
    }
}

pub(super) fn run(text: &str, s: RunStyle) -> String {
    let mut props = String::new();
    if s.bold {
        props.push_str("<w:b/>");
    }
    if s.italic {
        props.push_str("<w:i/>");
    }
    if let Some(c) = s.color {
        props.push_str(&format!("<w:color w:val=\"{c}\"/>"));
    }
    if let Some(sz) = s.size {
        props.push_str(&format!("<w:sz w:val=\"{sz}\"/><w:szCs w:val=\"{sz}\"/>"));
    }
    format!(
        "<w:r><w:rPr>{props}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
        esc(text)
    )
}

#[derive(Default)]
pub(super) struct ParaStyle {
    pub(super) style: Option<&'static str>,
    /// twips
    pub(super) indent: u32,
    pub(super) hanging: u32,
    pub(super) before: u32,
    pub(super) after: u32,
    pub(super) keep_next: bool,
    pub(super) border_bottom: bool,
    pub(super) centre: bool,
}

impl ParaStyle {
    /// A Heading 2 paragraph, kept with what follows.
    fn heading2() -> Self {
        Self::default().styled("Heading2").keep_next()
    }

    fn styled(self, name: &'static str) -> Self {
        Self {
            style: Some(name),
            ..self
        }
    }

    /// A numbered line: hanging indent, little space after.
    fn numbered() -> Self {
        Self::default().indent(400).hanging(400).after(40)
    }

    pub(super) fn indent(self, twips: u32) -> Self {
        Self {
            indent: twips,
            ..self
        }
    }

    fn hanging(self, twips: u32) -> Self {
        Self {
            hanging: twips,
            ..self
        }
    }

    pub(super) fn before(self, twips: u32) -> Self {
        Self {
            before: twips,
            ..self
        }
    }

    pub(super) fn after(self, twips: u32) -> Self {
        Self {
            after: twips,
            ..self
        }
    }

    pub(super) fn keep_next(self) -> Self {
        Self {
            keep_next: true,
            ..self
        }
    }

    pub(super) fn rule_below(self) -> Self {
        Self {
            border_bottom: true,
            ..self
        }
    }

    pub(super) fn centre(self) -> Self {
        Self {
            centre: true,
            ..self
        }
    }
}

pub(super) fn para(runs: &[String], p: &ParaStyle) -> String {
    let mut props = String::new();
    if let Some(s) = p.style {
        props.push_str(&format!("<w:pStyle w:val=\"{s}\"/>"));
    }
    if p.keep_next {
        props.push_str("<w:keepNext/>");
    }
    if p.border_bottom {
        props.push_str(&format!(
            "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"1\" w:color=\"{RULE_INK}\"/>\
             <w:between w:val=\"single\" w:sz=\"4\" w:space=\"1\" w:color=\"{RULE_INK}\"/></w:pBdr>"
        ));
    }
    props.push_str(&format!(
        "<w:spacing w:before=\"{}\" w:after=\"{}\"/>",
        p.before, p.after
    ));
    if p.indent > 0 || p.hanging > 0 {
        props.push_str(&format!(
            "<w:ind w:left=\"{}\" w:hanging=\"{}\"/>",
            p.indent, p.hanging
        ));
    }
    if p.centre {
        props.push_str("<w:jc w:val=\"center\"/>");
    }
    format!("<w:p><w:pPr>{props}</w:pPr>{}</w:p>", runs.join(""))
}

fn table(cols: &[u32], rows: &[Vec<String>], height: Option<u32>, header: bool) -> String {
    let grid: String = cols
        .iter()
        .map(|w| format!("<w:gridCol w:w=\"{w}\"/>"))
        .collect();
    let border = |side: &str| {
        format!("<w:{side} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{RULE_INK}\"/>")
    };
    let borders: String = ["top", "left", "bottom", "right", "insideH", "insideV"]
        .iter()
        .map(|s| border(s))
        .collect();
    let mut out = format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"{}\" w:type=\"dxa\"/><w:tblBorders>{borders}</w:tblBorders>\
         <w:tblCellMar><w:left w:w=\"100\" w:type=\"dxa\"/><w:right w:w=\"100\" w:type=\"dxa\"/></w:tblCellMar>\
         </w:tblPr><w:tblGrid>{grid}</w:tblGrid>",
        cols.iter().sum::<u32>()
    );
    for (ri, row) in rows.iter().enumerate() {
        // A row never breaks across two pages (issue #289).
        let h = height
            .map(|h| format!("<w:trHeight w:val=\"{h}\"/>"))
            .unwrap_or_default();
        out.push_str(&format!("<w:tr><w:trPr><w:cantSplit/>{h}</w:trPr>"));
        for (ci, cell) in row.iter().enumerate() {
            let w = cols.get(ci).copied().unwrap_or(2000);
            let style = if header && ri == 0 {
                RunStyle::BOLD
            } else {
                RunStyle::default()
            };
            out.push_str(&format!(
                "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/></w:tcPr>{}</w:tc>",
                para(&[run(cell, style)], &ParaStyle::default())
            ));
        }
        out.push_str("</w:tr>");
    }
    out.push_str("</w:tbl>");
    // Word needs a paragraph between two tables and after the last one.
    out.push_str(&para(&[], &ParaStyle::default()));
    out
}

/// Full text width of the A4 page with 2 cm margins, in twips.
pub(super) const DOCX_WIDTH: u32 = 9638;
pub(super) const TEACHER_INK: &str = "7A5200";
pub(super) const MUTED_INK: &str = "595959";
/// Table, rule and box lines; the PDF's `RULE` in hex.
const RULE_INK: &str = "8C8C8C";

/// The Bloom tag printed after a question in the teacher version.
pub(super) fn bloom_tag(it: &SheetItem) -> Option<String> {
    it.bloom.flatten().map(|b| b.tag())
}

/// `n` empty ruled lines to write on.
fn docx_answer_lines(out: &mut String, n: u8, indent: u32) {
    for _ in 0..n {
        out.push_str(&para(
            &[run(" ", RunStyle::default())],
            &ParaStyle::default().indent(indent).before(160).rule_below(),
        ));
    }
}

/// The overlay version's summary card (issue #289): a bordered box under the teacher banner
/// with 「一般版（B 版）＝進階版（C 版）＋以下鷹架」, one coloured line per kind with its count, and
/// the questions the two versions do not share.
fn docx_overlay_card(o: &OverlaySummary) -> String {
    let border = |side: &str| {
        format!("<w:{side} w:val=\"single\" w:sz=\"8\" w:space=\"0\" w:color=\"{RULE_INK}\"/>")
    };
    let borders: String = ["top", "left", "bottom", "right"]
        .iter()
        .map(|s| border(s))
        .collect();
    let mut cell = para(
        &[run(&o.title, RunStyle::BOLD)],
        &ParaStyle::default().after(60),
    );
    if o.counts.is_empty() {
        cell.push_str(&para(
            &[run("這個版本沒有比底稿多的鷹架。", RunStyle::default())],
            &ParaStyle::default(),
        ));
    }
    for c in &o.counts {
        let (_, hex, _) = added_colour(c.kind);
        cell.push_str(&para(
            &[run(
                &format!("{} {}", c.icon, c.text),
                RunStyle::BOLD.color(hex),
            )],
            &ParaStyle::default().after(20),
        ));
    }
    for w in &o.warnings {
        cell.push_str(&para(
            &[run(
                &format!("⚠ {w}"),
                RunStyle::default().color(TEACHER_INK),
            )],
            &ParaStyle::default().before(40),
        ));
    }
    format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"{DOCX_WIDTH}\" w:type=\"dxa\"/><w:tblBorders>{borders}</w:tblBorders>\
         <w:tblCellMar><w:top w:w=\"100\" w:type=\"dxa\"/><w:left w:w=\"160\" w:type=\"dxa\"/>\
         <w:bottom w:w=\"100\" w:type=\"dxa\"/><w:right w:w=\"160\" w:type=\"dxa\"/></w:tblCellMar>\
         </w:tblPr><w:tblGrid><w:gridCol w:w=\"{DOCX_WIDTH}\"/></w:tblGrid>\
         <w:tr><w:trPr><w:cantSplit/></w:trPr><w:tc><w:tcPr><w:tcW w:w=\"{DOCX_WIDTH}\" w:type=\"dxa\"/></w:tcPr>{cell}</w:tc></w:tr></w:tbl>{}",
        para(&[], &ParaStyle::default())
    )
}

/// The overlay version's tag over a support it adds: 「💡 加上的提示」 in the kind's colour,
/// kept with what follows.
fn docx_added_tag(kind: AddedKind) -> String {
    let (_, hex, _) = added_colour(kind);
    para(
        &[run(
            &format!("{} 加上的{}", kind.icon(), kind.label()),
            RunStyle::BOLD.color(hex).size(18),
        )],
        &ParaStyle::default().before(60).keep_next(),
    )
}

/// The icon run before a question's part that the overlay version adds; none otherwise.
fn docx_added_icon(it: &SheetItem, part: AddedPart) -> Vec<String> {
    added_on(it, part)
        .map(|kind| {
            let (_, hex, _) = added_colour(kind);
            vec![run(&format!("{} ", kind.icon()), RunStyle::BOLD.color(hex))]
        })
        .unwrap_or_default()
}

/// A support box of a block in DOCX, kept on one page (issue #289): a chart as a two-column
/// table (bold label | room to write or the given text), a checklist with a ☐ before each line,
/// anything else as 「Heading: first line」 and one paragraph per line.
fn docx_support(body: &mut String, s: &SheetSupport) {
    match &s.layout {
        Some(SupportLayout::Fields { caption, rows }) => {
            body.push_str(&para(
                &[run(&s.heading, RunStyle::BOLD)],
                &ParaStyle::default().before(80).after(40).keep_next(),
            ));
            for c in caption {
                body.push_str(&para(
                    &[run(c, RunStyle::default())],
                    &ParaStyle::default().indent(200).after(40).keep_next(),
                ));
            }
            let width = DOCX_WIDTH - 200;
            let label_w = width * 36 / 100;
            body.push_str(&fields_table(
                &[label_w, width - label_w],
                &rows
                    .iter()
                    .map(|r| (r.label.as_str(), r.given.as_str()))
                    .collect::<Vec<_>>(),
            ));
        }
        Some(SupportLayout::Checklist { items }) => {
            body.push_str(&para(
                &[run(&s.heading, RunStyle::BOLD)],
                &ParaStyle::default().before(80).after(40).keep_next(),
            ));
            for (k, item) in items.iter().enumerate() {
                let style = ParaStyle::default().indent(200).after(40);
                body.push_str(&para(
                    &[run(&format!("☐  {item}"), RunStyle::default())],
                    &if k + 1 < items.len() {
                        style.keep_next()
                    } else {
                        style
                    },
                ));
            }
        }
        None => {
            let (first, rest) = box_lines(&s.content);
            let heading = ParaStyle::default().before(80).after(40);
            body.push_str(&para(
                &[
                    run(&format!("{}: ", s.heading), RunStyle::BOLD),
                    run(first, RunStyle::default()),
                ],
                &if rest.is_empty() {
                    heading
                } else {
                    heading.keep_next()
                },
            ));
            for (k, line) in rest.iter().enumerate() {
                let style = ParaStyle::default().indent(200).after(40);
                body.push_str(&para(
                    &[run(line, RunStyle::default())],
                    &if k + 1 < rest.len() {
                        style.keep_next()
                    } else {
                        style
                    },
                ));
            }
        }
    }
}

/// A chart of a support box: a bold label beside a cell to write in (at least 1 cm high) or the
/// given text, rows that never break across pages, indented like the box's other lines.
fn fields_table(cols: &[u32; 2], rows: &[(&str, &str)]) -> String {
    let border = |side: &str| {
        format!("<w:{side} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{RULE_INK}\"/>")
    };
    let borders: String = ["top", "left", "bottom", "right", "insideH", "insideV"]
        .iter()
        .map(|s| border(s))
        .collect();
    let mut out = format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"{}\" w:type=\"dxa\"/><w:tblInd w:w=\"200\" w:type=\"dxa\"/>\
         <w:tblBorders>{borders}</w:tblBorders>\
         <w:tblCellMar><w:left w:w=\"100\" w:type=\"dxa\"/><w:right w:w=\"100\" w:type=\"dxa\"/></w:tblCellMar>\
         </w:tblPr><w:tblGrid><w:gridCol w:w=\"{}\"/><w:gridCol w:w=\"{}\"/></w:tblGrid>",
        cols[0] + cols[1],
        cols[0],
        cols[1]
    );
    for (k, (label, given)) in rows.iter().enumerate() {
        let height = if given.is_empty() {
            "<w:trHeight w:val=\"567\"/>"
        } else {
            ""
        };
        // Every row but the last keeps with the next, so the chart stays on one page.
        let keep = if k + 1 < rows.len() {
            ParaStyle::default().keep_next()
        } else {
            ParaStyle::default()
        };
        out.push_str(&format!(
            "<w:tr><w:trPr><w:cantSplit/>{height}</w:trPr>\
             <w:tc><w:tcPr><w:tcW w:w=\"{}\" w:type=\"dxa\"/></w:tcPr>{}</w:tc>\
             <w:tc><w:tcPr><w:tcW w:w=\"{}\" w:type=\"dxa\"/></w:tcPr>{}</w:tc></w:tr>",
            cols[0],
            para(&[run(label, RunStyle::BOLD)], &keep),
            cols[1],
            para(&[run(given, RunStyle::default())], &keep),
        ));
    }
    out.push_str("</w:tbl>");
    out.push_str(&para(&[], &ParaStyle::default()));
    out
}

fn docx_item(out: &mut String, it: &SheetItem, teacher: bool) {
    let mut runs = vec![
        run(&format!("{}.\t", it.no), RunStyle::BOLD),
        run(&it.prompt, RunStyle::default()),
    ];
    if let Some(tag) = bloom_tag(it).filter(|_| teacher) {
        runs.push(run(
            &format!(" {tag}"),
            RunStyle::default().color(TEACHER_INK).size(20),
        ));
    }
    // The stem, choices, support, hint and frame stay on the page of what follows them (issue
    // #289: a stem was cut by the page break).
    out.push_str(&para(
        &runs,
        &ParaStyle::default()
            .indent(400)
            .hanging(400)
            .before(120)
            .after(40)
            .keep_next(),
    ));
    for (i, o) in it.options.iter().enumerate() {
        out.push_str(&para(
            &[run(&printed_option(o, i), RunStyle::default())],
            &ParaStyle::default().indent(700).keep_next(),
        ));
    }
    if !it.start.is_empty() {
        let mut runs = docx_added_icon(it, AddedPart::Start);
        runs.extend([
            run(label::START, RunStyle::BOLD),
            run(&it.start.join(" "), RunStyle::default()),
        ]);
        out.push_str(&para(
            &runs,
            &ParaStyle::default().indent(400).before(40).keep_next(),
        ));
    }
    for (k, (label, text)) in it.support.iter().flat_map(support_lines).enumerate() {
        let mut runs = if k == 0 {
            docx_added_icon(it, AddedPart::Support)
        } else {
            Vec::new()
        };
        runs.extend([run(&label, RunStyle::BOLD), run(&text, RunStyle::default())]);
        out.push_str(&para(
            &runs,
            &ParaStyle::default()
                .indent(if label.is_empty() { 700 } else { 400 })
                .before(40)
                .keep_next(),
        ));
    }
    let labelled = ParaStyle::default().indent(400).before(40).keep_next();
    if let Some(h) = &it.hint {
        let mut runs = docx_added_icon(it, AddedPart::Hint);
        runs.extend([
            run(hint_label(h), RunStyle::BOLD.color(MUTED_INK)),
            run(h, RunStyle::ITALIC.color(MUTED_INK)),
        ]);
        out.push_str(&para(&runs, &labelled));
    }
    if let Some(f) = &it.frame {
        let mut runs = docx_added_icon(it, AddedPart::Frame);
        runs.extend([
            run(label::FRAME, RunStyle::BOLD),
            run(f, RunStyle::default()),
        ]);
        out.push_str(&para(&runs, &labelled));
    }
    if let Some(share) = &it.share {
        let mut runs = docx_added_icon(it, AddedPart::Share);
        runs.extend([
            run(label::SHARE, RunStyle::BOLD),
            run(share, RunStyle::default()),
        ]);
        out.push_str(&para(&runs, &labelled));
    }
    if let Some(kind) = added_on(it, AddedPart::Organizer) {
        out.push_str(&docx_added_tag(kind));
    }
    match answer_space(it) {
        AnswerSpace::Table(t) => {
            let n = t.columns.len().max(1);
            let width = (DOCX_WIDTH - 400) / n as u32;
            let mut rows: Vec<Vec<String>> = Vec::new();
            if t.has_headings() {
                rows.push(t.columns.clone());
            }
            rows.extend((0..usize::from(t.rows)).map(|r| {
                let mut row = vec![String::new(); n];
                // The row labels fill the first column.
                if let Some(label) = t.row_labels.get(r) {
                    row[0] = label.clone();
                }
                row
            }));
            out.push_str(&table(&vec![width; n], &rows, Some(520), t.has_headings()));
        }
        AnswerSpace::Organizer(o) => organizer::docx_organizer(out, o),
        AnswerSpace::Box => out.push_str(&table(
            &[DOCX_WIDTH - 400],
            &[vec![String::new()]],
            Some(2000),
            false,
        )),
        AnswerSpace::Lines(lines) => docx_answer_lines(out, lines, 400),
    }
    for x in item_extras(it, teacher) {
        let gold = RunStyle::default().color(TEACHER_INK);
        let text = if x.italic {
            RunStyle::ITALIC.color(TEACHER_INK)
        } else {
            gold
        };
        out.push_str(&para(
            &[
                run(x.label, RunStyle::BOLD.color(TEACHER_INK)),
                run(&x.text, text),
            ],
            &ParaStyle::default()
                .indent(400)
                .before(if x.label == label::ANSWER { 60 } else { 0 }),
        ));
    }
}

/// The pictures one DOCX holds: `word/media/imageN.jpeg`, each with its relationship.
struct Media<'a> {
    bank: &'a ImageBank,
    /// (image id, relationship id, file name) in the order first used.
    files: Vec<(i64, String, String)>,
}

impl<'a> Media<'a> {
    fn new(bank: &'a ImageBank) -> Self {
        Self {
            bank,
            files: Vec::new(),
        }
    }

    /// The relationship id of a picture, adding it on first use.
    fn rel(&mut self, id: i64) -> String {
        if let Some((_, rel, _)) = self.files.iter().find(|(i, _, _)| *i == id) {
            return rel.clone();
        }
        let n = self.files.len() + 1;
        let rel = format!("rIdImg{n}");
        self.files.push((id, rel.clone(), format!("image{n}.jpeg")));
        rel
    }
}

/// English Metric Units per inch.
const EMU_PER_INCH: u64 = 914_400;
/// A picture is at most this wide and tall on the page.
const DOCX_IMAGE_MAX_W: u64 = 42 * EMU_PER_INCH / 10;
const DOCX_IMAGE_MAX_H: u64 = 3 * EMU_PER_INCH;

/// The printed size of a picture in EMU: as large as fits the box, aspect kept.
fn docx_extent(width: u32, height: u32) -> (u64, u64) {
    let (w, h) = (u64::from(width.max(1)), u64::from(height.max(1)));
    let by_w = (DOCX_IMAGE_MAX_W, DOCX_IMAGE_MAX_W * h / w);
    if by_w.1 <= DOCX_IMAGE_MAX_H {
        by_w
    } else {
        (DOCX_IMAGE_MAX_H * w / h, DOCX_IMAGE_MAX_H)
    }
}

/// A centred paragraph holding one inline picture.
fn docx_drawing(rel: &str, n: usize, alt: &str, cx: u64, cy: u64) -> String {
    let alt = esc(alt);
    format!(
        "<w:p><w:pPr><w:keepNext/><w:spacing w:before=\"80\" w:after=\"40\"/><w:jc w:val=\"center\"/></w:pPr>\
<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
<wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{n}\" name=\"Picture {n}\" descr=\"{alt}\"/>\
<wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
<a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
<a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
<pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
<pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"image{n}.jpeg\" descr=\"{alt}\"/><pic:cNvPicPr/></pic:nvPicPr>\
<pic:blipFill><a:blip r:embed=\"{rel}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
<pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>\
<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic>\
</wp:inline></w:drawing></w:r></w:p>"
    )
}

/// Width and height of the empty box of a slot without a picture (twips: about 10 × 4.6 cm).
const DOCX_BOX_W: u32 = 5800;
const DOCX_BOX_H: u32 = 2600;

/// A centred one-cell table with a dashed border and a fixed size: the empty box where a
/// picture goes, with `text` (the purpose, teacher version) inside.
fn docx_box(text: &str) -> String {
    let border = |side: &str| {
        format!("<w:{side} w:val=\"dashed\" w:sz=\"6\" w:space=\"0\" w:color=\"{RULE_INK}\"/>")
    };
    let borders: String = ["top", "left", "bottom", "right"]
        .iter()
        .map(|s| border(s))
        .collect();
    let inner = para(
        &[run(text, RunStyle::default().color(MUTED_INK).size(20))],
        &ParaStyle::default(),
    );
    format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"{DOCX_BOX_W}\" w:type=\"dxa\"/><w:jc w:val=\"center\"/>\
         <w:tblBorders>{borders}</w:tblBorders><w:tblLayout w:type=\"fixed\"/></w:tblPr>\
         <w:tblGrid><w:gridCol w:w=\"{DOCX_BOX_W}\"/></w:tblGrid>\
         <w:tr><w:trPr><w:trHeight w:val=\"{DOCX_BOX_H}\" w:hRule=\"exact\"/></w:trPr>\
         <w:tc><w:tcPr><w:tcW w:w=\"{DOCX_BOX_W}\" w:type=\"dxa\"/></w:tcPr>{inner}</w:tc></w:tr></w:tbl>{}",
        // Word needs a paragraph after a table.
        para(&[], &ParaStyle::default())
    )
}

/// A centred paragraph of one run.
fn centred(text: &str, style: RunStyle) -> String {
    para(
        &[run(text, style)],
        &ParaStyle::default().after(60).centre(),
    )
}

/// One picture of a block: the picture (centred) or an empty box, then its caption, and in the
/// teacher version a label under a generated picture.
fn docx_image(out: &mut String, img: &SheetImage, teacher: bool, media: &mut Media<'_>) {
    let picture = img
        .image_id
        .and_then(|id| media.bank.get(&id).map(|p| (id, p.width, p.height)));
    match picture {
        Some((id, w, h)) => {
            let rel = media.rel(id);
            let n = media.files.len();
            let (cx, cy) = docx_extent(w, h);
            out.push_str(&docx_drawing(&rel, n, &img.alt, cx, cy));
        }
        // An empty box about the size of a picture, for the teacher to fill.
        None => out.push_str(&docx_box(&placeholder_text(img))),
    }
    if !img.caption.trim().is_empty() {
        out.push_str(&centred(img.caption.trim(), RunStyle::ITALIC.size(20)));
    }
    if teacher && img.ai_generated && picture.is_some() {
        out.push_str(&centred(
            AI_LABEL,
            RunStyle::default().color(TEACHER_INK).size(16),
        ));
    }
}

/// The paragraphs of one sheet: title, the teacher banner (`banner` replaces the usual one),
/// the name line, objectives and blocks.
/// The word as the table prints it: the teacher version adds the word-list level.
pub(super) fn word_cell(v: &SheetWord, teacher: bool) -> String {
    match (teacher, v.level) {
        (true, Some(l)) if !v.task_word => format!("{} (Level {l})", v.word),
        _ => v.word.clone(),
    }
}

/// The two groups of Key Vocabulary: the key words of the text (Content) and the task words of
/// the instructions (Academic); a group without words is left out.
pub(super) fn vocab_groups(words: &[SheetWord]) -> Vec<(&'static str, Vec<&SheetWord>)> {
    [("Content", false), ("Academic", true)]
        .into_iter()
        .map(|(title, task)| {
            (
                title,
                words
                    .iter()
                    .filter(|w| w.task_word == task)
                    .collect::<Vec<_>>(),
            )
        })
        .filter(|(_, g)| !g.is_empty())
        .collect()
}

/// One group as a `Word | POS | Meaning` table of `width` twips.
fn docx_vocab_table(group: &[&SheetWord], teacher: bool, width: u32) -> String {
    let mut rows = vec![vec![
        "Word".to_string(),
        "POS".to_string(),
        "Meaning".to_string(),
    ]];
    for v in group {
        rows.push(vec![
            word_cell(v, teacher),
            v.pos.clone(),
            v.definition.clone(),
        ]);
    }
    // The Word column has to fit the longest unbreakable token (issue #289); DOCX has no
    // font metrics, so a bold 10 pt Latin character is estimated at 124 dxa plus 2*108 dxa
    // of cell padding.
    let words: Vec<String> = group.iter().map(|sw| word_cell(sw, teacher)).collect();
    let chars = longest_token_chars(words.iter().map(String::as_str));
    let word = (width * 28 / 100)
        .max(chars as u32 * 124 + 216)
        .min(width / 2);
    // POS keeps its 15% share, trimmed only if the Word column left too little room,
    // and never below 600 dxa so short parts of speech stay on one line.
    let pos = (width * 15 / 100).min(width - word).max(600);
    table(&[word, pos, width - word - pos], &rows, None, true)
}

/// Longest whitespace-separated token among `texts`, in characters.
///
/// WHY: the DOCX side has no font metrics, so the Word column is sized from the
/// character count of the longest unbreakable piece instead of measured text.
/// Whitespace must not glue two words together, and empty input must not panic.
pub(super) fn longest_token_chars<'a>(texts: impl Iterator<Item = &'a str>) -> usize {
    texts
        .flat_map(|t| t.split_whitespace())
        .map(|tok| tok.chars().count())
        .max()
        .unwrap_or(0)
}

fn docx_group_title(title: &str) -> String {
    para(
        &[run(title, RunStyle::BOLD)],
        &ParaStyle::default().before(40).after(40).keep_next(),
    )
}

/// Key Vocabulary: inside its block, or once after the last block (字詞表放在學習單最後). Content
/// and Academic sit side by side in a borderless two-cell layout table (each cell holds its own
/// `Word | POS | Meaning` table); with only one group it is one table of the full width.
fn docx_words(body: &mut String, words: &[SheetWord], teacher: bool) {
    if words.is_empty() {
        return;
    }
    body.push_str(&para(
        &[run(label::KEY_VOCAB, RunStyle::BOLD)],
        &ParaStyle::default().before(120).keep_next(),
    ));
    let groups = vocab_groups(words);
    if let [(title, group)] = groups.as_slice() {
        body.push_str(&docx_group_title(title));
        body.push_str(&docx_vocab_table(group, teacher, DOCX_WIDTH));
        return;
    }
    const GAP: u32 = 240;
    let cell = DOCX_WIDTH / 2;
    let mut out = format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"{DOCX_WIDTH}\" w:type=\"dxa\"/><w:tblLayout w:type=\"fixed\"/>\
         <w:tblCellMar><w:left w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"0\" w:type=\"dxa\"/></w:tblCellMar>\
         </w:tblPr><w:tblGrid><w:gridCol w:w=\"{cell}\"/><w:gridCol w:w=\"{}\"/></w:tblGrid><w:tr>",
        DOCX_WIDTH - cell
    );
    for (i, (title, group)) in groups.iter().enumerate() {
        let w = if i == 0 { cell } else { DOCX_WIDTH - cell };
        // The gap is taken from the cell's inner side, so the two tables never touch.
        let (left, right) = if i == 0 { (0, GAP / 2) } else { (GAP / 2, 0) };
        out.push_str(&format!(
            "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/><w:tcMar><w:left w:w=\"{left}\" w:type=\"dxa\"/>\
             <w:right w:w=\"{right}\" w:type=\"dxa\"/></w:tcMar></w:tcPr>{}{}</w:tc>",
            docx_group_title(title),
            docx_vocab_table(group, teacher, w - GAP / 2),
        ));
    }
    out.push_str("</w:tr></w:tbl>");
    // Word needs a paragraph after a table.
    out.push_str(&para(&[], &ParaStyle::default()));
    body.push_str(&out);
}

/// One block: its heading and everything under it.
fn docx_block(body: &mut String, b: &SheetBlock, teacher: bool, media: &mut Media<'_>) {
    body.push_str(&para(
        &[run(&heading(b), RunStyle::default())],
        &ParaStyle::heading2(),
    ));
    if let Some(summary) = &b.bloom_summary {
        body.push_str(&para(
            &[run(
                summary,
                RunStyle::default().color(TEACHER_INK).size(20),
            )],
            &ParaStyle::default().after(60).keep_next(),
        ));
    }
    if !b.instructions.is_empty() {
        body.push_str(&para(
            &[run(&b.instructions, RunStyle::ITALIC)],
            &ParaStyle::default().after(60),
        ));
    }
    for img in &b.images {
        docx_image(body, img, teacher, media);
    }
    if !b.steps_lead.is_empty() {
        body.push_str(&para(
            &[run(&b.steps_lead, RunStyle::default())],
            &ParaStyle::default().after(20),
        ));
    }
    for (i, s) in b.steps.iter().enumerate() {
        body.push_str(&para(
            &[run(&step_text(i, s), RunStyle::default().color(MUTED_INK))],
            &ParaStyle::default().indent(200).after(20),
        ));
    }
    docx_words(body, &b.vocabulary, teacher);
    if !b.original_text.is_empty() {
        body.push_str(&para(
            &[run(ORIGINAL_TEXT, RunStyle::BOLD)],
            &ParaStyle::default().before(120).keep_next(),
        ));
        for p in &b.original_text {
            body.push_str(&para(
                &[run(p, RunStyle::default())],
                &ParaStyle::default().indent(200).after(60),
            ));
        }
    }
    for s in &b.supports {
        if let Some(kind) = s.added {
            body.push_str(&docx_added_tag(kind));
        }
        docx_support(body, s);
    }
    if let Some(n) = block_answer_lines(b) {
        docx_answer_lines(body, n, 0);
    }
    for it in &b.items {
        docx_item(body, it, teacher);
    }
    if !b.glosses.is_empty() {
        body.push_str(&para(
            &[run(GLOSSARY, RunStyle::BOLD)],
            &ParaStyle::default().before(160).keep_next(),
        ));
        let mut rows = vec![vec!["Word".to_string(), "Meaning".to_string()]];
        for g in &b.glosses {
            let word = if g.added {
                format!("{} {}", AddedKind::Gloss.icon(), g.word)
            } else {
                g.word.clone()
            };
            rows.push(vec![word, g.text()]);
        }
        body.push_str(&table(&[2600, DOCX_WIDTH - 2600], &rows, None, true));
    }
    if let Some(n) = &b.teacher_notes {
        body.push_str(&para(
            &[
                run(label::TEACHER_NOTES, RunStyle::BOLD.color(TEACHER_INK)),
                run(n, RunStyle::default().color(TEACHER_INK)),
            ],
            &ParaStyle::default().before(80),
        ));
    }
}

fn sheet_body(sheet: &Sheet, banner: Option<&str>, media: &mut Media<'_>) -> String {
    let teacher = sheet.audience == Audience::Teacher;
    let mut body = String::new();
    body.push_str(&para(
        &[run(&sheet.title, RunStyle::default())],
        &ParaStyle::default().styled("Title").after(80),
    ));
    if teacher {
        let note = |text: &str| {
            para(
                &[run(text, RunStyle::default().color(TEACHER_INK).size(18))],
                &ParaStyle::default().after(60),
            )
        };
        body.push_str(&note(
            &banner.map_or_else(|| teacher_banner(sheet), str::to_string),
        ));
        if let Some(n) = &sheet.tiering_note {
            body.push_str(&note(n));
        }
        if let Some(reason) = &sheet.design_reason {
            body.push_str(&note(&format!("設計理由：{reason}")));
        }
        if let Some(o) = &sheet.overlay {
            body.push_str(&docx_overlay_card(o));
        }
    }
    body.push_str(&para(
        &[run(
            &meta_line(sheet),
            RunStyle::default().color(MUTED_INK).size(20),
        )],
        &ParaStyle::default().after(200).rule_below(),
    ));
    if !sheet.objectives.is_empty() {
        body.push_str(&para(
            &[run(label::TODAY_I_CAN, RunStyle::default())],
            &ParaStyle::heading2(),
        ));
        for (i, o) in sheet.objectives.iter().enumerate() {
            let o = printed_objective(o);
            body.push_str(&para(
                &[run(&format!("{}.\t{o}", i + 1), RunStyle::default())],
                &ParaStyle::numbered(),
            ));
        }
    }
    for b in &sheet.blocks {
        docx_block(&mut body, b, teacher, media);
    }
    docx_words(&mut body, &sheet.end_words, teacher);
    if let Some(t) = &sheet.end_text {
        body.push_str(PAGE_BREAK);
        body.push_str(&para(
            &[run(&t.title, RunStyle::BOLD)],
            &ParaStyle::default().after(120).keep_next(),
        ));
        for (i, p) in t.paragraphs.iter().enumerate() {
            body.push_str(&para(
                &[run(&format!("[{}] {}", i + 1, p), RunStyle::default())],
                &ParaStyle::default().after(120),
            ));
        }
    }
    // 句型學習單: the rule comes after everything, on a page of its own.
    if let Some(b) = &sheet.last_page {
        body.push_str(PAGE_BREAK);
        docx_block(&mut body, b, teacher, media);
    }
    body
}

/// A whole `word/document.xml` around `body` (A4, 2 cm margins).
fn document(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\"><w:body>{body}\
<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/>\
<w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"567\" w:footer=\"567\" w:gutter=\"0\"/>\
</w:sectPr></w:body></w:document>"
    )
}

const STYLES_XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
<w:docDefaults><w:rPrDefault><w:rPr>\
<w:rFonts w:ascii=\"Times New Roman\" w:hAnsi=\"Times New Roman\" w:eastAsia=\"PMingLiU\" w:cs=\"Times New Roman\"/>\
<w:sz w:val=\"24\"/><w:szCs w:val=\"24\"/><w:lang w:val=\"en-US\" w:eastAsia=\"zh-TW\"/></w:rPr></w:rPrDefault>\
<w:pPrDefault><w:pPr><w:spacing w:after=\"80\" w:line=\"276\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Title\"><w:name w:val=\"Title\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/>\
<w:rPr><w:b/><w:sz w:val=\"40\"/><w:szCs w:val=\"40\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/>\
<w:pPr><w:keepNext/><w:spacing w:before=\"0\" w:after=\"160\"/><w:outlineLvl w:val=\"0\"/></w:pPr>\
<w:rPr><w:b/><w:sz w:val=\"32\"/><w:szCs w:val=\"32\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading2\"><w:name w:val=\"heading 2\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/>\
<w:pPr><w:keepNext/><w:spacing w:before=\"280\" w:after=\"80\"/><w:outlineLvl w:val=\"1\"/></w:pPr>\
<w:rPr><w:b/><w:sz w:val=\"26\"/><w:szCs w:val=\"26\"/></w:rPr></w:style>\
</w:styles>";

const CONTENT_TYPES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>\
<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\
<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
</Types>";

const ROOT_RELS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
</Relationships>";

/// `word/_rels/document.xml.rels`: the styles and every picture.
fn document_rels(media: &Media<'_>) -> String {
    let mut rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>",
    );
    for (_, rel, file) in &media.files {
        rels.push_str(&format!(
            "<Relationship Id=\"{rel}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/{file}\"/>"
        ));
    }
    rels.push_str("</Relationships>");
    rels
}

fn core_xml(title: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title><dc:creator>Manna</dc:creator></cp:coreProperties>",
        esc(title)
    )
}

/// The DOCX package of a `word/document.xml` and its pictures.
fn package(title: &str, document_xml: &str, media: &Media<'_>) -> anyhow::Result<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let parts: [(&str, String); 5] = [
        ("[Content_Types].xml", CONTENT_TYPES.to_string()),
        ("_rels/.rels", ROOT_RELS.to_string()),
        ("word/_rels/document.xml.rels", document_rels(media)),
        ("word/styles.xml", STYLES_XML.to_string()),
        ("docProps/core.xml", core_xml(title)),
    ];
    for (name, xml) in parts {
        zip.start_file(name, options)?;
        zip.write_all(xml.as_bytes())?;
    }
    zip.start_file("word/document.xml", options)?;
    zip.write_all(document_xml.as_bytes())?;
    // JPEG is compressed already.
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (id, _, file) in &media.files {
        if let Some(p) = media.bank.get(id) {
            zip.start_file(format!("word/media/{file}"), stored)?;
            zip.write_all(&p.bytes)?;
        }
    }
    Ok(zip.finish()?.into_inner())
}

pub fn docx(sheet: &Sheet) -> anyhow::Result<Vec<u8>> {
    docx_with_images(sheet, &ImageBank::new())
}

/// The DOCX of a sheet with its pictures (a picture missing from `images` prints as a box).
pub fn docx_with_images(sheet: &Sheet, images: &ImageBank) -> anyhow::Result<Vec<u8>> {
    let mut media = Media::new(images);
    let body = sheet_body(sheet, None, &mut media);
    package(&sheet.title, &document(&body), &media)
}

// ---------------------------------------------------------------- several parts in one DOCX

/// A paragraph of a free-form part (for example a lesson plan) of a combined document.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    /// A section heading (Heading 2).
    Heading(String),
    /// A bold lead-in followed by text: 「卡住了怎麼辦：…」.
    Labelled(String, String),
    /// A numbered line with a hanging indent.
    Numbered(usize, String),
    /// Indented italic text (classroom English).
    Script(String),
    /// Small grey text.
    Muted(String),
    /// Small text in the teacher colour (Bloom levels).
    Teacher(String),
}

/// One part of a combined document; every part after the first starts on a new page under its
/// own Heading 1.
#[derive(Debug, Clone)]
pub enum Part<'a> {
    Lines {
        heading: String,
        lines: Vec<Line>,
    },
    /// A sheet as [`docx`] prints it; `banner` replaces the teacher version's usual banner.
    Sheet {
        heading: String,
        sheet: &'a Sheet,
        banner: Option<String>,
        /// Lines printed between the heading and the sheet.
        note: Vec<Line>,
    },
}

fn line_xml(l: &Line) -> String {
    let small = |text: &str, color: &'static str| {
        para(
            &[run(text, RunStyle::default().color(color).size(20))],
            &ParaStyle::default().after(60),
        )
    };
    match l {
        Line::Heading(t) => para(&[run(t, RunStyle::default())], &ParaStyle::heading2()),
        Line::Labelled(label, t) => para(
            &[
                run(&format!("{label}："), RunStyle::BOLD),
                run(t, RunStyle::default()),
            ],
            &ParaStyle::default().before(40).after(40),
        ),
        Line::Numbered(n, t) => para(
            &[run(&format!("{n}.\t{t}"), RunStyle::default())],
            &ParaStyle::numbered(),
        ),
        Line::Script(t) => para(
            &[run(t, RunStyle::ITALIC)],
            &ParaStyle::default().indent(600).after(20),
        ),
        Line::Muted(t) => small(t, MUTED_INK),
        Line::Teacher(t) => small(t, TEACHER_INK),
    }
}

const PAGE_BREAK: &str = "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>";

/// One DOCX of several parts (a 教學套件: the lesson plan, then the student version of each
/// level, then the teacher version), each starting on its own page.
pub fn combined_docx(title: &str, parts: &[Part<'_>]) -> anyhow::Result<Vec<u8>> {
    // A 教學套件's worksheet is tiered practice, which has no picture slots.
    let bank = ImageBank::new();
    let mut media = Media::new(&bank);
    let mut body = String::new();
    body.push_str(&para(
        &[run(title, RunStyle::default())],
        &ParaStyle::default().styled("Title").after(200),
    ));
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            body.push_str(PAGE_BREAK);
        }
        let heading = match part {
            Part::Lines { heading, .. } | Part::Sheet { heading, .. } => heading,
        };
        body.push_str(&para(
            &[run(heading, RunStyle::default())],
            &ParaStyle::default().styled("Heading1").keep_next(),
        ));
        match part {
            Part::Lines { lines, .. } => {
                for l in lines {
                    body.push_str(&line_xml(l));
                }
            }
            Part::Sheet {
                sheet,
                banner,
                note,
                ..
            } => {
                for l in note {
                    body.push_str(&line_xml(l));
                }
                body.push_str(&sheet_body(sheet, banner.as_deref(), &mut media));
            }
        }
    }
    package(title, &document(&body), &media)
}
