//! The pictures the teacher asked for before generating (「需要配圖」, issue #655): what the text
//! model is told, and the guarantee that an asked place ends up with a picture slot. Pure.

use super::add::{new_slot, NewPicture};
use super::{clean_slots, ImageSlot, RawImageSlot};
use crate::worksheet::{Block, BlockKind, Content, PictureAsk, PicturePlace};

/// What a slot the teacher asked for without saying what to draw is for.
const PURPOSE_ASKED: &str = "老師指定這一區要配圖";
const PROMPT_LEAD: &str = "An illustration that goes with this classroom activity: ";
const PROMPT_PLAIN: &str = "An illustration that goes with a classroom reading activity.";
const ALT_PLAIN: &str = "A picture for this activity.";

/// Whether the teacher's request (教師的要求) talks about a picture.
pub fn mentions_picture(request: &str) -> bool {
    let lower = request.to_lowercase();
    [
        "圖",
        "照片",
        "插畫",
        "picture",
        "image",
        "photo",
        "illustration",
    ]
    .iter()
    .any(|w| lower.contains(w))
}

pub fn place_of(kind: BlockKind) -> PicturePlace {
    match kind {
        BlockKind::Warmup => PicturePlace::Warmup,
        BlockKind::Activity => PicturePlace::Tasks,
        BlockKind::ExitTicket => PicturePlace::ExitTicket,
    }
}

pub fn ask_for(asks: &[PictureAsk], place: PicturePlace) -> Option<&PictureAsk> {
    asks.iter().find(|a| a.place == place)
}

/// What to draw, as a line of the rules says it.
fn wanted(what: &str) -> String {
    if what.is_empty() {
        "老師沒有說要畫什麼：選最能幫助學生理解這一區的畫面。".to_string()
    } else {
        format!("要畫什麼（老師的話）：「{what}」")
    }
}

/// The slot rules of the tasks step (`rules`, "" while pictures are off), with the line about
/// what the teacher asked for. Without an ask or a mention they are `rules` as they were.
pub fn tasks_rules(rules: &str, asks: &[PictureAsk], request: &str) -> String {
    if rules.is_empty() {
        return String::new();
    }
    if let Some(ask) = ask_for(asks, PicturePlace::Tasks) {
        format!(
            "{rules}\n- 老師要求在這些任務區塊裡配圖：至少要有一個區塊寫出圖片位置，放在最適合的那一個。{}",
            wanted(&ask.what)
        )
    } else if mentions_picture(request) {
        format!(
            "{rules}\n- 『教師的要求』說任務區塊要圖時，一定要寫出圖片位置；說的是暖身活動或 Exit ticket 要圖時，不要因此在這裡加圖。"
        )
    } else {
        rules.to_string()
    }
}

/// The slot rules of the warm-up or exit ticket step, or `None` when the step asks for no slots
/// (pictures off, or neither asked for nor mentioned: the request is then what it was).
pub fn block_rules(
    rules: &str,
    asks: &[PictureAsk],
    place: PicturePlace,
    request: &str,
) -> Option<String> {
    if rules.is_empty() {
        return None;
    }
    match ask_for(asks, place) {
        Some(ask) => Some(format!(
            "{rules}\n- 老師要求這一區要配圖：一定要寫出 1 個圖片位置。{}",
            wanted(&ask.what)
        )),
        None => mentions_picture(request).then(|| {
            format!(
                "{rules}\n- 『教師的要求』說這一區要圖時，一定要寫出圖片位置；說的是別的區塊、或沒有說要圖，就給空陣列。"
            )
        }),
    }
}

/// What [`settle`] did.
#[derive(Debug, Default, PartialEq)]
pub struct Settled {
    /// The slots of the asked places, drawn before the others.
    pub first: Vec<String>,
    /// How many slots had to be added.
    pub added: usize,
    /// What the teacher is told about an ask that could not be placed.
    pub notices: Vec<String>,
}

/// The slot the server writes when the model wrote none.
fn fallback_slot(ask: &PictureAsk, block: &Block, id: String) -> ImageSlot {
    if !ask.what.is_empty() {
        return new_slot(
            id,
            &NewPicture::Draw {
                description: ask.what.clone(),
                caption: String::new(),
            },
        );
    }
    let raw = |prompt: String| RawImageSlot {
        kind: "scene".to_string(),
        purpose_zh: PURPOSE_ASKED.to_string(),
        prompt_en: prompt,
        alt_en: ALT_PLAIN.to_string(),
        caption: String::new(),
    };
    let from_question = block
        .items
        .iter()
        .map(|i| i.prompt.trim())
        .find(|p| !p.is_empty())
        .map(|p| raw(format!("{PROMPT_LEAD}{p}")));
    let mut slots = from_question.map_or_else(Vec::new, |r| clean_slots(&[r], 1).0);
    if slots.is_empty() {
        slots = clean_slots(&[raw(PROMPT_PLAIN.to_string())], 1).0;
    }
    ImageSlot {
        id,
        ..slots.remove(0)
    }
}

/// Makes sure every asked place of `content` has a picture slot, adding one where the model wrote
/// none (tasks: to the first activity block, or `only_block`). With `only_block` (a block made
/// again) nothing is added to any other block.
pub fn settle(
    content: &mut Content,
    asks: &[PictureAsk],
    run_no: i32,
    only_block: Option<&str>,
) -> Settled {
    let mut out = Settled::default();
    for ask in asks {
        let in_place = |b: &Block| b.enabled && place_of(b.kind) == ask.place;
        let existing = content
            .blocks
            .iter()
            .filter(|b| in_place(b))
            .find_map(|b| b.image_slots.first());
        if let Some(slot) = existing {
            out.first.push(slot.id.clone());
            continue;
        }
        let target = content
            .blocks
            .iter_mut()
            .find(|b| in_place(b) && only_block.is_none_or(|id| b.id == id));
        let Some(block) = target else {
            let (place, missing) = match ask.place {
                PicturePlace::Warmup => ("暖身活動", "暖身活動"),
                PicturePlace::Tasks => ("閱讀任務／題目", "閱讀任務／題目"),
                PicturePlace::ExitTicket => (" Exit ticket ", " Exit ticket"),
            };
            out.notices.push(format!(
                "你要放在{place}的圖沒有放：這份學習單沒有{missing}。"
            ));
            continue;
        };
        let slot = fallback_slot(ask, block, format!("{}-r{run_no}-ask", block.id));
        out.first.push(slot.id.clone());
        out.added += 1;
        block.image_slots.push(slot);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::Item;

    fn ask(place: PicturePlace, what: &str) -> PictureAsk {
        PictureAsk {
            place,
            what: what.to_string(),
        }
    }

    fn block(id: &str, kind: BlockKind, prompt: &str) -> Block {
        Block {
            id: id.to_string(),
            kind,
            enabled: true,
            items: vec![Item {
                prompt: prompt.to_string(),
                ..Item::default()
            }],
            ..Block::default()
        }
    }

    fn sheet() -> Content {
        Content {
            blocks: vec![
                block("warmup", BlockKind::Warmup, "Look at the title."),
                block("b1", BlockKind::Activity, "Who owns the shop?"),
                block("b2", BlockKind::Activity, "What happens next?"),
            ],
            ..Content::default()
        }
    }

    #[test]
    fn the_rules_change_only_when_a_picture_is_asked_for_or_mentioned() {
        let asks = [ask(PicturePlace::Tasks, "一隻貓")];
        assert_eq!(tasks_rules("", &asks, "要圖"), "");
        assert_eq!(tasks_rules("RULES", &[], "多一點題目"), "RULES");
        assert!(tasks_rules("RULES", &asks, "").contains("「一隻貓」"));
        assert!(tasks_rules("RULES", &[], "A PHOTO please").contains("任務區塊要圖時"));

        let warmup = PicturePlace::Warmup;
        assert_eq!(block_rules("", &asks, warmup, "要圖"), None);
        assert_eq!(block_rules("RULES", &asks, warmup, "多一點題目"), None);
        assert!(block_rules("RULES", &[], warmup, "暖身放插畫")
            .unwrap()
            .contains("空陣列"));
        let asked = block_rules("RULES", &[ask(warmup, "")], warmup, "").unwrap();
        assert!(asked.starts_with("RULES\n") && asked.contains("老師沒有說要畫什麼"));
    }

    #[test]
    fn an_asked_place_ends_up_with_a_slot() {
        let mut content = sheet();
        let asks = [
            ask(PicturePlace::Warmup, ""),
            ask(PicturePlace::Tasks, "一隻貓"),
            ask(PicturePlace::ExitTicket, ""),
        ];
        let settled = settle(&mut content, &asks, 2, None);
        assert_eq!(settled.added, 2);
        assert_eq!(settled.first, ["warmup-r2-ask", "b1-r2-ask"]);
        assert_eq!(
            settled.notices,
            ["你要放在 Exit ticket 的圖沒有放：這份學習單沒有 Exit ticket。"]
        );
        let slot = &content.blocks[0].image_slots[0];
        assert_eq!(slot.purpose_zh, PURPOSE_ASKED);
        assert_eq!(slot.prompt_en, format!("{PROMPT_LEAD}Look at the title."));
        assert_eq!(content.blocks[1].image_slots[0].prompt_en, "一隻貓");
        assert!(content.blocks[2].image_slots.is_empty());

        // Settled again, nothing is added.
        let again = settle(&mut content, &asks, 3, None);
        assert_eq!((again.added, again.first), (0, settled.first));
    }

    #[test]
    fn a_task_slot_anywhere_will_do_and_one_block_can_be_named() {
        let asks = [ask(PicturePlace::Tasks, "")];
        let mut content = sheet();
        assert_eq!(settle(&mut content, &asks, 1, Some("b2")).added, 1);
        assert_eq!(content.blocks[2].image_slots[0].id, "b2-r1-ask");
        let settled = settle(&mut content, &asks, 2, Some("b1"));
        assert_eq!(settled.added, 0);
        assert_eq!(settled.first, ["b2-r1-ask"]);
        assert!(content.blocks[1].image_slots.is_empty());
    }

    #[test]
    fn a_question_that_cannot_be_drawn_from_gets_a_plain_description() {
        let mut content = sheet();
        content.blocks[0].items[0].prompt = "Visit www.example.com.".to_string();
        settle(&mut content, &[ask(PicturePlace::Warmup, "")], 1, None);
        assert_eq!(content.blocks[0].image_slots[0].prompt_en, PROMPT_PLAIN);
    }
}
