use super::super::docx::word_cell;
use super::super::*;
use super::fonts::*;
pub(crate) const INK: Rgb = (28, 28, 28);
pub(super) const MUTED: Rgb = (89, 89, 89);
pub(crate) const RULE: Rgb = (140, 140, 140);
pub(crate) const GOLD: Rgb = (122, 82, 0);

pub(crate) enum Op {
    Text {
        x: f32,
        y: f32,
        face: u8,
        size: f32,
        color: Rgb,
        text: String,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        width: f32,
        color: Rgb,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
    /// An ellipse outline (a circle of a Venn diagram), centred at (cx, cy).
    Ellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
    },
    /// A stored picture (by `image_id`), its top-left corner at (x, y).
    Image {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        id: i64,
    },
}

pub(super) const PAGE_W: f32 = 595.28;
pub(super) const PAGE_H: f32 = 841.89;
pub(crate) const MARGIN: f32 = 56.7;
pub(crate) const CONTENT_W: f32 = PAGE_W - 2.0 * MARGIN;
/// The height a page holds between its margins (what [`Layout::ensure`] leaves room for): a
/// thing to keep together that is taller than this starts on a new page and runs over.
pub(super) const PAGE_ROOM: f32 = PAGE_H - 2.0 * MARGIN - 14.0;
const TABLE_HEAD_SIZE: f32 = 10.0;
const TABLE_PAD: f32 = 3.0;
/// The rows a table taller than a page keeps with its headings and its question.
const FIRST_ROWS: u8 = 3;

#[derive(Clone, Copy)]
pub(crate) struct Style {
    pub(crate) weight: Weight,
    pub(crate) size: f32,
    pub(crate) color: Rgb,
    pub(crate) indent: f32,
    pub(crate) before: f32,
    pub(crate) after: f32,
}

impl Style {
    pub(crate) fn body() -> Self {
        Self {
            weight: Weight::Regular,
            size: 11.5,
            color: INK,
            indent: 0.0,
            before: 0.0,
            after: 3.0,
        }
    }
}

pub(crate) struct Layout<'a> {
    pub(crate) fonts: &'a Fonts,
    pub(crate) pages: Vec<Vec<Op>>,
    pub(crate) y: f32,
    pub(crate) bank: &'a ImageBank,
}

/// A picture is at most this wide (share of the text width) and tall (points) on the page.
const PDF_IMAGE_SHARE: f32 = 0.62;
const PDF_IMAGE_MAX_H: f32 = 210.0;
/// The empty box of a slot without a picture.
const PDF_BOX_H: f32 = 110.0;

impl<'a> Layout<'a> {
    pub(crate) fn new(fonts: &'a Fonts, bank: &'a ImageBank) -> Self {
        Self {
            fonts,
            pages: vec![Vec::new()],
            y: MARGIN,
            bank,
        }
    }

    /// One picture of a block, centred: the picture or an empty box (the purpose inside in the
    /// teacher version), its caption, and in the teacher version a label under a generated one.
    pub(crate) fn picture(&mut self, img: &SheetImage, teacher: bool) {
        let max_w = CONTENT_W * PDF_IMAGE_SHARE;
        let picture = img
            .image_id
            .and_then(|id| self.bank.get(&id).map(|p| (id, p.width, p.height)));
        let caption_h = if img.caption.trim().is_empty() {
            0.0
        } else {
            16.0
        };
        self.y += 6.0;
        match picture {
            Some((id, pw, ph)) => {
                let (pw, ph) = (pw.max(1) as f32, ph.max(1) as f32);
                let mut w = max_w;
                let mut h = w * ph / pw;
                if h > PDF_IMAGE_MAX_H {
                    h = PDF_IMAGE_MAX_H;
                    w = h * pw / ph;
                }
                self.ensure(h + caption_h + 8.0);
                let x = MARGIN + (CONTENT_W - w) / 2.0;
                let y = self.y;
                self.ops().push(Op::Image { x, y, w, h, id });
                self.y += h + 4.0;
            }
            None => {
                self.ensure(PDF_BOX_H + caption_h + 8.0);
                let x = MARGIN + (CONTENT_W - max_w) / 2.0;
                let top = self.y;
                self.rect(x, top, max_w, PDF_BOX_H);
                let text = placeholder_text(img);
                if !text.is_empty() {
                    let style = Style {
                        size: 10.0,
                        color: MUTED,
                        ..Style::body()
                    };
                    let mut lines = self.wrap(&text, style.weight, style.size, max_w - 16.0);
                    lines.truncate(5);
                    self.text_block(&lines, x + 8.0, top + 8.0, style);
                }
                self.y = top + PDF_BOX_H + 4.0;
            }
        }
        let centred = |l: &mut Self, text: &str, style: Style| {
            for line in l.wrap(text, style.weight, style.size, CONTENT_W) {
                let w = l.fonts.width(style.weight, &line, style.size);
                l.ensure(Self::line_height(style.size));
                l.draw_line(&line, MARGIN + (CONTENT_W - w) / 2.0, style);
                l.y += Self::line_height(style.size);
            }
        };
        if !img.caption.trim().is_empty() {
            let style = Style {
                weight: Weight::Italic,
                size: 10.5,
                ..Style::body()
            };
            centred(self, img.caption.trim(), style);
        }
        if teacher && img.ai_generated && picture.is_some() {
            let style = Style {
                size: 8.5,
                color: GOLD,
                ..Style::body()
            };
            centred(self, AI_LABEL, style);
        }
        self.y += 4.0;
    }

    pub(crate) fn ops(&mut self) -> &mut Vec<Op> {
        self.pages.last_mut().expect("a page")
    }

    fn new_page(&mut self) {
        self.pages.push(Vec::new());
        self.y = MARGIN;
    }

    /// Starts a new page unless this one is still empty (「列印時附上課文」 starts on its own page).
    pub(super) fn page_break(&mut self) {
        if self.y > MARGIN + 1.0 {
            self.new_page();
        }
    }

    /// Starts a new page unless `h` more points fit on this one.
    pub(crate) fn ensure(&mut self, h: f32) {
        if self.y + h > PAGE_H - MARGIN - 14.0 && self.y > MARGIN + 1.0 {
            self.new_page();
        }
    }

    /// Breaks `text` into lines of at most `width`: at spaces, and around Chinese characters.
    pub(crate) fn wrap(&self, text: &str, weight: Weight, size: f32, width: f32) -> Vec<String> {
        let mut lines = Vec::new();
        for raw in text.split('\n') {
            // (token, whether a space came before it)
            let mut tokens: Vec<(String, bool)> = Vec::new();
            let mut current = String::new();
            let mut current_space = false;
            let mut space = false;
            for c in raw.chars() {
                if c.is_whitespace() {
                    if !current.is_empty() {
                        tokens.push((std::mem::take(&mut current), current_space));
                    }
                    space = true;
                } else if is_cjk(c) {
                    if !current.is_empty() {
                        tokens.push((std::mem::take(&mut current), current_space));
                    }
                    tokens.push((c.to_string(), space));
                    space = false;
                } else {
                    if current.is_empty() {
                        current_space = space;
                        space = false;
                    }
                    current.push(c);
                }
            }
            if !current.is_empty() {
                tokens.push((current, current_space));
            }
            let space_w = self.fonts.width(weight, " ", size);
            let mut line = String::new();
            let mut line_w = 0.0;
            for (token, space_before) in tokens {
                let w = self.fonts.width(weight, &token, size);
                let gap = if line.is_empty() || !space_before {
                    0.0
                } else {
                    space_w
                };
                if !line.is_empty() && line_w + gap + w > width {
                    lines.push(std::mem::take(&mut line));
                    line_w = 0.0;
                }
                if line.is_empty() && w > width {
                    // A single token longer than the line: break it by characters.
                    for c in token.chars() {
                        let cw = self.fonts.width(weight, &c.to_string(), size);
                        if !line.is_empty() && line_w + cw > width {
                            lines.push(std::mem::take(&mut line));
                            line_w = 0.0;
                        }
                        line.push(c);
                        line_w += cw;
                    }
                    continue;
                }
                if !line.is_empty() && space_before {
                    line.push(' ');
                    line_w += space_w;
                }
                line.push_str(&token);
                line_w += w;
            }
            lines.push(line);
        }
        lines
    }

    /// Draws one line at the current position, split into runs by font.
    pub(crate) fn draw_line(&mut self, text: &str, x: f32, style: Style) {
        let baseline = self.y + style.size * 0.95;
        let mut runs: Vec<(u8, String)> = Vec::new();
        for c in text.chars() {
            let (id, _) = self.fonts.pick(style.weight, c);
            match runs.last_mut() {
                Some((last, s)) if *last == id => s.push(c),
                _ => runs.push((id, c.to_string())),
            }
        }
        let mut cx = x;
        for (id, s) in runs {
            let w: f32 = s
                .chars()
                .map(|c| self.fonts.by_id(id).advance(c, style.size))
                .sum();
            self.ops().push(Op::Text {
                x: cx,
                y: baseline,
                face: id,
                size: style.size,
                color: style.color,
                text: s,
            });
            cx += w;
        }
    }

    pub(crate) fn line_height(size: f32) -> f32 {
        size * 1.38
    }

    pub(crate) fn paragraph(&mut self, text: &str, style: Style) {
        if text.trim().is_empty() {
            return;
        }
        self.y += style.before;
        let lines = self.wrap(text, style.weight, style.size, CONTENT_W - style.indent);
        for line in lines {
            self.ensure(Self::line_height(style.size));
            self.draw_line(&line, MARGIN + style.indent, style);
            self.y += Self::line_height(style.size);
        }
        self.y += style.after;
    }

    /// A label in another weight followed by text, wrapped together (e.g. "Answer: …"). Each
    /// line of the text starts on a line of its own.
    pub(super) fn labelled(&mut self, label: &str, text: &str, style: Style, label_weight: Weight) {
        self.y += style.before;
        let label_w = self.fonts.width(label_weight, label, style.size);
        let width = CONTENT_W - style.indent;
        let (opening, others) = text.split_once('\n').unwrap_or((text, ""));
        let mut lines = self.wrap(opening, style.weight, style.size, width - label_w);
        if lines.is_empty() {
            lines.push(String::new());
        }
        let first = lines.remove(0);
        self.ensure(Self::line_height(style.size));
        self.draw_line(
            label,
            MARGIN + style.indent,
            Style {
                weight: label_weight,
                ..style
            },
        );
        self.draw_line(&first, MARGIN + style.indent + label_w, style);
        self.y += Self::line_height(style.size);
        for rest in [lines.join(" ").as_str(), others] {
            if rest.is_empty() {
                continue;
            }
            for line in self.wrap(rest, style.weight, style.size, width) {
                self.ensure(Self::line_height(style.size));
                self.draw_line(&line, MARGIN + style.indent, style);
                self.y += Self::line_height(style.size);
            }
        }
        self.y += style.after;
    }

    /// Lines drawn at (x, y) as their tops; returns the height used.
    pub(crate) fn text_block(&mut self, lines: &[String], x: f32, y: f32, style: Style) -> f32 {
        let saved = self.y;
        self.y = y;
        for l in lines {
            self.draw_line(l, x, style);
            self.y += Self::line_height(style.size);
        }
        self.y = saved;
        lines.len() as f32 * Self::line_height(style.size)
    }

    pub(crate) fn rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.ops().push(Op::Rect { x, y, w, h });
    }

    pub(crate) fn line(&mut self, from: (f32, f32), to: (f32, f32), width: f32, color: Rgb) {
        self.ops().push(Op::Line {
            x1: from.0,
            y1: from.1,
            x2: to.0,
            y2: to.1,
            width,
            color,
        });
    }

    pub(crate) fn rule(&mut self, x1: f32, x2: f32, width: f32, color: Rgb) {
        self.line((x1, self.y), (x2, self.y), width, color);
    }

    pub(super) fn answer_lines(&mut self, n: u8, indent: f32) {
        for _ in 0..n {
            self.ensure(22.0);
            self.y += 20.0;
            self.rule(MARGIN + indent, PAGE_W - MARGIN, 0.6, RULE);
            self.y += 2.0;
        }
        if n > 0 {
            self.y += 4.0;
        }
    }

    /// The headings of a table wrapped to their columns, and how tall their row is.
    fn table_heads(&self, indent: f32, t: &SheetTable) -> (Vec<Vec<String>>, f32) {
        let (size, pad) = (TABLE_HEAD_SIZE, TABLE_PAD);
        let cell_w = (CONTENT_W - indent) / t.columns.len().max(1) as f32;
        let heads: Vec<Vec<String>> = t
            .columns
            .iter()
            .map(|c| self.wrap(c, Weight::Bold, size, cell_w - 2.0 * pad))
            .collect();
        let lines = heads.iter().map(Vec::len).max().unwrap_or(1).max(1);
        (heads, lines as f32 * Self::line_height(size) + 2.0 * pad)
    }

    /// The room [`Layout::answer_table`] keeps on one page: all of the table, or of one taller
    /// than a page its headings and first rows.
    pub(super) fn answer_table_height(&self, indent: f32, t: &SheetTable, row_h: f32) -> f32 {
        let head_h = if t.has_headings() {
            self.table_heads(indent, t).1
        } else {
            0.0
        };
        let height = |rows: u8| head_h + row_h * f32::from(rows) + 8.0;
        let whole = height(t.rows);
        if whole > PAGE_ROOM {
            height(t.rows.min(FIRST_ROWS))
        } else {
            whole
        }
    }

    /// A 表格整理 table: the headings in bold in the first row (when there are any), then
    /// `rows` empty rows of `row_h`. One taller than a page (a row per word of a 單字學習單,
    /// #687) goes on over the next pages, each part under the headings.
    pub(super) fn answer_table(&mut self, indent: f32, t: &SheetTable, row_h: f32) {
        self.ensure(self.answer_table_height(indent, t, row_h));
        let head_h = if t.has_headings() {
            self.table_heads(indent, t).1
        } else {
            0.0
        };
        let mut left = t.clone();
        loop {
            let room = PAGE_H - MARGIN - 14.0 - self.y - head_h - 8.0;
            let fit = ((room / row_h).floor().max(1.0) as u8).min(left.rows);
            let labels = left.row_labels.len().min(fit.into());
            let part = SheetTable {
                rows: fit,
                row_labels: left.row_labels.drain(..labels).collect(),
                ..left.clone()
            };
            self.table_part(indent, &part, row_h);
            left.rows -= fit;
            if left.rows == 0 {
                return;
            }
            self.new_page();
        }
    }

    /// The part of a table that stands on this page.
    fn table_part(&mut self, indent: f32, t: &SheetTable, row_h: f32) {
        let cols = t.columns.len().max(1);
        if !t.has_headings() {
            self.grid(indent, cols, t.rows.into(), row_h, &t.row_labels);
            return;
        }
        let (size, pad) = (TABLE_HEAD_SIZE, TABLE_PAD);
        let cell_w = (CONTENT_W - indent) / cols as f32;
        let (heads, head_h) = self.table_heads(indent, t);
        let x = MARGIN + indent;
        let top = self.y + 4.0;
        let style = Style {
            weight: Weight::Bold,
            size,
            ..Style::body()
        };
        for (ci, lines) in heads.iter().enumerate() {
            self.text_block(lines, x + cell_w * ci as f32 + pad, top + pad, style);
        }
        let h = head_h;
        self.rect(x, top, cell_w * cols as f32, h);
        for c in 1..cols {
            let cx = x + cell_w * c as f32;
            self.line((cx, top), (cx, top + h), 0.6, RULE);
        }
        // The empty rows right under the headings (the grid adds its own gap above).
        self.y = top + h - 4.0;
        self.grid(indent, cols, t.rows.into(), row_h, &t.row_labels);
    }

    /// Where the layout is: (page count, y), for [`Layout::added_bar`].
    pub(super) fn here(&self) -> (usize, f32) {
        (self.pages.len(), self.y)
    }

    /// A coloured bar beside what was drawn since `from`: the overlay version's mark on a
    /// support the version adds (issue #289). Across a page break it covers the part on this
    /// page.
    pub(super) fn added_bar(&mut self, from: (usize, f32), x: f32, kind: AddedKind) {
        let top = if from.0 == self.pages.len() {
            from.1
        } else {
            MARGIN
        };
        let (colour, _, _) = added_colour(kind);
        self.line((x, top), (x, self.y), 2.5, colour);
    }

    /// The overlay version's summary card (issue #289): a box with 「一般版（B 版）＝進階版
    /// （C 版）＋以下鷹架」, one line per kind in its colour with its count and the colour of its
    /// bar (the PDF marks with bars: its fonts have no emoji), and the questions the two
    /// versions do not share.
    pub(super) fn overlay_card(&mut self, o: &OverlaySummary, body: Style) {
        const PAD: f32 = 6.0;
        let size = 10.0;
        let lh = Self::line_height(size);
        let mut lines: Vec<(String, Style)> = vec![(
            o.title.clone(),
            Style {
                weight: Weight::Bold,
                size,
                ..body
            },
        )];
        if o.counts.is_empty() {
            lines.push((
                "這個版本沒有比底稿多的鷹架。".to_string(),
                Style { size, ..body },
            ));
        }
        for c in &o.counts {
            let (colour, _, name) = added_colour(c.kind);
            lines.push((
                format!("{}（{name}色直線）", c.text),
                Style {
                    weight: Weight::Bold,
                    size,
                    color: colour,
                    ..body
                },
            ));
        }
        for w in &o.warnings {
            lines.push((
                format!("注意：{w}"),
                Style {
                    size,
                    color: GOLD,
                    ..body
                },
            ));
        }
        let wrapped: Vec<(Vec<String>, Style)> = lines
            .into_iter()
            .map(|(t, st)| (self.wrap(&t, st.weight, size, CONTENT_W - 2.0 * PAD), st))
            .collect();
        let h = wrapped
            .iter()
            .map(|(w, _)| w.len() as f32 * lh)
            .sum::<f32>()
            + 2.0 * PAD;
        self.y += 4.0;
        self.ensure(h);
        let top = self.y;
        self.rect(MARGIN, top, CONTENT_W, h);
        self.y = top + PAD;
        for (ws, st) in wrapped {
            for w in ws {
                self.draw_line(&w, MARGIN + PAD, st);
                self.y += lh;
            }
        }
        self.y = top + h + 6.0;
    }

    /// Widest single whitespace-separated token among `texts`, measured in `w`/`size`.
    ///
    /// WHY: the Word column has to be wide enough for the longest unbreakable piece of
    /// a word, otherwise the layout engine breaks long words letter by letter. Empty
    /// input and empty cells measure as zero so the caller still gets a usable minimum.
    fn widest_token(&self, texts: impl Iterator<Item = String>, w: Weight, size: f32) -> f32 {
        texts
            .map(|t| {
                t.split_whitespace()
                    .map(|tok| self.fonts.width(w, tok, size))
                    .fold(0.0, f32::max)
            })
            .fold(0.0, f32::max)
    }

    /// The Key Vocabulary groups side by side (stacked widths when there is one: the full
    /// width), each a `Word | POS | Meaning` table. Rows of both columns that fit the page are
    /// drawn together; what does not fit goes on the next page under repeated headings.
    pub(super) fn vocab_columns(&mut self, groups: &[(&str, Vec<&SheetWord>)], teacher: bool) {
        const GAP: f32 = 18.0;
        const SIZE: f32 = 10.0;
        const PAD: f32 = 3.0;
        const PAD_V: f32 = 2.0;
        struct Row {
            cells: [Vec<String>; 3],
            h: f32,
        }
        let n = groups.len();
        if n == 0 {
            return;
        }
        let cw = (CONTENT_W - GAP * (n - 1) as f32) / n as f32;
        // All groups share one `widths` array, so measure across every group: the Word
        // column must fit the longest unbreakable token of any group, not just the first
        // (「communication」 broke as 「communicati / on」, issue #289).
        let widest_word = self.widest_token(
            groups
                .iter()
                .flat_map(|(_, words)| words.iter().map(|sw| word_cell(sw, teacher))),
            Weight::Bold,
            SIZE,
        );
        let word_min = widest_word + 2.0 * PAD + 1.0;
        let widest_pos = self.widest_token(
            groups
                .iter()
                .flat_map(|(_, words)| words.iter().map(|sw| sw.pos.clone())),
            Weight::Regular,
            SIZE,
        );
        let pos_min = (widest_pos + 2.0 * PAD + 1.0).max(26.0);
        let mut widths = [cw * 0.29, cw * 0.15, cw * 0.56];
        // Grow the Word column to the widest token, but never past half the group; the
        // POS column gives up its room first and the Meaning column takes whatever is left.
        widths[0] = widths[0].max(word_min).min(cw * 0.5);
        widths[1] = pos_min.max(widths[1].min(cw - widths[0] - cw * 0.35));
        widths[2] = cw - widths[0] - widths[1];
        let lh = Self::line_height(SIZE);
        let title_h = lh + 3.0;
        let head_h = lh + 2.0 * PAD_V;
        let layouts: Vec<Vec<Row>> = groups
            .iter()
            .map(|(_, group)| {
                group
                    .iter()
                    .map(|w| {
                        let cells = [
                            self.wrap(
                                &word_cell(w, teacher),
                                Weight::Bold,
                                SIZE,
                                widths[0] - 2.0 * PAD,
                            ),
                            self.wrap(&w.pos, Weight::Regular, SIZE, widths[1] - 2.0 * PAD),
                            self.wrap(&w.definition, Weight::Regular, SIZE, widths[2] - 2.0 * PAD),
                        ];
                        let lines = cells.iter().map(Vec::len).max().unwrap_or(1).max(1);
                        Row {
                            cells,
                            h: lines as f32 * lh + 2.0 * PAD_V,
                        }
                    })
                    .collect()
            })
            .collect();
        let mut next = vec![0usize; n];
        while (0..n).any(|c| next[c] < layouts[c].len()) {
            let first_h: f32 = layouts
                .iter()
                .filter_map(|rows| rows.first().map(|r| r.h))
                .fold(0.0, f32::max);
            // The headings stay with at least one row.
            self.ensure(title_h + head_h + first_h + 8.0);
            let avail = PAGE_H - MARGIN - 14.0 - self.y - 4.0;
            let mut take = vec![0usize; n];
            for c in 0..n {
                let mut used = title_h + head_h;
                while next[c] + take[c] < layouts[c].len() {
                    let h = layouts[c][next[c] + take[c]].h;
                    if used + h > avail && take[c] > 0 {
                        break;
                    }
                    used += h;
                    take[c] += 1;
                }
            }
            let top = self.y + 4.0;
            let mut bottom = top;
            for c in 0..n {
                if take[c] == 0 {
                    continue;
                }
                let x = MARGIN + c as f32 * (cw + GAP);
                let cell_x = [x, x + widths[0], x + widths[0] + widths[1]];
                let bold = Style {
                    weight: Weight::Bold,
                    size: SIZE,
                    ..Style::body()
                };
                let regular = Style {
                    size: SIZE,
                    ..Style::body()
                };
                self.y = top;
                self.draw_line(
                    groups[c].0,
                    x,
                    Style {
                        size: SIZE + 0.5,
                        ..bold
                    },
                );
                let mut y = top + title_h;
                self.y = y;
                self.rule(x, x + cw, 0.8, INK);
                for (ci, label) in ["Word", "POS", "Meaning"].into_iter().enumerate() {
                    self.y = y + PAD_V;
                    self.draw_line(label, cell_x[ci] + PAD, bold);
                }
                y += head_h;
                self.y = y;
                self.rule(x, x + cw, 0.8, INK);
                for row in &layouts[c][next[c]..next[c] + take[c]] {
                    for (ci, lines) in row.cells.iter().enumerate() {
                        let style = if ci == 0 { bold } else { regular };
                        self.text_block(lines, cell_x[ci] + PAD, y + PAD_V, style);
                    }
                    y += row.h;
                    self.y = y;
                    self.rule(x, x + cw, 0.4, RULE);
                }
                bottom = bottom.max(y);
            }
            for c in 0..n {
                next[c] += take[c];
            }
            self.y = bottom + 8.0;
            if (0..n).any(|c| next[c] < layouts[c].len()) {
                self.new_page();
            }
        }
    }

    /// An empty grid of `rows` rows; `labels` (one per row, or none) are written in its first
    /// column.
    pub(crate) fn grid(
        &mut self,
        indent: f32,
        cols: usize,
        rows: usize,
        row_h: f32,
        labels: &[String],
    ) {
        let h = row_h * rows as f32;
        self.ensure(h + 8.0);
        self.y += 4.0;
        let x = MARGIN + indent;
        let w = CONTENT_W - indent;
        let top = self.y;
        self.rect(x, top, w, h);
        for r in 1..rows {
            let y = top + row_h * r as f32;
            self.line((x, y), (x + w, y), 0.6, RULE);
        }
        for c in 1..cols {
            let cx = x + w * c as f32 / cols as f32;
            self.line((cx, top), (cx, top + h), 0.6, RULE);
        }
        let size = 10.0;
        let pad = 3.0;
        let cell_w = w / cols as f32;
        let style = Style {
            weight: Weight::Bold,
            size,
            ..Style::body()
        };
        for (r, label) in labels.iter().enumerate().take(rows) {
            let max_lines = ((row_h - pad) / Self::line_height(size)).floor().max(1.0) as usize;
            let mut lines = self.wrap(label, Weight::Bold, size, cell_w - 2.0 * pad);
            lines.truncate(max_lines);
            self.text_block(&lines, x + pad, top + row_h * r as f32 + pad, style);
        }
        self.y = top + h + 8.0;
    }
}
