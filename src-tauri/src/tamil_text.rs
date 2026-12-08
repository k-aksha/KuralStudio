use unicode_normalization::UnicodeNormalization;

use crate::db::ScriptLanguage;
use crate::script_text::prepare_script_text;

#[allow(dead_code)]
const MAX_CHUNK_CHARS: usize = 180;
const TINY_CHUNK_CHARS: usize = 25;

#[allow(dead_code)]
pub fn prepare_tamil_text(text: &str, normalize_numbers: bool) -> (String, Vec<String>) {
    prepare_script_text(text, ScriptLanguage::Ta, normalize_numbers, false)
}

pub fn chunk_tamil_text(text: &str, max_chars: usize) -> Vec<String> {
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
        if matches!(ch, '.' | '?' | '!' | '\n' | '।') {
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
    let boundaries = [',', ';', ' '];
    for mark in boundaries {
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

fn expand_numbers(text: &str) -> String {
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
                if let Ok(value) = digits.parse::<u64>() {
                    out.push_str(&number_to_tamil(value));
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
    ch.is_ascii_digit() || ('௦'..='௯').contains(&ch)
}

fn ascii_digit(ch: char) -> char {
    if ch.is_ascii_digit() {
        ch
    } else {
        char::from_u32(u32::from('0') + u32::from(ch) - u32::from('௦')).unwrap_or(ch)
    }
}

pub fn number_to_tamil(value: u64) -> String {
    if value == 0 {
        return "பூஜ்யம்".to_string();
    }
    let mut parts = Vec::new();
    if value >= 10_000_000 {
        let crores = value / 10_000_000;
        let head = if crores == 1 {
            "ஒரு".to_string()
        } else {
            number_to_tamil(crores)
        };
        let more = value % 10_000_000 > 0;
        parts.push(format!("{head} {}", if more { "கோடியே" } else { "கோடி" }));
    }
    let mut rest = (value % 10_000_000) as u32;
    if rest >= 100_000 {
        let lakhs = rest / 100_000;
        rest %= 100_000;
        parts.push(lakh_phrase(lakhs, rest > 0));
    }
    if rest >= 1_000 {
        let thousands = rest / 1_000;
        rest %= 1_000;
        parts.push(thousand_phrase(thousands, rest > 0));
    }
    if rest > 0 {
        parts.push(below_thousand(rest));
    }
    parts.join(" ")
}

fn lakh_phrase(lakhs: u32, has_rest: bool) -> String {
    let stem = if lakhs == 1 {
        "ஒரு".to_string()
    } else {
        below_thousand(lakhs)
    };
    if has_rest {
        format!("{stem} இலட்சத்து")
    } else {
        format!("{stem} இலட்சம்")
    }
}

fn thousand_phrase(thousands: u32, has_rest: bool) -> String {
    let tail = if has_rest { "யிரத்து" } else { "யிரம்" };
    match thousands {
        1 => {
            if has_rest {
                "ஆயிரத்து".to_string()
            } else {
                "ஆயிரம்".to_string()
            }
        }
        2 => format!("இரண்டா{tail}"),
        3 => format!("மூவா{tail}"),
        4 => format!("நாலா{tail}"),
        5 => format!("ஐயா{tail}"),
        6 => format!("ஆறா{tail}"),
        7 => format!("ஏழா{tail}"),
        8 => format!("எட்டா{tail}"),
        9 => format!("ஒன்பதா{tail}"),
        _ => {
            let head = below_thousand(thousands);
            if has_rest {
                format!("{head} ஆயிரத்து")
            } else {
                format!("{head} ஆயிரம்")
            }
        }
    }
}

fn below_thousand(value: u32) -> String {
    let hundreds = value / 100;
    let rest = value % 100;
    if hundreds == 0 {
        return below_hundred(rest);
    }
    let word = if rest == 0 {
        hundred_alone(hundreds)
    } else {
        hundred_prefix(hundreds)
    };
    if rest == 0 {
        word
    } else {
        format!("{word} {}", below_hundred(rest))
    }
}

fn hundred_alone(hundreds: u32) -> String {
    match hundreds {
        1 => "நூறு",
        2 => "இருநூறு",
        3 => "முன்னூறு",
        4 => "நானூறு",
        5 => "ஐந்நூறு",
        6 => "அறுநூறு",
        7 => "எழுநூறு",
        8 => "எண்ணூறு",
        9 => "தொள்ளாயிரம்",
        _ => "",
    }
    .to_string()
}

fn hundred_prefix(hundreds: u32) -> String {
    match hundreds {
        1 => "நூற்று",
        2 => "இருநூற்று",
        3 => "முன்னூற்று",
        4 => "நானூற்று",
        5 => "ஐந்நூற்று",
        6 => "அறுநூற்று",
        7 => "எழுநூற்று",
        8 => "எண்ணூற்று",
        9 => "தொள்ளாயிரத்து",
        _ => "",
    }
    .to_string()
}

fn below_hundred(value: u32) -> String {
    match value {
        0 => String::new(),
        1 => "ஒன்று".into(),
        2 => "இரண்டு".into(),
        3 => "மூன்று".into(),
        4 => "நான்கு".into(),
        5 => "ஐந்து".into(),
        6 => "ஆறு".into(),
        7 => "ஏழு".into(),
        8 => "எட்டு".into(),
        9 => "ஒன்பது".into(),
        10 => "பத்து".into(),
        11 => "பதினொன்று".into(),
        12 => "பன்னிரண்டு".into(),
        13 => "பதிமூன்று".into(),
        14 => "பதினான்கு".into(),
        15 => "பதினைந்து".into(),
        16 => "பதினாறு".into(),
        17 => "பதினேழு".into(),
        18 => "பதினெட்டு".into(),
        19 => "பத்தொன்பது".into(),
        20 => "இருபது".into(),
        30 => "முப்பது".into(),
        40 => "நாற்பது".into(),
        50 => "ஐம்பது".into(),
        60 => "அறுபது".into(),
        70 => "எழுபது".into(),
        80 => "எண்பது".into(),
        90 => "தொண்ணூறு".into(),
        _ => {
            let tens = match value / 10 {
                2 => "இருபத்து",
                3 => "முப்பத்து",
                4 => "நாற்பத்து",
                5 => "ஐம்பத்து",
                6 => "அறுபத்து",
                7 => "எழுபத்து",
                8 => "எண்பத்து",
                9 => "தொண்ணூற்று",
                _ => "",
            };
            format!("{tens} {}", below_hundred(value % 10))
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
    fn numbers_match_the_spoken_forms() {
        assert_eq!(number_to_tamil(20), "இருபது");
        assert_eq!(number_to_tamil(105), "நூற்று ஐந்து");
        assert_eq!(number_to_tamil(2026), "இரண்டாயிரத்து இருபத்து ஆறு");
        let spoken = expand_numbers("வருடம் ௨௦௨௬ ஆகும்");
        assert_eq!(spoken, "வருடம் இரண்டாயிரத்து இருபத்து ஆறு ஆகும்");
    }

    #[test]
    fn long_paragraph_chunks_stay_within_180_characters() {
        let sentence = "தமிழ் குரல் இங்கே தெளிவாகவும் இயற்கையாகவும் ஒலிக்க வேண்டும். ";
        let mut text = String::new();
        while text.chars().count() < 500 {
            text.push_str(sentence);
        }
        assert!(text.chars().count() >= 500);
        let chunks = chunk_tamil_text(&text, 180);
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|chunk| chunk.chars().count() <= 180));
        assert!(chunks.iter().all(|chunk| chunk.ends_with('.')));
    }

    #[test]
    fn oversized_sentence_splits_on_a_comma_and_tiny_pieces_merge() {
        let long = format!("{}, {}", "அ".repeat(100), "ஆ".repeat(100));
        let chunks = chunk_tamil_text(&long, 180);
        assert!(chunks.iter().all(|chunk| chunk.chars().count() <= 180));
        assert!(chunks.len() >= 2);

        let tiny = chunk_tamil_text("ஆம். இல்லை. இது ஒரு நீண்ட தமிழ் வாக்கியம் ஆகும்.", 180);
        assert_eq!(tiny.len(), 1);
        assert!(tiny[0].contains("ஆம்"));
        assert!(tiny[0].contains("நீண்ட"));
    }
}
