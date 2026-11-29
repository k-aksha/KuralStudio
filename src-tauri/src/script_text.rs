//! Script-aware text prep: sanitize, numbers, chunking for ta/hi/kn/ml/te.

use unicode_normalization::UnicodeNormalization;

use crate::db::ScriptLanguage;
use crate::tanglish::assist_latin_words;

const MAX_CHUNK_CHARS: usize = 180;
const TINY_CHUNK_CHARS: usize = 25;

pub fn prepare_script_text(
    text: &str,
    language: ScriptLanguage,
    normalize_numbers: bool,
    tanglish_assist: bool,
) -> (String, Vec<String>) {
    let clean = sanitize(text);
    let assisted = if tanglish_assist {
        assist_latin_words(&clean, language)
    } else {
        clean
    };
    let normalized = if normalize_numbers {
        expand_numbers(&assisted, language)
    } else {
        assisted
    };
    let chunks = chunk_text(&normalized, MAX_CHUNK_CHARS);
    (normalized, chunks)
}

pub fn chunk_text(text: &str, max_chars: usize) -> Vec<String> {
    let clean = sanitize(text);
    let mut pieces = Vec::new();
    for sentence in split_sentences(&clean) {
        if chars(&sentence) <= max_chars {
            pieces.push(sentence);
        } else {
            pieces.extend(split_long(&sentence, max_chars));
        }
    }
    merge_tiny(pieces, max_chars)
}

fn sanitize(text: &str) -> String {
    let nfc: String = text.nfc().collect();
    let mut out = String::new();
    let mut pending_space = false;
    let mut pending_break = false;
    for ch in nfc.chars() {
        if ch == '\n' || ch == '\r' {
            pending_break = true;
            pending_space = false;
            continue;
        }
        if ch.is_control() {
            continue;
        }
        if ch.is_whitespace() {
            pending_space = true;
            continue;
        }
        if pending_break && !out.is_empty() {
            out.push('\n');
        } else if pending_space && !out.is_empty() {
            out.push(' ');
        }
        pending_break = false;
        pending_space = false;
        out.push(ch);
    }
    out
}

fn split_sentences(text: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        current.push(ch);
        if matches!(ch, '.' | '?' | '!' | '\n' | '।' | '؟') {
            let trimmed = current.trim().to_string();
            if !trimmed.is_empty() {
                sentences.push(trimmed);
            }
            current.clear();
        }
    }
    let tail = current.trim().to_string();
    if !tail.is_empty() {
        sentences.push(tail);
    }
    sentences
}

fn split_long(sentence: &str, max_chars: usize) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut rest = sentence.trim();
    while chars(rest) > max_chars {
        let split_at = find_split(rest, max_chars);
        let (head, tail) = split_at_char(rest, split_at);
        let head = head.trim();
        if head.is_empty() {
            break;
        }
        pieces.push(head.to_string());
        rest = tail.trim();
    }
    if !rest.is_empty() {
        pieces.push(rest.to_string());
    }
    pieces
}

fn find_split(text: &str, max_chars: usize) -> usize {
    let limit = max_chars.min(chars(text));
    let prefix: String = text.chars().take(limit).collect();
    for mark in [',', ';', ' ', '،'] {
        if let Some(index) = prefix.rfind(mark) {
            let at = chars(&prefix[..index]) + 1;
            if at > 1 {
                return at;
            }
        }
    }
    limit.max(1)
}

fn split_at_char(text: &str, index: usize) -> (&str, &str) {
    let mut byte = text.len();
    for (count, (offset, _)) in text.char_indices().enumerate() {
        if count == index {
            byte = offset;
            break;
        }
    }
    text.split_at(byte)
}

fn merge_tiny(pieces: Vec<String>, max_chars: usize) -> Vec<String> {
    let mut merged = Vec::new();
    let mut index = 0;
    while index < pieces.len() {
        let mut current = pieces[index].trim().to_string();
        index += 1;
        while index < pieces.len() && chars(&current) < TINY_CHUNK_CHARS {
            let next = pieces[index].trim();
            let gap = usize::from(!current.is_empty());
            if chars(&current) + gap + chars(next) <= max_chars {
                if !current.is_empty() {
                    current.push(' ');
                }
                current.push_str(next);
                index += 1;
            } else {
                break;
            }
        }
        if !current.is_empty() {
            merged.push(current);
        }
    }
    merged
}

fn expand_numbers(text: &str, language: ScriptLanguage) -> String {
    let chars_vec: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < chars_vec.len() {
        if is_number_digit(chars_vec[index]) {
            let start = index;
            let mut digits = String::new();
            while index < chars_vec.len() && is_number_digit(chars_vec[index]) {
                digits.push(ascii_digit(chars_vec[index]));
                index += 1;
            }
            if digits.len() <= 6 {
                if let Ok(value) = digits.parse::<u32>() {
                    out.push_str(&number_to_words(value, language));
                    continue;
                }
            }
            for ch in &chars_vec[start..index] {
                out.push(*ch);
            }
        } else {
            out.push(chars_vec[index]);
            index += 1;
        }
    }
    out
}

fn is_number_digit(ch: char) -> bool {
    ch.is_ascii_digit()
        || ('௦'..='௯').contains(&ch)
        || ('०'..='९').contains(&ch)
        || ('೦'..='೯').contains(&ch)
        || ('൦'..='൯').contains(&ch)
        || ('౦'..='౯').contains(&ch)
}

fn ascii_digit(ch: char) -> char {
    if ch.is_ascii_digit() {
        return ch;
    }
    let base = if ('௦'..='௯').contains(&ch) {
        '௦'
    } else if ('०'..='९').contains(&ch) {
        '०'
    } else if ('೦'..='೯').contains(&ch) {
        '೦'
    } else if ('൦'..='൯').contains(&ch) {
        '൦'
    } else if ('౦'..='౯').contains(&ch) {
        '౦'
    } else {
        return ch;
    };
    char::from_u32(u32::from('0') + u32::from(ch) - u32::from(base)).unwrap_or(ch)
}

pub fn number_to_words(value: u32, language: ScriptLanguage) -> String {
    match language {
        ScriptLanguage::Ta => crate::tamil_text::number_to_tamil(value),
        ScriptLanguage::Hi => number_hi(value),
        ScriptLanguage::Kn => number_kn(value),
        ScriptLanguage::Ml => number_ml(value),
        ScriptLanguage::Te => number_te(value),
    }
}

fn number_hi(value: u32) -> String {
    indic_scale(
        value,
        &["शून्य", "एक", "दो", "तीन", "चार", "पाँच", "छह", "सात", "आठ", "नौ"],
        &[
            "", "दस", "ग्यारह", "बारह", "तेरह", "चौदह", "पंद्रह", "सोलह", "सत्रह", "अठारह", "उन्नीस",
        ],
        &[
            "", "", "बीस", "तीस", "चालीस", "पचास", "साठ", "सत्तर", "अस्सी", "नब्बे",
        ],
        "सौ",
        "हज़ार",
        "लाख",
        true,
    )
}

fn number_kn(value: u32) -> String {
    indic_scale(
        value,
        &[
            "ಸೊನ್ನೆ", "ಒಂದು", "ಎರಡು", "ಮೂರು", "ನಾಲ್ಕು", "ಐದು", "ಆರು", "ಏಳು", "ಎಂಟು", "ಒಂಬತ್ತು",
        ],
        &[
            "", "ಹತ್ತು", "ಹನ್ನೊಂದು", "ಹನ್ನೆರಡು", "ಹದಿಮೂರು", "ಹದಿನಾಲ್ಕು", "ಹದಿನೈದು", "ಹದಿನಾರು",
            "ಹದಿನೇಳು", "ಹದಿನೆಂಟು", "ಹತ್ತೊಂಬತ್ತು",
        ],
        &[
            "", "", "ಇಪ್ಪತ್ತು", "ಮೂವತ್ತು", "ನಲವತ್ತು", "ಐವತ್ತು", "ಅರವತ್ತು", "ಎಪ್ಪತ್ತು", "ಎಂಭತ್ತು",
            "ತೊಂಬತ್ತು",
        ],
        "ನೂರು",
        "ಸಾವಿರ",
        "ಲಕ್ಷ",
        false,
    )
}

fn number_ml(value: u32) -> String {
    indic_scale(
        value,
        &[
            "പൂജ്യം", "ഒന്ന്", "രണ്ട്", "മൂന്ന്", "നാല്", "അഞ്ച്", "ആറ്", "ഏഴ്", "എട്ട്", "ഒമ്പത്",
        ],
        &[
            "", "പത്ത്", "പതിനൊന്ന്", "പന്ത്രണ്ട്", "പതിമൂന്ന്", "പതിനാല്", "പതിനഞ്ച്", "പതിനാറ്",
            "പതിനേഴ്", "പതിനെട്ട്", "പത്തൊമ്പത്",
        ],
        &[
            "", "", "ഇരുപത്", "മുപ്പത്", "നാൽപ്പത്", "അൻപത്", "അറുപത്", "എഴുപത്", "എൺപത്",
            "തൊണ്ണൂറ്",
        ],
        "നൂറ്",
        "ആയിരം",
        "ലക്ഷം",
        false,
    )
}

fn number_te(value: u32) -> String {
    indic_scale(
        value,
        &[
            "సున్నా", "ఒకటి", "రెండు", "మూడు", "నాలుగు", "ఐదు", "ఆరు", "ఏడు", "ఎనిమిది", "తొమ్మిది",
        ],
        &[
            "", "పది", "పదకొండు", "పన్నెండు", "పదమూడు", "పద్నాలుగు", "పదిహేను", "పదహారు", "పదిహేడు",
            "పద్దెనిమిది", "పందొమ్మిది",
        ],
        &[
            "", "", "ఇరవై", "ముప్పై", "నలభై", "యాభై", "అరవై", "డెబ్బై", "ఎనభై", "తొంభై",
        ],
        "వంద",
        "వేయి",
        "లక్ష",
        false,
    )
}

fn indic_scale(
    value: u32,
    ones: &[&str],
    teens: &[&str],
    tens: &[&str],
    hundred: &str,
    thousand: &str,
    lakh: &str,
    hindi_style_compound: bool,
) -> String {
    if value > 999_999 {
        return value.to_string();
    }
    if value == 0 {
        return ones[0].to_string();
    }
    let mut rest = value;
    let mut parts = Vec::new();
    if rest >= 100_000 {
        let n = rest / 100_000;
        rest %= 100_000;
        parts.push(format!("{} {}", below_hundred(n, ones, teens, tens), lakh));
    }
    if rest >= 1_000 {
        let n = rest / 1_000;
        rest %= 1_000;
        parts.push(format!("{} {}", below_thousand(n, ones, teens, tens, hundred), thousand));
    }
    if rest > 0 {
        parts.push(below_thousand(rest, ones, teens, tens, hundred));
    }
    let _ = hindi_style_compound;
    parts.join(" ")
}

fn below_thousand(
    value: u32,
    ones: &[&str],
    teens: &[&str],
    tens: &[&str],
    hundred: &str,
) -> String {
    if value < 100 {
        return below_hundred(value, ones, teens, tens);
    }
    let h = value / 100;
    let r = value % 100;
    if r == 0 {
        format!("{} {}", ones[h as usize], hundred)
    } else {
        format!(
            "{} {} {}",
            ones[h as usize],
            hundred,
            below_hundred(r, ones, teens, tens)
        )
    }
}

fn below_hundred(value: u32, ones: &[&str], teens: &[&str], tens: &[&str]) -> String {
    match value {
        0 => String::new(),
        1..=9 => ones[value as usize].to_string(),
        10..=19 => teens[(value - 9) as usize].to_string(),
        _ => {
            let t = value / 10;
            let o = value % 10;
            if o == 0 {
                tens[t as usize].to_string()
            } else {
                format!("{} {}", tens[t as usize], ones[o as usize])
            }
        }
    }
}

fn chars(text: &str) -> usize {
    text.chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hindi_numbers_expand() {
        assert!(number_to_words(20, ScriptLanguage::Hi).contains("बीस"));
        assert!(number_to_words(105, ScriptLanguage::Hi).contains("सौ"));
    }

    #[test]
    fn latin_kept_when_assist_off() {
        let (text, _) =
            prepare_script_text("நான் office போறேன்", ScriptLanguage::Ta, false, false);
        assert!(text.contains("office"));
    }
}
