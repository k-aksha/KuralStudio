//! Script-aware text prep: sanitize, numbers, chunking for ta/hi/kn/ml/te.

use unicode_normalization::UnicodeNormalization;

use crate::db::ScriptLanguage;
use crate::tanglish::assist_latin_words;
use crate::numbers::expand_numbers;

const MAX_CHUNK_CHARS: usize = 180;
const TINY_CHUNK_CHARS: usize = 25;

pub fn prepare_script_text(
    text: &str,
    language: ScriptLanguage,
    normalize_numbers: bool,
    tanglish_assist: bool,
) -> (String, Vec<String>) {
    let clean = sanitize(text);
    // One voice can speak every language, so each sentence's numbers and English
    // words follow the script it is written in, not the voice's own language.
    // A sentence with no Indic letters (only digits or English) takes the
    // language of the sentence before it, else of the whole text, else the voice's.
    let fallback = detect_script_language(&clean).unwrap_or(language);
    let mut previous: Option<ScriptLanguage> = None;
    let mut normalized = String::new();
    for segment in split_keeping_marks(&clean) {
        let segment_language = detect_script_language(&segment)
            .or(previous)
            .unwrap_or(fallback);
        previous = Some(segment_language);
        // Numbers first, so "Rs" before an amount is read as rupees, not
        // respelled as an English word.
        let expanded = if normalize_numbers {
            expand_numbers(&segment, segment_language)
        } else {
            segment
        };
        let assisted = if tanglish_assist {
            assist_latin_words(&expanded, segment_language)
        } else {
            expanded
        };
        normalized.push_str(&assisted);
    }
    let chunks = chunk_text(&normalized, MAX_CHUNK_CHARS);
    (normalized, chunks)
}

/// The language whose script has the most letters in `text`, if any.
pub fn detect_script_language(text: &str) -> Option<ScriptLanguage> {
    let mut counts = [0usize; 5];
    for ch in text.chars() {
        let slot = match u32::from(ch) {
            0x0B80..=0x0BFF => 0, // Tamil
            0x0900..=0x097F | 0xA8E0..=0xA8FF => 1, // Devanagari
            0x0C80..=0x0CFF => 2, // Kannada
            0x0D00..=0x0D7F => 3, // Malayalam
            0x0C00..=0x0C7F => 4, // Telugu
            _ => continue,
        };
        counts[slot] += 1;
    }
    let (slot, count) = counts
        .iter()
        .enumerate()
        .max_by_key(|(slot, count)| (**count, std::cmp::Reverse(*slot)))?;
    if *count == 0 {
        return None;
    }
    Some(match slot {
        0 => ScriptLanguage::Ta,
        1 => ScriptLanguage::Hi,
        2 => ScriptLanguage::Kn,
        3 => ScriptLanguage::Ml,
        _ => ScriptLanguage::Te,
    })
}

/// Splits after sentence marks, keeping every character, so joining the parts
/// gives back `text` exactly. A '.' between digits (3.5) does not split.
fn split_keeping_marks(text: &str) -> Vec<String> {
    let chars_vec: Vec<char> = text.chars().collect();
    let mut parts = Vec::new();
    let mut current = String::new();
    for (index, ch) in chars_vec.iter().enumerate() {
        current.push(*ch);
        let ends = match ch {
            '?' | '!' | '\n' | '।' | '॥' => true,
            '.' => !chars_vec
                .get(index + 1)
                .is_some_and(|next| next.is_alphanumeric()),
            _ => false,
        };
        if ends {
            parts.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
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

fn chars(text: &str) -> usize {
    text.chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::numbers::number_to_words;

    #[test]
    fn hindi_numbers_expand() {
        assert!(number_to_words(20, ScriptLanguage::Hi).contains("बीस"));
        assert!(number_to_words(105, ScriptLanguage::Hi).contains("सौ"));
    }

    #[test]
    fn detects_script_from_text() {
        assert_eq!(detect_script_language("नमस्ते 25"), Some(ScriptLanguage::Hi));
        assert_eq!(detect_script_language("ನಮಸ್ಕಾರ"), Some(ScriptLanguage::Kn));
        assert_eq!(detect_script_language("നമസ്കാരം"), Some(ScriptLanguage::Ml));
        assert_eq!(detect_script_language("నమస్కారం"), Some(ScriptLanguage::Te));
        assert_eq!(detect_script_language("வணக்கம்"), Some(ScriptLanguage::Ta));
        assert_eq!(detect_script_language("hello 25"), None);
    }

    #[test]
    fn numbers_follow_the_text_not_the_voice() {
        // A Tamil voice reading Hindi: the number is spoken in Hindi.
        let (text, _) = prepare_script_text("मेरे पास 20 किताबें हैं।", ScriptLanguage::Ta, true, false);
        assert!(text.contains("बीस"), "{text}");
        assert!(!text.contains("20"));
    }

    #[test]
    fn each_sentence_keeps_its_own_language() {
        let (text, _) = prepare_script_text(
            "என்னிடம் 20 புத்தகங்கள். मेरे पास 20 किताबें हैं।",
            ScriptLanguage::Kn,
            true,
            false,
        );
        assert!(text.contains(&number_to_words(20, ScriptLanguage::Ta)), "{text}");
        assert!(text.contains("बीस"), "{text}");
    }

    #[test]
    fn digit_only_sentence_takes_the_language_around_it() {
        let (text, _) = prepare_script_text("नमस्ते। 5!", ScriptLanguage::Ta, true, false);
        assert!(text.contains(&number_to_words(5, ScriptLanguage::Hi)), "{text}");
        let (decimal, _) = prepare_script_text("कीमत 3.5 है", ScriptLanguage::Ta, true, false);
        assert!(decimal.contains(&number_to_words(5, ScriptLanguage::Hi)), "{decimal}");
    }

    #[test]
    fn latin_only_text_uses_the_voice_language() {
        let (text, _) = prepare_script_text("Room 12", ScriptLanguage::Hi, true, false);
        assert!(text.contains(&number_to_words(12, ScriptLanguage::Hi)), "{text}");
    }

    #[test]
    fn latin_kept_when_assist_off() {
        let (text, _) =
            prepare_script_text("நான் office போறேன்", ScriptLanguage::Ta, false, false);
        assert!(text.contains("office"));
    }
}
