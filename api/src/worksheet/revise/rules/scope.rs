use super::{code, Block, Comment, Field, HashSet};

// ---------------------------------------------------------------- what may change

/// What the code lets a revision change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scope {
    /// Anything in the block: the title, the instructions, every question, adding and removing.
    pub open: bool,
    pub title: bool,
    pub instructions: bool,
    /// Questions that may change or be removed (by id).
    pub items: HashSet<String>,
}

impl Scope {
    /// From what the teacher sent: a sentence, or a note on the whole block, or 「可以動到這一區的
    /// 其他題」 opens the whole block; notes on the title, the instructions or questions open only
    /// those (a new question may always be added).
    pub fn from(instruction: &str, notes: &[Comment], whole_block: bool) -> Self {
        let mut s = Scope {
            open: whole_block || !instruction.trim().is_empty(),
            ..Scope::default()
        };
        for c in notes {
            match c.field {
                Field::Block => s.open = true,
                Field::Title => s.title = true,
                Field::Instructions => s.instructions = true,
                Field::Item => match c.anchor.item_id.as_deref() {
                    Some(id) => {
                        s.items.insert(id.to_string());
                    }
                    // The question is gone: the note is about the block now.
                    _ => s.open = true,
                },
            }
        }
        s
    }

    pub(super) fn item(&self, id: &str) -> bool {
        self.open || self.items.contains(id)
    }

    pub(super) fn title(&self) -> bool {
        self.open || self.title
    }

    pub(super) fn instructions(&self) -> bool {
        self.open || self.instructions
    }

    /// The scaffolds, the word table and the Glossary change only when the whole block is open.
    pub(super) fn extras(&self) -> bool {
        self.open
    }

    /// What the model is told it may change (`codes`: item id → code).
    pub fn describe(&self, block: &Block) -> String {
        if self.open {
            return "整個區塊（標題、作答指示、每一題、程序鷹架與語言鷹架、字詞表和 Glossary 都可以改或刪除，也可以新增題目、鷹架或字詞）".to_string();
        }
        let mut parts: Vec<String> = Vec::new();
        if self.title {
            parts.push("標題".to_string());
        }
        if self.instructions {
            parts.push("作答指示".to_string());
        }
        for (k, item) in block.items.iter().enumerate() {
            if self.items.contains(&item.id) {
                parts.push(code(k));
            }
        }
        format!(
            "只能改 {}（可以新增題目）；其他題一律 keep: true{}；鷹架、字詞表和 Glossary 不能動（scaffolds、words、glossary 都給空陣列）",
            parts.join("、"),
            if self.title || self.instructions {
                ""
            } else {
                "，標題與作答指示寫空字串"
            }
        )
    }
}
