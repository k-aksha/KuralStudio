//! Light pronunciation assist for Latin words mixed into Indic scripts.

use crate::db::ScriptLanguage;

/// Common English loanwords → Tamil phonetic spelling for clearer TTS.
const TA_LEXICON: &[(&str, &str)] = &[
    ("office", "ஆபீஸ்"),
    ("meeting", "மீட்டிங்"),
    ("phone", "போன்"),
    ("call", "கால்"),
    ("message", "மெசேஜ்"),
    ("email", "இமெயில்"),
    ("mail", "மெயில்"),
    ("google", "கூகுள்"),
    ("whatsapp", "வாட்ஸ்அப்"),
    ("facebook", "பேஸ்புக்"),
    ("instagram", "இன்ஸ்டாகிராம்"),
    ("youtube", "யூடியூப்"),
    ("wifi", "வைஃபை"),
    ("internet", "இண்டர்நெட்"),
    ("computer", "கம்ப்யூட்டர்"),
    ("laptop", "லாப்டாப்"),
    ("mobile", "மொபைல்"),
    ("video", "வீடியோ"),
    ("photo", "போட்டோ"),
    ("camera", "கேமரா"),
    ("school", "ஸ்கூல்"),
    ("college", "காலேஜ்"),
    ("hospital", "ஹாஸ்பிடல்"),
    ("doctor", "டாக்டர்"),
    ("police", "போலீஸ்"),
    ("hotel", "ஹோட்டல்"),
    ("shop", "ஷாப்"),
    ("market", "மார்க்கெட்"),
    ("bus", "பஸ்"),
    ("train", "ட்ரெய்ன்"),
    ("ticket", "டிக்கெட்"),
    ("ok", "ஓகே"),
    ("okay", "ஓகே"),
    ("bye", "பை"),
    ("hello", "ஹலோ"),
    ("hi", "ஹாய்"),
    ("sir", "சர்"),
    ("madam", "மேடம்"),
    ("please", "ப்ளீஸ்"),
    ("sorry", "சாரி"),
    ("thank", "தேங்க்"),
    ("thanks", "தேங்க்ஸ்"),
    ("welcome", "வெல்கம்"),
    ("number", "நம்பர்"),
    ("time", "டைம்"),
    ("date", "டேட்"),
    ("today", "டுடே"),
    ("tomorrow", "டுமாரோ"),
    ("yesterday", "யெஸ்டர்டே"),
    ("online", "ஆன்லைன்"),
    ("offline", "ஆஃப்லைன்"),
    ("app", "ஆப்"),
    ("file", "ஃபைல்"),
    ("folder", "ஃபோல்டர்"),
    ("password", "பாஸ்வேர்ட்"),
    ("account", "அக்கவுண்ட்"),
    ("bank", "பேங்க்"),
    ("cash", "கேஷ்"),
    ("card", "கார்டு"),
    ("bill", "பில்"),
    ("order", "ஆர்டர்"),
    ("delivery", "டெலிவரி"),
    ("address", "அட்ரஸ்"),
    ("home", "ஹோம்"),
    ("work", "வொர்க்"),
    ("team", "டீம்"),
    ("boss", "பாஸ்"),
    ("friend", "ஃபிரண்ட்"),
    ("family", "ஃபேமிலி"),
];

const HI_LEXICON: &[(&str, &str)] = &[
    ("office", "ऑफिस"),
    ("meeting", "मीटिंग"),
    ("phone", "फोन"),
    ("call", "कॉल"),
    ("message", "मैसेज"),
    ("email", "ईमेल"),
    ("google", "गूगल"),
    ("whatsapp", "व्हाट्सऐप"),
    ("ok", "ओके"),
    ("hello", "हैलो"),
    ("please", "प्लीज़"),
    ("sorry", "सॉरी"),
    ("thanks", "थैंक्स"),
    ("school", "स्कूल"),
    ("college", "कॉलेज"),
    ("hospital", "हॉस्पिटल"),
    ("doctor", "डॉक्टर"),
    ("bus", "बस"),
    ("train", "ट्रेन"),
    ("mobile", "मोबाइल"),
    ("laptop", "लैपटॉप"),
    ("wifi", "वाइफ़ाई"),
    ("internet", "इंटरनेट"),
];

pub fn assist_latin_words(text: &str, language: ScriptLanguage) -> String {
    let lexicon = match language {
        ScriptLanguage::Ta => TA_LEXICON,
        ScriptLanguage::Hi => HI_LEXICON,
        // For Kn/Ml/Te keep Latin but isolate words so the model reads them as units.
        ScriptLanguage::Kn | ScriptLanguage::Ml | ScriptLanguage::Te => &[],
    };
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_ascii_alphabetic() {
            let mut word = String::new();
            word.push(ch);
            while let Some(next) = chars.peek().copied() {
                if next.is_ascii_alphabetic() || next == '\'' {
                    word.push(chars.next().unwrap());
                } else {
                    break;
                }
            }
            let replaced = lookup(&word, lexicon).unwrap_or_else(|| isolate_latin(&word, language));
            // Keep Tamil/Indic letters from gluing to Latin leftovers.
            if out
                .chars()
                .last()
                .is_some_and(|prev| !prev.is_whitespace() && !prev.is_ascii_punctuation())
            {
                out.push(' ');
            }
            out.push_str(&replaced);
            if chars
                .peek()
                .copied()
                .is_some_and(|next| !next.is_whitespace() && !next.is_ascii_punctuation())
            {
                out.push(' ');
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn lookup(word: &str, lexicon: &[(&str, &str)]) -> Option<String> {
    let key = word.to_ascii_lowercase();
    lexicon
        .iter()
        .find(|(english, _)| *english == key)
        .map(|(_, spoken)| (*spoken).to_string())
}

fn isolate_latin(word: &str, language: ScriptLanguage) -> String {
    match language {
        ScriptLanguage::Ta | ScriptLanguage::Hi => word.to_string(),
        _ => word.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tamil_office_becomes_phonetic() {
        let out = assist_latin_words("நான் office போறேன்", ScriptLanguage::Ta);
        assert!(out.contains("ஆபீஸ்"));
        assert!(!out.to_ascii_lowercase().contains("office"));
    }

    #[test]
    fn hindi_meeting_maps() {
        let out = assist_latin_words("कल meeting है", ScriptLanguage::Hi);
        assert!(out.contains("मीटिंग"));
    }
}
