//! What a student says when an answer is shared aloud (#687): a greeting, the answer, a
//! thank-you and an invitation to the partner, who has a line to reply with. The words around the
//! answer are written here, in turns, so one worksheet does not repeat them, and a frame always
//! has room for as many words, sentences or ideas as its question asks for.

use std::sync::LazyLock;

use regex::Regex;

use super::frames::{has_blank_marker, BLANK, SHARE_FRAMES};

// ---------------------------------------------------------------- the words around the answer

// The lengths of the four lists have no common factor in any two of them, so a pair of phrases
// does not come back together. The first of each is what the fixed sheets print.
const GREETINGS: [&str; 7] = [
    "Hi, ______.",
    "Hello, ______.",
    "Hi there, ______.",
    "Good to see you, ______.",
    "Hello there, ______.",
    "Hey, ______.",
    "Hello again, ______.",
];
const THANKS: [&str; 8] = [
    "Thank you for listening.",
    "Thanks for listening.",
    "Thank you.",
    "Thank you for your time.",
    "That's all. Thank you.",
    "Thanks for your time.",
    "Thank you very much.",
    "Many thanks.",
];
const INVITATIONS: [&str; 9] = [
    "Now it's your turn.",
    "What about you?",
    "Please tell me yours.",
    "You go next.",
    "And you?",
    "Please share yours now.",
    "Your turn now.",
    "Let's hear yours.",
    "Now you try.",
];
const REPLIES: [&str; 11] = [
    "Thank you for sharing.",
    "Thanks for sharing.",
    "That was interesting.",
    "I like that.",
    "Good job.",
    "That was clear. Thank you.",
    "Well done.",
    "I learned something new. Thank you.",
    "Nice work.",
    "Great. Thank you for telling me.",
    "That's a good one.",
];

/// What starts the partner's line in a frame.
const PARTNER: &str = "Partner:";

/// The words around one answer.
#[derive(Debug, Clone, Copy)]
pub struct Manners {
    pub greeting: &'static str,
    pub thanks: &'static str,
    pub invitation: &'static str,
    pub reply: &'static str,
}

/// The words of the question at place `k` of a worksheet. Place 0 is the share step of a fixed
/// sheet (單字學習單, 句型學習單); every other question counts from 1.
pub fn manners(k: usize) -> Manners {
    Manners {
        greeting: GREETINGS[k % GREETINGS.len()],
        thanks: THANKS[k % THANKS.len()],
        invitation: INVITATIONS[k % INVITATIONS.len()],
        reply: REPLIES[k % REPLIES.len()],
    }
}

/// The words at place `k` of a worksheet whose other questions have the five [`SHARE_FRAMES`]:
/// the thank-you is one that none of those ends with.
pub fn manners_beside_share_frames(k: usize) -> Manners {
    let free: Vec<&str> = THANKS
        .into_iter()
        .filter(|t| SHARE_FRAMES.iter().all(|f| f.close != *t))
        .collect();
    Manners {
        thanks: free[k % free.len()],
        ..manners(k)
    }
}

/// The frame of the question `prompt` at place `k`, around the `middle` that says the answer: a
/// question that is shared aloud gets the lines of a [`ShareTask`], any other one paragraph.
pub fn share_frame(k: usize, prompt: &str, middle: &str) -> String {
    let m = manners(k);
    match share_task(prompt) {
        Some(task) => m.around_task(task, middle),
        None => with_blanks(
            &format!(
                "{} {} {} {}",
                m.greeting,
                middle.trim(),
                m.thanks,
                m.invitation
            ),
            "___",
        ),
    }
}

impl Manners {
    /// The lines of a question that is shared aloud, a line for each part. A `middle` without
    /// room for what the question asks for gives way to the general one.
    pub fn around_task(&self, task: ShareTask, middle: &str) -> String {
        let fits = has_blank_marker(middle)
            && (!task.counted || room(middle, task.count, task.noun) == task.count);
        let middle = if fits {
            middle.trim().to_string()
        } else {
            task.middle()
        };
        let (noun, reply) = (task.noun, self.reply);
        let (what, ask, first) = match (task.count, noun) {
            (1, ANSWER) => (format!("my {noun}"), format!("What's your {noun}?"), ""),
            (1, _) => {
                let a = if noun.starts_with(['a', 'e', 'i', 'o', 'u']) {
                    "an"
                } else {
                    "a"
                };
                (format!("{a} {noun}"), format!("What's your {noun}?"), "")
            }
            (n, _) => {
                let many = format!("{} {noun}s", NUMBERS[n - 1]);
                (many.clone(), format!("What are your {many}?"), "first ")
            }
        };
        let lines = [
            format!("{} I'd like to share {what} with you.", self.greeting),
            middle,
            self.thanks.to_string(),
            format!("{} {ask}", self.invitation),
            format!("{PARTNER} {reply} My {first}{noun} is {BLANK}."),
        ];
        with_blanks(&lines.join("\n"), BLANK)
    }
}

static UNDERSCORES: LazyLock<Regex> = LazyLock::new(|| Regex::new("_{3,}").expect("valid regex"));

/// The frame with every blank as wide as `blank`: the parts come from different hands.
fn with_blanks(frame: &str, blank: &str) -> String {
    UNDERSCORES.replace_all(frame, blank).into_owned()
}

// ---------------------------------------------------------------- how many are shared

const NUMBERS: [&str; 5] = ["one", "two", "three", "four", "five"];
const ORDINALS: [&str; 5] = ["first", "second", "third", "fourth", "fifth"];
const ANSWER: &str = "answer";
/// What a question asks to share, and what its frame calls it (「My first thing is」 is no English).
const NOUNS: [(&str, &str); 10] = [
    ("word", "word"),
    ("phrase", "phrase"),
    ("sentence", "sentence"),
    ("idea", "idea"),
    ("reason", "reason"),
    ("example", "example"),
    ("fact", "fact"),
    ("detail", "detail"),
    (ANSWER, ANSWER),
    ("thing", "idea"),
];

/// What a question shared aloud asks the student to share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareTask {
    count: usize,
    noun: &'static str,
    /// Whether the question says how many.
    counted: bool,
}

impl Default for ShareTask {
    /// An answer, of a question that does not say how many.
    fn default() -> Self {
        ShareTask {
            count: 1,
            noun: ANSWER,
            counted: false,
        }
    }
}

impl ShareTask {
    /// The middle written here, a line for each thing the question asks for.
    fn middle(&self) -> String {
        let one = |which: &str| {
            let noun = self.noun;
            let named = format!("My {which}{noun} is {BLANK}.");
            match noun {
                "word" | "phrase" => format!(
                    "{named} It means {BLANK}. I chose it because {BLANK}. My sentence is {BLANK}."
                ),
                "sentence" => {
                    format!("{named} It means {BLANK}. I wrote it because {BLANK}.")
                }
                ANSWER => format!("{named} I think so because {BLANK}."),
                _ => format!("{named} I chose it because {BLANK}."),
            }
        };
        if self.count == 1 {
            return one("");
        }
        let lines: Vec<String> = ORDINALS[..self.count]
            .iter()
            .map(|which| one(&format!("{which} ")))
            .collect();
        lines.join("\n")
    }
}

/// An instruction to say something to others: 「Tell your partner …」, 「Read it to the class」,
/// 「Share your ideas in groups」. The web has the same (`lib/worksheet/sharing.ts`).
static SPEAK: LazyLock<Regex> = LazyLock::new(|| {
    let others = r"(?:(?:your|a)\s+(?:partner|classmates?|class|group|team)|the\s+class)\b";
    let begins = r"(?:^|[.!?,;:\n]\s*|\b(?:then|and|now|next|please)\s+)";
    let share = r"(?:share|talk|discuss)\b";
    let say = r"(?:read|say|explain|describe|present|report|introduce|retell)\b";
    let on = r"[^.!?\n]*\b";
    Regex::new(&format!(
        r"(?i){begins}(?:(?:tell|turn\s+to)\s+{others}|{share}{on}(?:(?:to|with)\s+{others}|in\s+(?:pairs|groups)\b)|{say}{on}to\s+{others}|in\s+(?:pairs|groups)\b{on}{share})"
    ))
    .expect("valid regex")
});

/// A number after one of these is not how many are shared.
const NOT_SHARED: [&str; 5] = ["in", "use", "using", "with", "or"];

/// The words of a text in small letters.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// How many words, sentences or ideas a question asks for, and what it calls them: the first
/// 「two words」, 「a new idea」 or 「one of your sentences」 in it. 「In two sentences」 and 「use two
/// words」 say how to talk, not how many are shared, and 「two or three ideas」 leaves it open.
fn asked(prompt: &str) -> Option<(usize, &'static str)> {
    for sentence in prompt.split(['.', '!', '?', ';', ':', '\n']) {
        let words = words(sentence);
        let number = |w: &str| {
            let digit = || w.parse().ok().filter(|n| (1..=NUMBERS.len()).contains(n));
            NUMBERS
                .iter()
                .position(|n| *n == w)
                .map(|i| i + 1)
                .or_else(digit)
        };
        for (i, word) in words.iter().enumerate() {
            let article = word == "a" || word == "an";
            let Some(n) = number(word).or(article.then_some(1)) else {
                continue;
            };
            if i > 0 && NOT_SHARED.contains(&words[i - 1].as_str()) {
                continue;
            }
            let ahead = words[i + 1..].iter().take(if article { 2 } else { 4 });
            for next in ahead.take_while(|w| number(w).is_none()) {
                let one = NOUNS.iter().find(|(one, _)| next == one);
                let many = NOUNS
                    .iter()
                    .find(|(one, _)| next.strip_suffix('s') == Some(one));
                // 「Paragraph 2 idea」 is not two ideas.
                let found = if n > 1 {
                    many
                } else {
                    one.or(many.filter(|_| !article))
                };
                if let Some((_, noun)) = found {
                    return Some((n, noun));
                }
            }
        }
    }
    None
}

/// What the question `prompt` asks to share, when it is one the student says to others.
pub fn share_task(prompt: &str) -> Option<ShareTask> {
    SPEAK.is_match(prompt).then(|| {
        asked(prompt).map_or_else(ShareTask::default, |(count, noun)| ShareTask {
            count,
            noun,
            counted: true,
        })
    })
}

static BLANKS_IN_A_ROW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"_{3,}(?:,?\s*\b(?:and|or)\s+_{3,}|,\s*_{3,})+").expect("valid regex")
});

/// 「My second word」, 「The second is」, 「Second, …」; not 「the second paragraph」.
static NTH: LazyLock<[Regex; 5]> = LazyLock::new(|| {
    let nouns = NOUNS.map(|(one, _)| one).join("|");
    ORDINALS.map(|nth| {
        Regex::new(&format!(
            r"(?i)\b{nth}(?:,|\s+(?:one|is|_{{3,}}|(?:\w+\s+)?(?:{nouns}))\b)"
        ))
        .expect("valid regex")
    })
});

/// How many `noun`s a frame has room for: the highest 「first word」, 「second word」 …, or how
/// often it says 「word is」. A list of blanks (「___, ___, and ___」) counts when the question asks
/// for more than one.
fn room(frame: &str, asked: usize, noun: &str) -> usize {
    let own: Vec<&str> = frame.lines().filter(|l| !l.starts_with(PARTNER)).collect();
    let own = own.join("\n");
    let words = words(&own);
    let highest = NTH
        .iter()
        .rposition(|nth| nth.is_match(&own))
        .map_or(0, |i| i + 1);
    let is_noun = |w: &str| NOUNS.iter().any(|(one, said)| w == *one && *said == noun);
    let named = words
        .windows(2)
        .filter(|w| is_noun(&w[0]) && w[1] == "is")
        .count();
    let row = BLANKS_IN_A_ROW
        .find_iter(&own)
        .map(|m| UNDERSCORES.find_iter(m.as_str()).count())
        .max()
        .filter(|_| asked > 1);
    highest.max(named).max(row.unwrap_or(1))
}

/// How many the question shared aloud asks for and how many `frame` has room for; `None` when it
/// does not say. The editor points out a difference (`lib/worksheet/sharing.ts`).
pub fn share_counts(prompt: &str, frame: &str) -> Option<(usize, usize)> {
    let task = share_task(prompt).filter(|t| t.counted)?;
    Some((task.count, room(frame, task.count, task.noun)))
}

// ---------------------------------------------------------------- only the answer

/// Sentences that only open a talk.
static OPENING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?:(?:hello|hi|good\s+(?:morning|afternoon))\b|here\s+is\s+(?:my|what)\b|(?:i\s+would|i['’]d|i\s+want\s+to|let\s+me|allow\s+me\s+to)\s+(?:\w+\s+)?(?:like\s+to\s+)?(?:share|explain|tell|present)\b)",
    )
    .expect("valid regex")
});
/// A greeting with a blank for a name: 「Hi, ___.」, 「Hello, I'm ___.」
static GREETING_BY_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)^(?:hello|hi|hey|good\s+(?:morning|afternoon|to\s+see\s+you))(?:\s+(?:there|again))?
            ,?\s*(?:(?:i['’]m|i\s+am|my\s+name\s+is)\s+)?_{3,}\s*[.!]?$",
    )
    .expect("valid regex")
});
/// Sentences that only thank the listeners or give the turn to the partner.
static CLOSING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)^(?:
            thank | many\s+thanks | i\s+appreciate\b | that(?:['’]s|\s+is)\s+all\b
          | (?:now\s+)?it(?:['’]s|\s+is)\s+your\s+turn | your\s+turn\b | you\s+go\s+next | now\s+you\s+try
          | and\s+you\b | (?:what|how)\s+about\s+you\b | please\s+(?:tell|share)\b
          | let['’]s\s+hear\s+yours\b
          | what(?:['’]s|\s+is|\s+are)\s+yours?\b | what\s+do\s+you\s+think\b | any\s+questions\b
        )",
    )
    .expect("valid regex")
});

/// The sentences of a frame.
fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if matches!(c, '.' | '!' | '?') && chars.peek().is_none_or(|(_, n)| n.is_whitespace()) {
            out.push(text[start..i + c.len_utf8()].trim());
            start = i + c.len_utf8();
        }
    }
    out.push(text[start..].trim());
    out.retain(|s| !s.is_empty());
    out
}

/// The middle of a share frame: without a greeting, a thank-you or an invitation the model wrote
/// anyway.
pub fn middle_only(text: &str) -> String {
    let mut list = sentences(text.trim());
    let opens =
        |s: &str| GREETING_BY_NAME.is_match(s) || (!s.contains("___") && OPENING.is_match(s));
    while list.first().is_some_and(|s| opens(s)) {
        list.remove(0);
    }
    while list
        .last()
        .is_some_and(|s| !s.contains("___") && CLOSING.is_match(s))
    {
        list.pop();
    }
    list.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn no_phrase_comes_back_before_its_list_runs_out() {
        fn once(list: &[&str]) {
            assert!(list.len() >= 6);
            assert_eq!(list.iter().collect::<HashSet<_>>().len(), list.len());
        }
        once(&GREETINGS);
        once(&THANKS);
        once(&INVITATIONS);
        once(&REPLIES);
        let shares_a_factor =
            |a: usize, b: usize| (2..=a.min(b)).any(|f| a.is_multiple_of(f) && b.is_multiple_of(f));
        let lengths = [
            GREETINGS.len(),
            THANKS.len(),
            INVITATIONS.len(),
            REPLIES.len(),
        ];
        for (i, a) in lengths.iter().enumerate() {
            assert!(lengths[i + 1..].iter().all(|b| !shares_a_factor(*a, *b)));
        }
        let around = |k| {
            let m = manners(k);
            (m.greeting, m.thanks, m.invitation)
        };
        let all: HashSet<_> = (0..100).map(around).collect();
        assert_eq!(all.len(), 100);
    }

    #[test]
    fn two_words_are_shared_line_by_line() {
        let task = "Choose two words. Tell your partner what each word means.";
        assert_eq!(
            share_frame(0, task, ""),
            "Hi, ______. I'd like to share two words with you.\n\
             My first word is ______. It means ______. I chose it because ______. My sentence is \
             ______.\n\
             My second word is ______. It means ______. I chose it because ______. My sentence is \
             ______.\n\
             Thank you for listening.\n\
             Now it's your turn. What are your two words?\n\
             Partner: Thank you for sharing. My first word is ______."
        );
    }

    #[test]
    fn a_frame_has_room_for_what_its_question_asks() {
        for (n, number) in NUMBERS.iter().enumerate() {
            for (noun, _) in NOUNS {
                let s = if n == 0 { "" } else { "s" };
                let task = format!("Share {number} {noun}{s} with your partner.");
                let frame = share_frame(n, &task, "I think ___.");
                assert_eq!(share_counts(&task, &frame), Some((n + 1, n + 1)), "{frame}");
            }
        }
        // The model's words stay when they have the room.
        let frame = share_frame(
            1,
            "Share three facts with the class.",
            "The facts are ___, ___, and ___.",
        );
        assert!(frame.contains("\nThe facts are ______, ______, and ______.\n"));
    }

    #[test]
    fn a_written_question_gets_one_paragraph() {
        assert_eq!(
            share_frame(1, "Why did it rain?", "My answer is ______ because ___."),
            "Hello, ___. My answer is ___ because ___. Thanks for listening. What about you?"
        );
    }

    #[test]
    fn only_the_answer_is_left_of_a_whole_frame() {
        for k in 0..100 {
            let frame = share_frame(k, "Why?", "We say ___. As a result, ___.");
            assert_eq!(
                middle_only(&frame),
                "We say ___. As a result, ___.",
                "{frame}"
            );
        }
        for (written, middle) in [
            (
                "Hello, everyone. We could count ___. As a result, ___. Thank you.",
                "We could count ___. As a result, ___.",
            ),
            (
                "Here is my idea. The data would show ___. Thanks for listening. What do you think?",
                "The data would show ___.",
            ),
            (
                "Let me share my answer. The main reason is ___. Any questions?",
                "The main reason is ___.",
            ),
            ("Hi, I'm ___. I think ___. Thank you.", "I think ___."),
            ("Good morning. Thank you.", ""),
            ("Hi is a word that ___.", "Hi is a word that ___."),
        ] {
            assert_eq!(middle_only(written), middle);
        }
    }
}
