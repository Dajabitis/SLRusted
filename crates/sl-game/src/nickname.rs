//! `NicknameSync.UpdateNickname`: how the nickname from the authentication token is cleaned.
//! Strings are handled as UTF-16, like .NET, so lengths and cuts match the game.

use unicode_general_category::{GeneralCategory as C, get_general_category};

/// `NicknameSync` keeps at most this many UTF-16 units.
const MAX_LENGTH: usize = 48;

/// What `UpdateNickname` decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Nickname {
    Set(String),
    /// A null name: banned in the game; the nickname becomes "(null)".
    Null,
    /// Longer than 1024 units: banned in the game; the nickname becomes "(too long)".
    TooLong,
    /// Nothing printable: kicked with "You may not have an empty name."; "Empty Name".
    Empty,
}

impl Nickname {
    /// The value `_myNickSync` ends up with.
    pub fn synced(&self) -> String {
        match self {
            Nickname::Set(n) => my_nick(n),
            Nickname::Null => my_nick("(null)"),
            Nickname::TooLong => my_nick("(too long)"),
            Nickname::Empty => my_nick("Empty Name"),
        }
    }
}

fn is_letter_or_digit(c: char) -> bool {
    matches!(
        get_general_category(c),
        C::UppercaseLetter
            | C::LowercaseLetter
            | C::TitlecaseLetter
            | C::ModifierLetter
            | C::OtherLetter
            | C::DecimalNumber
    )
}

fn is_punctuation(c: char) -> bool {
    matches!(
        get_general_category(c),
        C::ConnectorPunctuation
            | C::DashPunctuation
            | C::OpenPunctuation
            | C::ClosePunctuation
            | C::InitialPunctuation
            | C::FinalPunctuation
            | C::OtherPunctuation
    )
}

fn is_symbol(c: char) -> bool {
    matches!(
        get_general_category(c),
        C::MathSymbol | C::CurrencySymbol | C::ModifierSymbol | C::OtherSymbol
    )
}

/// `UpdateNickname(n)`.
pub fn update_nickname(n: Option<&str>) -> Nickname {
    let Some(n) = n else { return Nickname::Null };
    let units: Vec<u16> = n.encode_utf16().collect();
    if units.len() > 1024 {
        return Nickname::TooLong;
    }
    let (text, printable) = clean(&units);
    if !printable {
        return Nickname::Empty;
    }
    let text = if text.len() > MAX_LENGTH {
        &text[..MAX_LENGTH]
    } else {
        &text[..]
    };
    Nickname::Set(String::from_utf16_lossy(text))
}

/// `CleanNickName`: keeps letters, digits, punctuation, symbols, whitespace other than
/// \n \r \t, and surrogate pairs; `printable` once anything but whitespace was kept.
fn clean(units: &[u16]) -> (Vec<u16>, bool) {
    let mut out = Vec::with_capacity(units.len());
    let mut printable = false;
    let mut high = u16::from(b'0');
    for &u in units {
        let is_high = (0xD800..0xDC00).contains(&u);
        let is_low = (0xDC00..0xE000).contains(&u);
        if !is_high && !is_low {
            let c = char::from_u32(u as u32).unwrap();
            if is_letter_or_digit(c) || is_punctuation(c) || is_symbol(c) {
                printable = true;
                out.push(u);
            } else if c.is_whitespace() && !matches!(c, '\n' | '\r' | '\t') {
                out.push(u);
            }
        } else if is_high {
            high = u;
        } else if (0xD800..0xDC00).contains(&high) {
            out.extend([high, u]);
            printable = true;
        }
    }
    (out, printable)
}

/// The `MyNick` setter: rich text brackets become full-width, and the result is cut to 48
/// units when the original is longer than that.
fn my_nick(value: &str) -> String {
    let text = value
        .replace('<', "＜")
        .replace("\\u003c", "＜")
        .replace('>', "＞")
        .replace("\\u003e", "＞");
    if value.encode_utf16().count() > MAX_LENGTH {
        let units: Vec<u16> = text.encode_utf16().take(MAX_LENGTH).collect();
        String::from_utf16_lossy(&units)
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleaning() {
        assert_eq!(update_nickname(Some("Pawmii")).synced(), "Pawmii");
        assert_eq!(
            update_nickname(Some("a\tb\nc <b>x</b> ★")).synced(),
            "abc ＜b＞x＜/b＞ ★"
        );
        assert_eq!(update_nickname(Some("😀")).synced(), "😀");
        assert_eq!(update_nickname(Some(" \u{200B} ")), Nickname::Empty);
        assert_eq!(update_nickname(None).synced(), "(null)");
        let long = "x".repeat(60);
        assert_eq!(update_nickname(Some(&long)).synced().len(), 48);
        assert_eq!(update_nickname(Some(&"y".repeat(1025))), Nickname::TooLong);
    }
}
