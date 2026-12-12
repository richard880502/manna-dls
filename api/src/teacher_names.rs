//! The rules for a teacher's own names: the 稱呼 only the teacher sees, the 公開名稱 other teachers
//! read beside what is shared under it, and what an anonymous share shows instead. Text rules
//! only: saving a name is [`crate::home`]'s.

use crate::error::{AppError, AppResult};

/// The longest 稱呼, in characters.
pub const DISPLAY_NAME_MAX: usize = 20;
/// The longest 姓氏 (issue #281): a family name, Chinese or not («歐陽», «Lin»).
/// The longest 公開名稱 (characters).
pub const PUBLIC_NAME_MAX: usize = 20;

/// What a worksheet's owner is called when they chose to be anonymous.
pub const ANONYMOUS_NAME: &str = "一位老師";

/// Unicode format characters (category Cf): zero-width and bidirectional controls, which make a
/// name look different from what it is. Shared with the 關於我 labels ([`crate::teacher_tags`]).
pub(crate) fn is_format_char(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{0600}'..='\u{0605}' | '\u{061C}' | '\u{06DD}' | '\u{070F}' | '\u{180E}'
        | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}'
        | '\u{E0001}' | '\u{E0020}'..='\u{E007F}')
}

/// The 稱呼 as stored: trimmed, 1 to [`DISPLAY_NAME_MAX`] characters, or None when empty (cleared).
pub fn clean_display_name(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(name) = raw.map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    if name.chars().count() > DISPLAY_NAME_MAX {
        return Err(AppError::bad_request(format!(
            "稱呼最多 {DISPLAY_NAME_MAX} 個字。"
        )));
    }
    if name.chars().any(|c| c.is_control() || is_format_char(c)) {
        return Err(AppError::bad_request("稱呼不能包含換行或控制字元。"));
    }
    Ok(Some(name.to_string()))
}

/// The 公開名稱 as stored: trimmed, 1 to [`PUBLIC_NAME_MAX`] characters of letters (and the space,
/// hyphen, apostrophe or middle dot of a name), or None when empty (cleared). Other teachers read it
/// next to everything she shares under it, so no digits, links or controls (a research id or a web
/// address is not a name), and not 「一位老師」, which is what an anonymous post says.
pub fn clean_public_name(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(name) = raw.map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    if name.chars().count() > PUBLIC_NAME_MAX {
        return Err(AppError::bad_request(format!(
            "公開名稱最多 {PUBLIC_NAME_MAX} 個字。"
        )));
    }
    let fits = |c: char| c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’' | '·' | '・');
    if !name.chars().all(fits) || name.chars().any(is_format_char) {
        return Err(AppError::bad_request(
            "公開名稱只能填文字，不能有數字、符號或網址。",
        ));
    }
    if name == ANONYMOUS_NAME {
        return Err(AppError::bad_request(
            "「一位老師」是匿名分享時顯示的名字，請換一個公開名稱。",
        ));
    }
    Ok(Some(name.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_public_name_is_letters_only_and_never_the_anonymous_name() {
        assert_eq!(clean_public_name(None).unwrap(), None);
        assert_eq!(clean_public_name(Some("  ")).unwrap(), None);
        assert_eq!(
            clean_public_name(Some(" 小林老師 ")).unwrap().as_deref(),
            Some("小林老師")
        );
        assert_eq!(
            clean_public_name(Some("Ms O'Neil")).unwrap().as_deref(),
            Some("Ms O'Neil")
        );
        for bad in [
            "T-2026-001",
            "林老師1",
            "https://x.org",
            "林\n老師",
            "林\u{200b}老師",
            "一位老師",
        ] {
            assert!(clean_public_name(Some(bad)).is_err(), "{bad}");
        }
        assert!(clean_public_name(Some(&"字".repeat(21))).is_err());
        assert!(clean_public_name(Some(&"字".repeat(20))).is_ok());
    }

    #[test]
    fn a_display_name_is_trimmed_and_empty_clears() {
        assert_eq!(clean_display_name(None).unwrap(), None);
        assert_eq!(clean_display_name(Some("  ")).unwrap(), None);
        assert_eq!(
            clean_display_name(Some(" 林老師 ")).unwrap().as_deref(),
            Some("林老師")
        );
        assert!(clean_display_name(Some(&"字".repeat(21))).is_err());
        assert!(clean_display_name(Some(&"字".repeat(20))).is_ok());
        assert!(clean_display_name(Some("a\nb")).is_err());
        assert!(clean_display_name(Some("林\u{200b}老師")).is_err());
        assert!(clean_display_name(Some("a\u{202e}b")).is_err());
    }
}
