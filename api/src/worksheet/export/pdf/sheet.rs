use super::super::docx::{bloom_tag, vocab_groups};
use super::super::*;
use super::fonts::*;
use super::layout::*;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::text::TextDirection;
use krilla::Document;

// Measure the whole card before choosing a page. Legacy and oversized boxes use plain text.
fn pdf_family(l: &mut Layout<'_>, s: &SheetSupport, body: Style) -> bool {
    if s.heading != "Word family" {
        return false;
    }

    const GAP: f32 = 14.0;
    const PAD_X: f32 = 6.0;
    const PAD_Y: f32 = 4.0;
    const SPACING: f32 = 6.0;
    const LABEL_GAP: f32 = 2.0;
    const HEADER_SIZE: f32 = 12.0;
    const CELL_SIZE: f32 = 10.0;
    const FAMILY_SIZE: f32 = 10.0;
    const SOURCE_SIZE: f32 = 8.0;

    let mut word: Option<&str> = None;
    let mut prefix: Option<&str> = None;
    let mut root: Option<&str> = None;
    let mut suffix: Option<&str> = None;
    let mut family: Option<&str> = None;
    let mut source: Option<&str> = None;

    for raw in s.content.lines() {
        let Some((key, value)) = raw.split_once(':') else {
            return false;
        };
        let value = value.trim();
        if value.is_empty() {
            return false;
        }
        match key.trim() {
            "Word" if word.is_none() => word = Some(value),
            "Prefix" if prefix.is_none() => prefix = Some(value),
            "Root" if root.is_none() => root = Some(value),
            "Suffix" if suffix.is_none() => suffix = Some(value),
            "Family" if family.is_none() => family = Some(value),
            "Source" if source.is_none() => source = Some(value),
            _ => return false,
        }
    }

    let (Some(word), Some(family), Some(source)) = (word, family, source) else {
        return false;
    };
    if (prefix.is_some() || suffix.is_some()) && root.is_none() {
        return false;
    }

    let mut parts: Vec<(&str, bool, &str)> = Vec::new();
    if let Some(value) = prefix {
        parts.push(("Prefix", false, value));
    }
    if let Some(value) = root {
        parts.push(("Root", true, value));
    }
    if let Some(value) = suffix {
        parts.push(("Suffix", false, value));
    }

    let header_lines = l.wrap(
        &format!("Word: {word}"),
        Weight::Bold,
        HEADER_SIZE,
        CONTENT_W,
    );

    let cell_w = if parts.is_empty() {
        0.0
    } else {
        (CONTENT_W - GAP * (parts.len() as f32 - 1.0)) / parts.len() as f32
    };
    let mut cells: Vec<(&str, bool, Vec<String>)> = Vec::new();
    if !parts.is_empty() {
        let inner_w = cell_w - 2.0 * PAD_X;
        if cell_w <= 0.0 || inner_w <= 0.0 {
            return false;
        }
        for (label, is_root, value) in parts {
            let lines = l.wrap(value, Weight::Regular, CELL_SIZE, inner_w);
            cells.push((label, is_root, lines));
        }
    }

    let family_lines = l.wrap(
        &format!("Family: {family}"),
        Weight::Bold,
        FAMILY_SIZE,
        CONTENT_W,
    );
    let source_lines = l.wrap(
        &format!("Source: {source}"),
        Weight::Regular,
        SOURCE_SIZE,
        CONTENT_W,
    );

    let max_value_lines = cells.iter().map(|cell| cell.2.len()).max().unwrap_or(0);
    let cell_h = if cells.is_empty() {
        0.0
    } else {
        PAD_Y * 2.0
            + Layout::line_height(CELL_SIZE)
            + LABEL_GAP
            + max_value_lines as f32 * Layout::line_height(CELL_SIZE)
    };

    let mut total = SPACING * 2.0 + header_lines.len() as f32 * Layout::line_height(HEADER_SIZE);
    if !cells.is_empty() {
        total += SPACING + cell_h;
    }
    total += SPACING
        + family_lines.len() as f32 * Layout::line_height(FAMILY_SIZE)
        + SPACING
        + source_lines.len() as f32 * Layout::line_height(SOURCE_SIZE);
    if total <= 0.0 || total > PAGE_ROOM {
        return false;
    }

    l.ensure(total);
    l.y += SPACING;

    let header_style = Style {
        size: HEADER_SIZE,
        weight: Weight::Bold,
        ..body
    };
    let label_style = Style {
        size: CELL_SIZE,
        weight: Weight::Bold,
        ..body
    };
    let value_style = Style {
        size: CELL_SIZE,
        weight: Weight::Regular,
        ..body
    };
    let family_style = Style {
        size: FAMILY_SIZE,
        weight: Weight::Bold,
        ..body
    };
    let source_style = Style {
        size: SOURCE_SIZE,
        weight: Weight::Regular,
        ..body
    };

    for line in &header_lines {
        l.draw_line(line, MARGIN, header_style);
        l.y += Layout::line_height(HEADER_SIZE);
    }

    if !cells.is_empty() {
        l.y += SPACING;
        let cell_top = l.y;
        for (idx, (label, is_root, value_lines)) in cells.iter().enumerate() {
            let x = MARGIN + idx as f32 * (cell_w + GAP);
            if idx > 0 {
                let cx = x - GAP / 2.0;
                let cy = cell_top + cell_h / 2.0;
                l.line((cx - 3.0, cy), (cx + 3.0, cy), 0.9, INK);
                l.line((cx, cy - 3.0), (cx, cy + 3.0), 0.9, INK);
            }
            if *is_root {
                l.line((x, cell_top), (x + cell_w, cell_top), 2.0, INK);
                l.line(
                    (x + cell_w, cell_top),
                    (x + cell_w, cell_top + cell_h),
                    2.0,
                    INK,
                );
                l.line(
                    (x + cell_w, cell_top + cell_h),
                    (x, cell_top + cell_h),
                    2.0,
                    INK,
                );
                l.line((x, cell_top + cell_h), (x, cell_top), 2.0, INK);
            } else {
                l.rect(x, cell_top, cell_w, cell_h);
            }
            l.y = cell_top + PAD_Y;
            l.draw_line(label, x + PAD_X, label_style);
            l.y += Layout::line_height(CELL_SIZE) + LABEL_GAP;
            for line in value_lines {
                l.draw_line(line, x + PAD_X, value_style);
                l.y += Layout::line_height(CELL_SIZE);
            }
        }
        l.y = cell_top + cell_h + SPACING;
    } else {
        l.y += SPACING;
    }

    for line in &family_lines {
        l.draw_line(line, MARGIN, family_style);
        l.y += Layout::line_height(FAMILY_SIZE);
    }
    l.y += SPACING;
    for line in &source_lines {
        l.draw_line(line, MARGIN, source_style);
        l.y += Layout::line_height(SOURCE_SIZE);
    }

    l.y += SPACING;
    true
}

/// The height of `text` wrapped to `width` in `size`.
fn text_height(l: &Layout<'_>, text: &str, weight: Weight, size: f32, width: f32) -> f32 {
    l.wrap(text, weight, size, width).len() as f32 * Layout::line_height(size)
}

/// The height of an empty row of a table to fill in.
const TABLE_ROW_H: f32 = 26.0;

/// The room a question's answer space needs on the page of its stem: its first line, its whole
/// table or chart (when that is never cut) or its box to answer in.
fn answer_start(l: &Layout<'_>, it: &SheetItem) -> f32 {
    match answer_space(it) {
        AnswerSpace::Lines(0) => 0.0,
        AnswerSpace::Lines(_) => 22.0,
        // One point spare: the table checks its own room again after the stem.
        AnswerSpace::Table(t) => l.answer_table_height(ITEM_INDENT, &t, TABLE_ROW_H) + 1.0,
        AnswerSpace::Organizer(o) => l.organizer_height(o, ITEM_INDENT).map_or(90.0, |h| h + 1.0),
        AnswerSpace::Box => 104.0,
    }
}

/// How tall a question prints up to the start of its answer space (the part [`pdf_item`] keeps
/// on one page): [`pdf_item_head`] drawn on a scratch layout and measured, so the height is the
/// one that prints. A hand-made estimate left out the teacher version's Bloom tag and measured
/// a support line without a label at the full width (#400 item 18). A head taller than a page
/// measures as one page.
fn head_height(l: &Layout<'_>, it: &SheetItem, teacher: bool) -> f32 {
    let mut scratch = Layout::new(l.fonts, l.bank);
    pdf_item_head(&mut scratch, it, teacher);
    if scratch.pages.len() > 1 {
        PAGE_ROOM
    } else {
        scratch.y - MARGIN
    }
}

/// A support box of a block as the PDF prints it, kept on one page when it fits (issue #289:
/// an organizer's heading stayed at the bottom of a page and its fields went to the next):
/// - a chart: its heading, its caption, then a two-column grid, each label beside a cell to
///   write in (or the given text);
/// - a checklist: its heading, then a box to tick before each line;
/// - anything else: 「Heading: first line」, then one line per line.
fn pdf_support(l: &mut Layout<'_>, s: &SheetSupport, body: Style) {
    if pdf_family(l, s, body) {
        return;
    }
    let lh = Layout::line_height(body.size);
    let heading = Style {
        weight: Weight::Bold,
        before: 4.0,
        after: 2.0,
        ..body
    };
    match &s.layout {
        Some(SupportLayout::Fields { caption, rows }) => {
            const PAD: f32 = 3.0;
            const SIZE: f32 = 10.5;
            let x = MARGIN + 8.0;
            let w = CONTENT_W - 8.0;
            let label_w = w * 0.36;
            let row_lh = Layout::line_height(SIZE);
            let cells: Vec<(Vec<String>, Vec<String>, f32)> = rows
                .iter()
                .map(|r| {
                    let label = l.wrap(&r.label, Weight::Bold, SIZE, label_w - 2.0 * PAD);
                    let given = l.wrap(&r.given, Weight::Regular, SIZE, w - label_w - 2.0 * PAD);
                    let lines = label.len().max(given.len()).max(1) as f32;
                    // An empty cell is room to write: at least two lines high.
                    let min = if r.given.is_empty() {
                        2.0 * row_lh
                    } else {
                        row_lh
                    };
                    let h = (lines * row_lh).max(min) + 2.0 * PAD;
                    (label, given, h)
                })
                .collect();
            let caption_h: f32 = caption
                .iter()
                .map(|c| text_height(l, c, Weight::Regular, body.size, w) + 2.0)
                .sum();
            let grid_h: f32 = cells.iter().map(|c| c.2).sum();
            l.ensure(
                (heading.before + lh + heading.after + caption_h + grid_h + 8.0).min(PAGE_ROOM),
            );
            l.paragraph(&s.heading, heading);
            for c in caption {
                l.paragraph(
                    c,
                    Style {
                        indent: 8.0,
                        after: 2.0,
                        ..body
                    },
                );
            }
            l.y += 2.0;
            for (label, given, h) in cells {
                l.ensure(h);
                let top = l.y;
                l.rect(x, top, w, h);
                l.line((x + label_w, top), (x + label_w, top + h), 0.6, RULE);
                let cell = Style { size: SIZE, ..body };
                for (k, line) in label.iter().enumerate() {
                    l.y = top + PAD + k as f32 * row_lh;
                    l.draw_line(
                        line,
                        x + PAD,
                        Style {
                            weight: Weight::Bold,
                            ..cell
                        },
                    );
                }
                for (k, line) in given.iter().enumerate() {
                    l.y = top + PAD + k as f32 * row_lh;
                    l.draw_line(line, x + label_w + PAD, cell);
                }
                l.y = top + h;
            }
            l.y += 6.0;
        }
        Some(SupportLayout::Checklist { items }) => {
            const TICK: f32 = 8.0;
            let indent = 8.0 + TICK + 6.0;
            let heights: Vec<f32> = items
                .iter()
                .map(|i| text_height(l, i, Weight::Regular, body.size, CONTENT_W - indent) + 2.0)
                .collect();
            let total: f32 = heights.iter().sum();
            l.ensure((heading.before + lh + heading.after + total).min(PAGE_ROOM));
            l.paragraph(&s.heading, heading);
            for (item, h) in items.iter().zip(heights) {
                l.ensure(h);
                let top = l.y;
                l.rect(MARGIN + 8.0, top + (lh - TICK) / 2.0, TICK, TICK);
                l.paragraph(
                    item,
                    Style {
                        indent,
                        after: 2.0,
                        ..body
                    },
                );
            }
            l.y += 2.0;
        }
        None => {
            let (first, rest) = box_lines(&s.content);
            let label = format!("{}: ", s.heading);
            let total = heading.before
                + text_height(
                    l,
                    &format!("{label}{first}"),
                    Weight::Regular,
                    body.size,
                    CONTENT_W,
                )
                + heading.after
                + rest[..lines_kept(&rest)]
                    .iter()
                    .map(|r| text_height(l, r, Weight::Regular, body.size, CONTENT_W - 8.0) + 2.0)
                    .sum::<f32>();
            l.ensure(total.min(PAGE_ROOM));
            l.labelled(
                &label,
                first,
                Style {
                    before: 4.0,
                    after: 2.0,
                    ..body
                },
                Weight::Bold,
            );
            for line in rest {
                l.paragraph(
                    line,
                    Style {
                        indent: 8.0,
                        after: 2.0,
                        ..body
                    },
                );
            }
        }
    }
}

/// How far a question's stem and what prints under it sit from the margin.
const ITEM_INDENT: f32 = 20.0;

/// Draws one part of a question. The overlay version marks each part this version adds with a
/// coloured bar beside it.
fn with_bar(
    l: &mut Layout<'_>,
    it: &SheetItem,
    part: AddedPart,
    draw: impl FnOnce(&mut Layout<'_>),
) {
    let from = l.here();
    draw(l);
    if let Some(kind) = added_on(it, part) {
        l.added_bar(from, MARGIN + ITEM_INDENT - 6.0, kind);
    }
}

fn pdf_item(l: &mut Layout<'_>, it: &SheetItem, teacher: bool) {
    let body = Style::body();
    let indent = ITEM_INDENT;
    // Keep the question together on one page when it fits: its number, stem, choices, support,
    // hint, frame and the start of its answer space (issue #289: stems were cut by the page
    // break). One taller than a page starts on a new page.
    l.y += 6.0;
    l.ensure((head_height(l, it, teacher) + answer_start(l, it)).min(PAGE_ROOM));
    pdf_item_head(l, it, teacher);
    match answer_space(it) {
        AnswerSpace::Table(t) => l.answer_table(indent, &t, TABLE_ROW_H),
        AnswerSpace::Organizer(o) => {
            with_bar(l, it, AddedPart::Organizer, |l| l.organizer(o, indent))
        }
        AnswerSpace::Box => l.grid(indent, 1, 1, 96.0, &[]),
        AnswerSpace::Lines(n) => l.answer_lines(n, indent),
    }
    let gold = Style {
        color: GOLD,
        indent,
        size: 10.5,
        before: 2.0,
        after: 1.0,
        ..body
    };
    for x in item_extras(it, teacher) {
        let style = if x.italic {
            Style {
                weight: Weight::Italic,
                ..gold
            }
        } else {
            gold
        };
        l.labelled(x.label, &x.text, style, Weight::Bold);
    }
}

/// A question up to its answer space: its number, stem, the teacher version's Bloom tag,
/// choices, support, hint and frame, with the overlay version's bars beside what it adds.
fn pdf_item_head(l: &mut Layout<'_>, it: &SheetItem, teacher: bool) {
    let body = Style::body();
    let indent = ITEM_INDENT;
    let no = format!("{}.", it.no);
    l.draw_line(
        &no,
        MARGIN,
        Style {
            weight: Weight::Bold,
            ..body
        },
    );
    let lines = l.wrap(&it.prompt, Weight::Regular, body.size, CONTENT_W - indent);
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            l.ensure(Layout::line_height(body.size));
        }
        l.draw_line(line, MARGIN + indent, body);
        l.y += Layout::line_height(body.size);
    }
    if let Some(tag) = bloom_tag(it).filter(|_| teacher) {
        l.paragraph(
            &tag,
            Style {
                color: GOLD,
                size: 9.5,
                indent,
                after: 1.0,
                ..body
            },
        );
    }
    for (i, o) in it.options.iter().enumerate() {
        l.paragraph(
            &printed_option(o, i),
            Style {
                indent: indent + 14.0,
                after: 1.0,
                ..body
            },
        );
    }
    let supplied = Style {
        size: 10.5,
        indent,
        before: 2.0,
        after: 1.0,
        ..body
    };
    with_bar(l, it, AddedPart::Start, |l| {
        if !it.start.is_empty() {
            l.labelled(label::START, &it.start.join(" "), supplied, Weight::Bold);
        }
    });
    with_bar(l, it, AddedPart::Support, |l| {
        for (label, text) in it.support.iter().flat_map(support_lines) {
            // A line without a label sits further in.
            let style = if label.is_empty() {
                Style {
                    indent: indent + 14.0,
                    ..supplied
                }
            } else {
                supplied
            };
            l.labelled(&label, &text, style, Weight::Bold);
        }
    });
    with_bar(l, it, AddedPart::Hint, |l| {
        if let Some(h) = &it.hint {
            let style = Style {
                weight: Weight::Italic,
                color: MUTED,
                ..supplied
            };
            l.labelled(hint_label(h), h, style, Weight::Bold);
        }
    });
    with_bar(l, it, AddedPart::Frame, |l| {
        if let Some(f) = &it.frame {
            l.labelled(label::FRAME, f, supplied, Weight::Bold);
        }
    });
    with_bar(l, it, AddedPart::Share, |l| {
        if let Some(share) = &it.share {
            l.labelled(label::SHARE, share, supplied, Weight::Bold);
        }
    });
}

/// Key Vocabulary: inside its block, or once after the last block (字詞表放在學習單最後). Content and
/// Academic side by side, each a `Word | POS | Meaning` table (one group: the full width).
fn pdf_words(l: &mut Layout<'_>, words: &[SheetWord], teacher: bool, body: Style) {
    if words.is_empty() {
        return;
    }
    l.paragraph(
        label::KEY_VOCAB,
        Style {
            weight: Weight::Bold,
            before: 6.0,
            after: 2.0,
            ..body
        },
    );
    l.vocab_columns(&vocab_groups(words), teacher);
}

/// A block's heading, its Bloom line and its instructions.
fn pdf_block_head(l: &mut Layout<'_>, b: &SheetBlock, heading_style: Style) {
    let body = Style::body();
    l.paragraph(&heading(b), heading_style);
    if let Some(summary) = &b.bloom_summary {
        l.paragraph(
            summary,
            Style {
                color: GOLD,
                size: 9.5,
                after: 3.0,
                ..body
            },
        );
    }
    if !b.instructions.is_empty() {
        l.paragraph(
            &b.instructions,
            Style {
                weight: Weight::Italic,
                after: 3.0,
                ..body
            },
        );
    }
}

/// The room a block's heading needs so it does not stand alone at the foot of a page: the
/// heading and instructions, with the first question when it comes right after them.
fn block_start(l: &Layout<'_>, b: &SheetBlock, heading_style: Style, teacher: bool) -> f32 {
    let mut scratch = Layout::new(l.fonts, l.bank);
    pdf_block_head(&mut scratch, b, heading_style);
    let head = scratch.y - MARGIN;
    let between = !b.images.is_empty()
        || !b.steps_lead.is_empty()
        || !b.steps.is_empty()
        || !b.vocabulary.is_empty()
        || !b.original_text.is_empty()
        || !b.supports.is_empty()
        || block_answer_lines(b).is_some();
    match b.items.first() {
        Some(it) if scratch.pages.len() == 1 && !between => {
            head + 6.0 + head_height(l, it, teacher) + answer_start(l, it) + 1.0
        }
        _ => head,
    }
}

/// One block: its heading and everything under it.
fn pdf_block(l: &mut Layout<'_>, b: &SheetBlock, heading_style: Style, teacher: bool, body: Style) {
    // Keep a heading with what follows it.
    l.ensure(block_start(l, b, heading_style, teacher).clamp(80.0, PAGE_ROOM));
    pdf_block_head(l, b, heading_style);
    for img in &b.images {
        l.picture(img, teacher);
    }
    if !b.steps_lead.is_empty() {
        l.paragraph(&b.steps_lead, Style { after: 1.0, ..body });
    }
    for (i, s) in b.steps.iter().enumerate() {
        l.paragraph(
            &step_text(i, s),
            Style {
                color: MUTED,
                size: 10.5,
                indent: 8.0,
                after: 1.0,
                ..body
            },
        );
    }
    pdf_words(l, &b.vocabulary, teacher, body);
    if !b.original_text.is_empty() {
        l.paragraph(
            ORIGINAL_TEXT,
            Style {
                weight: Weight::Bold,
                before: 6.0,
                after: 2.0,
                ..body
            },
        );
        for p in &b.original_text {
            l.paragraph(
                p,
                Style {
                    indent: 8.0,
                    after: 3.0,
                    ..body
                },
            );
        }
    }
    for s in &b.supports {
        let from = l.here();
        pdf_support(l, s, body);
        if let Some(kind) = s.added {
            l.added_bar(from, MARGIN + 2.0, kind);
        }
    }
    if let Some(n) = block_answer_lines(b) {
        l.answer_lines(n, 0.0);
    }
    for it in &b.items {
        pdf_item(l, it, teacher);
    }
    if !b.glosses.is_empty() {
        l.ensure(40.0);
        l.paragraph(
            GLOSSARY,
            Style {
                weight: Weight::Bold,
                before: 8.0,
                after: 2.0,
                ..body
            },
        );
        for g in &b.glosses {
            let from = l.here();
            l.labelled(
                &format!("{} ", g.word),
                &g.text(),
                Style {
                    indent: 8.0,
                    after: 1.0,
                    ..body
                },
                Weight::Bold,
            );
            if g.added {
                l.added_bar(from, MARGIN + 2.0, AddedKind::Gloss);
            }
        }
    }
    if let Some(n) = &b.teacher_notes {
        l.labelled(
            label::TEACHER_NOTES,
            n,
            Style {
                color: GOLD,
                size: 10.5,
                before: 6.0,
                ..body
            },
            Weight::Bold,
        );
    }
}

pub(crate) fn layout_sheet(l: &mut Layout<'_>, sheet: &Sheet) {
    let teacher = sheet.audience == Audience::Teacher;
    let body = Style::body();
    l.paragraph(
        &sheet.title,
        Style {
            weight: Weight::Bold,
            size: 19.0,
            after: 4.0,
            ..body
        },
    );
    if teacher {
        let note = Style {
            size: 9.0,
            color: GOLD,
            after: 2.0,
            ..body
        };
        l.paragraph(&teacher_banner(sheet), note);
        if let Some(tiering) = &sheet.tiering_note {
            l.paragraph(tiering, note);
        }
        if let Some(reason) = &sheet.design_reason {
            l.paragraph(&format!("設計理由：{reason}"), note);
        }
        if let Some(o) = &sheet.overlay {
            l.overlay_card(o, body);
        }
    }
    l.paragraph(
        &meta_line(sheet),
        Style {
            size: 10.0,
            color: MUTED,
            before: 4.0,
            after: 6.0,
            ..body
        },
    );
    l.rule(MARGIN, PAGE_W - MARGIN, 1.2, INK);
    l.y += 8.0;
    let heading_style = Style {
        weight: Weight::Bold,
        size: 13.0,
        before: 12.0,
        after: 3.0,
        ..body
    };
    if !sheet.objectives.is_empty() {
        l.ensure(60.0);
        l.paragraph(label::TODAY_I_CAN, heading_style);
        for (i, o) in sheet.objectives.iter().enumerate() {
            l.labelled(
                &format!("{}. ", i + 1),
                printed_objective(o),
                Style {
                    indent: 8.0,
                    ..body
                },
                Weight::Regular,
            );
        }
    }
    for b in &sheet.blocks {
        pdf_block(l, b, heading_style, teacher, body);
    }
    pdf_words(l, &sheet.end_words, teacher, body);
    if let Some(t) = &sheet.end_text {
        l.page_break();
        l.paragraph(
            &t.title,
            Style {
                weight: Weight::Bold,
                size: 13.0,
                after: 6.0,
                ..body
            },
        );
        for (i, p) in t.paragraphs.iter().enumerate() {
            l.paragraph(&format!("[{}] {}", i + 1, p), Style { after: 4.0, ..body });
        }
    }
    // 句型學習單: the rule comes after everything, on a page of its own.
    if let Some(b) = &sheet.last_page {
        l.page_break();
        pdf_block(l, b, heading_style, teacher, body);
    }
}

pub fn pdf(sheet: &Sheet) -> Result<Vec<u8>, ExportError> {
    pdf_with_images(sheet, &ImageBank::new())
}

/// The PDF of a sheet with its pictures (a picture missing from `images`, or one that cannot be
/// read, prints as a box).
pub fn pdf_with_images(sheet: &Sheet, images: &ImageBank) -> Result<Vec<u8>, ExportError> {
    let fonts = Fonts::new(cjk_font_data())?;
    let mut layout = Layout::new(&fonts, images);
    layout_sheet(&mut layout, sheet);
    if fonts.missing_cjk.get() {
        return Err(ExportError::NoCjkFont);
    }
    let total = layout.pages.len();
    let footer = Style {
        size: 9.0,
        color: MUTED,
        ..Style::body()
    };
    for (i, page) in layout.pages.iter_mut().enumerate() {
        let text = match footer_label(sheet) {
            Some(label) => format!("{label} · {}/{}", i + 1, total),
            None => format!("{}/{}", i + 1, total),
        };
        let w = fonts.width(Weight::Regular, &text, footer.size);
        page.push(Op::Text {
            x: PAGE_W - MARGIN - w,
            y: PAGE_H - MARGIN + 18.0,
            face: Weight::Regular as u8,
            size: footer.size,
            color: footer.color,
            text,
        });
    }

    let mut document = Document::new();
    document.set_metadata(
        krilla::metadata::Metadata::new()
            .title(sheet.title.clone())
            .language("en".to_string())
            .creator("Manna".to_string()),
    );
    let fill = |c: Rgb| Fill {
        paint: rgb::Color::new(c.0, c.1, c.2).into(),
        opacity: NormalizedF32::ONE,
        rule: Default::default(),
    };
    let stroke = |c: Rgb, width: f32| Stroke {
        paint: rgb::Color::new(c.0, c.1, c.2).into(),
        width,
        ..Default::default()
    };
    // Every picture is embedded once, however often it is drawn.
    let mut embedded: HashMap<i64, Option<krilla::image::Image>> = HashMap::new();
    for ops in &layout.pages {
        let settings =
            PageSettings::from_wh(PAGE_W, PAGE_H).ok_or_else(|| anyhow::anyhow!("page size"))?;
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        for op in ops {
            match op {
                Op::Text {
                    x,
                    y,
                    face,
                    size,
                    color,
                    text,
                } => {
                    surface.set_stroke(None);
                    surface.set_fill(Some(fill(*color)));
                    surface.draw_text(
                        Point::from_xy(*x, *y),
                        fonts.by_id(*face).font.clone(),
                        *size,
                        text,
                        false,
                        TextDirection::Auto,
                    );
                }
                Op::Line {
                    x1,
                    y1,
                    x2,
                    y2,
                    width,
                    color,
                } => {
                    let mut pb = PathBuilder::new();
                    pb.move_to(*x1, *y1);
                    pb.line_to(*x2, *y2);
                    if let Some(path) = pb.finish() {
                        surface.set_fill(None);
                        surface.set_stroke(Some(stroke(*color, *width)));
                        surface.draw_path(&path);
                    }
                }
                Op::Rect { x, y, w, h } => {
                    let mut pb = PathBuilder::new();
                    if let Some(rect) = Rect::from_xywh(*x, *y, *w, *h) {
                        pb.push_rect(rect);
                    }
                    if let Some(path) = pb.finish() {
                        surface.set_fill(None);
                        surface.set_stroke(Some(stroke(RULE, 0.6)));
                        surface.draw_path(&path);
                    }
                }
                Op::Ellipse { cx, cy, rx, ry } => {
                    // Four cubic Béziers (κ ≈ 0.5523 of the radius to the control points).
                    let (k, cx, cy, rx, ry) = (0.552_284_8_f32, *cx, *cy, *rx, *ry);
                    let mut pb = PathBuilder::new();
                    pb.move_to(cx + rx, cy);
                    pb.cubic_to(cx + rx, cy + k * ry, cx + k * rx, cy + ry, cx, cy + ry);
                    pb.cubic_to(cx - k * rx, cy + ry, cx - rx, cy + k * ry, cx - rx, cy);
                    pb.cubic_to(cx - rx, cy - k * ry, cx - k * rx, cy - ry, cx, cy - ry);
                    pb.cubic_to(cx + k * rx, cy - ry, cx + rx, cy - k * ry, cx + rx, cy);
                    pb.close();
                    if let Some(path) = pb.finish() {
                        surface.set_fill(None);
                        surface.set_stroke(Some(stroke(INK, 0.9)));
                        surface.draw_path(&path);
                    }
                }
                Op::Image { x, y, w, h, id } => {
                    let image = embedded.entry(*id).or_insert_with(|| {
                        images.get(id).and_then(|p| {
                            krilla::image::Image::from_jpeg(p.bytes.clone().into(), true).ok()
                        })
                    });
                    if let (Some(image), Some(size)) = (image.clone(), Size::from_wh(*w, *h)) {
                        surface.push_transform(&Transform::from_translate(*x, *y));
                        surface.draw_image(image, size);
                        surface.pop();
                    }
                }
            }
        }
        surface.finish();
        page.finish();
    }
    document
        .finish()
        .map_err(|e| ExportError::Other(anyhow::anyhow!("PDF: {e:?}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::assemble::project;
    use crate::worksheet::{Audience, Block, Bloom, Content, Item, Level};

    /// The teacher version (in 基礎版, which prints the hint) of a question with a Bloom tag.
    fn tagged() -> SheetItem {
        let content = Content {
            blocks: vec![Block {
                id: "b1".into(),
                items: vec![Item {
                    id: "i1".into(),
                    answer_format: Some("簡答題".into()),
                    prompt: "Why does the writer compare trust to an umbrella?".into(),
                    levels: Level::ALL.to_vec(),
                    bloom: Some(Bloom::Analyze),
                    hint: "Think about what an umbrella does.".into(),
                    ..Item::default()
                }],
                ..Block::default()
            }],
            levels: Level::ALL.to_vec(),
            ..Content::default()
        };
        project("T", &content, Level::Basic, Audience::Teacher).blocks[0].items[0].clone()
    }

    #[test]
    fn a_question_is_kept_together_by_the_height_it_prints() {
        let fonts = Fonts::new(None).unwrap();
        let bank = ImageBank::new();
        let it = tagged();
        let probe = Layout::new(&fonts, &bank);
        let teacher = head_height(&probe, &it, true);
        let student = head_height(&probe, &it, false);
        assert!(
            teacher > student,
            "the Bloom tag counts: {teacher} vs {student}"
        );
        let room = teacher + answer_start(&probe, &it);
        // `spare`: what the page has left beyond the room the question keeps.
        for (spare, moves) in [(-1.0, true), (1.0, false)] {
            let mut l = Layout::new(&fonts, &bank);
            l.y = PAGE_H - MARGIN - 14.0 - 6.0 - room - spare;
            pdf_item(&mut l, &it, true);
            let page_of = |needle: &str| {
                l.pages
                    .iter()
                    .position(|ops| {
                        ops.iter()
                            .any(|op| matches!(op, Op::Text { text, .. } if text.contains(needle)))
                    })
                    .unwrap_or_else(|| panic!("no {needle}"))
            };
            assert_eq!(page_of("1."), usize::from(moves), "spare {spare}");
            assert_eq!(
                page_of("Bloom"),
                page_of("1."),
                "the tag stays with its question"
            );
            assert_eq!(page_of("umbrella does"), page_of("1."), "so does the hint");
        }
    }
    /// Wherever the page ends, a table or a concept map is on the page of its question and of
    /// the heading above it.
    #[test]
    fn a_table_or_a_concept_map_stays_with_its_question_and_heading() {
        use crate::worksheet::{ItemTable, Organizer, OrganizerKind};
        let fonts = Fonts::new(None).unwrap();
        let bank = ImageBank::new();
        let short = |id: usize| Item {
            id: format!("i{id}"),
            levels: vec![Level::Standard],
            prompt: "Say your name.".into(),
            answer_format: Some("填空題".into()),
            ..Item::default()
        };
        let table = Item {
            answer_format: Some("表格整理".into()),
            table: Some(ItemTable {
                columns: vec!["I can use it".into(), "It is new to me".into()],
                rows: 5,
                label_heading: String::new(),
                row_labels: Vec::new(),
            }),
            ..short(100)
        };
        let map = |kind| Item {
            answer_format: Some("圖像組織".into()),
            organizer: Some(Organizer::new(kind)),
            ..short(100)
        };
        let maps = [OrganizerKind::MindMap, OrganizerKind::ConceptMap].map(map);
        for drawn in std::iter::once(table).chain(maps) {
            let mut moved = false;
            for before in 0..45 {
                let block = |id: &str, title: &str, items: Vec<Item>| Block {
                    id: id.into(),
                    title: title.into(),
                    instructions: "Work alone.".into(),
                    items,
                    ..Block::default()
                };
                let last = Item {
                    prompt: "How well do you know each word?".into(),
                    ..drawn.clone()
                };
                let content = Content {
                    blocks: vec![
                        block("b1", "First", (0..before).map(short).collect()),
                        block("b2", "Second", vec![last]),
                    ],
                    levels: vec![Level::Standard],
                    ..Content::default()
                };
                let sheet = project("T", &content, Level::Standard, Audience::Student);
                let mut l = Layout::new(&fonts, &bank);
                layout_sheet(&mut l, &sheet);
                let page_of = |test: &dyn Fn(&Op) -> bool| {
                    let has = |ops: &Vec<Op>| ops.iter().any(test);
                    l.pages.iter().position(has).unwrap()
                };
                let text = |op: &Op, needle: &str| matches!(op, Op::Text { text, .. } if text.contains(needle));
                let stem = page_of(&|op| text(op, "How well"));
                let box_at = page_of(&|op| matches!(op, Op::Rect { .. }));
                assert_eq!(stem, box_at, "{before} questions before");
                let heading = page_of(&|op| text(op, "Second"));
                assert_eq!(heading, stem, "{before} questions before");
                moved |= stem > 0;
            }
            assert!(moved, "it reached the second page");
        }
    }

    /// A row per word of a long 單字學習單 (#687): the table starts under its question and goes
    /// on over the pages, each part under the headings, with every word once.
    #[test]
    fn a_table_taller_than_a_page_goes_on_over_the_next() {
        use crate::worksheet::ItemTable;
        let fonts = Fonts::new(None).unwrap();
        let bank = ImageBank::new();
        let words: Vec<String> = (0..60).map(|i| format!("word-{i:02}")).collect();
        let content = Content {
            blocks: vec![Block {
                id: "b1".into(),
                title: "Before You Start".into(),
                items: vec![Item {
                    id: "i1".into(),
                    levels: vec![Level::Standard],
                    prompt: "How well do you know each word?".into(),
                    answer_format: Some("表格整理".into()),
                    table: Some(ItemTable {
                        columns: vec!["I can use it".into(), "It is new to me".into()],
                        rows: 60,
                        label_heading: "Word".into(),
                        row_labels: words.clone(),
                    }),
                    ..Item::default()
                }],
                ..Block::default()
            }],
            levels: vec![Level::Standard],
            ..Content::default()
        };
        let sheet = project("T", &content, Level::Standard, Audience::Student);
        let mut l = Layout::new(&fonts, &bank);
        layout_sheet(&mut l, &sheet);
        let texts = |ops: &[Op]| -> Vec<String> {
            ops.iter()
                .filter_map(|op| match op {
                    Op::Text { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .collect()
        };
        let pages: Vec<Vec<String>> = l.pages.iter().map(|p| texts(p)).collect();
        assert_eq!(pages.len(), 3);
        assert!(pages[0].iter().any(|t| t.contains("How well")));
        let printed: Vec<&String> = pages
            .iter()
            .flatten()
            .filter(|t| t.starts_with("word-"))
            .collect();
        assert_eq!(printed, words.iter().collect::<Vec<_>>());
        for (page, ops) in pages.iter().zip(&l.pages) {
            assert!(page.iter().any(|t| t == "I can use it"));
            let lowest = ops.iter().fold(0.0f32, |low, op| match op {
                Op::Rect { y, h, .. } => low.max(y + h),
                _ => low,
            });
            assert!(lowest <= PAGE_H - MARGIN, "{lowest}");
        }
    }
}
