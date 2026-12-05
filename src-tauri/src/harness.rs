//! Performance cues embedded in the script as `[tag]` markers.
//! Silence cues become real gaps when stitching. Delivery and line-shape
//! cues reshape the spoken text (IndicF5 has no separate emotion API).

use crate::db::ScriptLanguage;
use crate::expression::{compile_score, PerformanceScore};
use crate::script_text::prepare_script_text;

const DEFAULT_CHUNK_GAP_MS: u32 = 250;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Normal,
    Excited,
    Calm,
    Firm,
    Warm,
    Quiet,
    Urgent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineShape {
    Plain,
    Question,
    Stress,
    Aside,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ScriptBeat {
    Speak {
        text: String,
        delivery: Delivery,
        shape: LineShape,
    },
    Silence {
        millis: u32,
        label: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum RenderItem {
    Speak {
        text: String,
        score: PerformanceScore,
    },
    Silence { millis: u32 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PreparedScript {
    pub normalized: String,
    pub items: Vec<RenderItem>,
    pub speak_count: usize,
}

pub fn prepare_script(
    text: &str,
    language: ScriptLanguage,
    normalize_numbers: bool,
    tanglish_assist: bool,
) -> PreparedScript {
    let beats = parse_cues(text);
    let mut items = Vec::new();
    let mut normalized_parts = Vec::new();
    let mut speak_count = 0usize;

    for beat in beats {
        match beat {
            ScriptBeat::Silence { millis, .. } => {
                if millis > 0 {
                    items.push(RenderItem::Silence { millis });
                }
            }
            ScriptBeat::Speak {
                text,
                delivery,
                shape,
            } => {
                let shaped = apply_performance(&text, delivery, shape);
                if shaped.trim().is_empty() {
                    continue;
                }
                let (normalized, chunks) =
                    prepare_script_text(&shaped, language, normalize_numbers, tanglish_assist);
                if chunks.is_empty() {
                    continue;
                }
                normalized_parts.push(normalized);
                for (index, chunk) in chunks.into_iter().enumerate() {
                    if index > 0 {
                        items.push(RenderItem::Silence {
                            millis: DEFAULT_CHUNK_GAP_MS,
                        });
                    }
                    let score = compile_score(&chunk, delivery, shape);
                    items.push(RenderItem::Speak {
                        text: chunk,
                        score,
                    });
                    speak_count += 1;
                }
            }
        }
    }

    PreparedScript {
        normalized: normalized_parts.join(" "),
        items,
        speak_count,
    }
}

pub fn parse_cues(text: &str) -> Vec<ScriptBeat> {
    if text.contains("{|") {
        parse_markup_cues(text)
    } else {
        parse_legacy_bracket_cues(text)
    }
}

/// Span markup: `{|delivery:excited|}text{|/|}` and `{|silence:pause|}`.
fn parse_markup_cues(text: &str) -> Vec<ScriptBeat> {
    let mut beats = Vec::new();
    let mut buf = String::new();
    let mut delivery = Delivery::Normal;
    let mut shape = LineShape::Plain;
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0usize;

    while index < chars.len() {
        if chars[index] == '{' && index + 1 < chars.len() && chars[index + 1] == '|' {
            if let Some((body, next)) = read_markup(&chars, index) {
                let body = body.trim().to_ascii_lowercase();
                if body == "/" {
                    flush_speech(&mut beats, &mut buf, delivery, shape);
                    delivery = Delivery::Normal;
                    shape = LineShape::Plain;
                    index = next;
                    continue;
                }
                if let Some(rest) = body.strip_prefix("silence:") {
                    flush_speech(&mut beats, &mut buf, delivery, shape);
                    if let Some(silence) = silence_for(rest.trim()) {
                        beats.push(silence);
                    }
                    delivery = Delivery::Normal;
                    shape = LineShape::Plain;
                    index = next;
                    continue;
                }
                flush_speech(&mut beats, &mut buf, delivery, shape);
                let (next_delivery, next_shape) = parse_mark_body(&body);
                delivery = next_delivery;
                shape = next_shape;
                index = next;
                continue;
            }
        }
        buf.push(chars[index]);
        index += 1;
    }
    flush_speech(&mut beats, &mut buf, delivery, shape);
    beats
}

fn parse_legacy_bracket_cues(text: &str) -> Vec<ScriptBeat> {
    let mut beats = Vec::new();
    let mut buf = String::new();
    let mut delivery = Delivery::Normal;
    let mut shape = LineShape::Plain;
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0usize;

    while index < chars.len() {
        if chars[index] == '[' {
            if let Some((tag, next)) = read_tag(&chars, index) {
                flush_speech(&mut beats, &mut buf, delivery, shape);
                if let Some(silence) = silence_for(&tag) {
                    beats.push(silence);
                } else if let Some(next_delivery) = delivery_for(&tag) {
                    delivery = next_delivery;
                } else if let Some(next_shape) = shape_for(&tag) {
                    shape = next_shape;
                } else {
                    buf.push('[');
                    buf.push_str(&tag);
                    buf.push(']');
                }
                index = next;
                continue;
            }
        }
        buf.push(chars[index]);
        index += 1;
    }
    flush_speech(&mut beats, &mut buf, delivery, shape);
    beats
}

fn read_markup(chars: &[char], start: usize) -> Option<(String, usize)> {
    if start + 1 >= chars.len() || chars[start] != '{' || chars[start + 1] != '|' {
        return None;
    }
    let mut end = start + 2;
    while end + 1 < chars.len() {
        if chars[end] == '|' && chars[end + 1] == '}' {
            let body: String = chars[start + 2..end].iter().collect();
            return Some((body, end + 2));
        }
        if chars[end] == '{' {
            return None;
        }
        end += 1;
    }
    None
}

fn parse_mark_body(body: &str) -> (Delivery, LineShape) {
    let mut delivery = Delivery::Normal;
    let mut shape = LineShape::Plain;
    for part in body.split(';') {
        let part = part.trim();
        if let Some(value) = part.strip_prefix("delivery:") {
            if let Some(parsed) = delivery_for(value.trim()) {
                delivery = parsed;
            }
        } else if let Some(value) = part.strip_prefix("shape:") {
            if let Some(parsed) = shape_for(value.trim()) {
                shape = parsed;
            }
        }
    }
    (delivery, shape)
}

fn flush_speech(
    beats: &mut Vec<ScriptBeat>,
    buf: &mut String,
    delivery: Delivery,
    shape: LineShape,
) {
    let text = buf.trim().to_string();
    buf.clear();
    if text.is_empty() {
        return;
    }
    beats.push(ScriptBeat::Speak {
        text,
        delivery,
        shape,
    });
}

fn read_tag(chars: &[char], start: usize) -> Option<(String, usize)> {
    if start >= chars.len() || chars[start] != '[' {
        return None;
    }
    let mut end = start + 1;
    while end < chars.len() && chars[end] != ']' {
        if chars[end] == '[' {
            return None;
        }
        end += 1;
    }
    if end >= chars.len() {
        return None;
    }
    let tag: String = chars[start + 1..end]
        .iter()
        .collect::<String>()
        .trim()
        .to_ascii_lowercase();
    if tag.is_empty() || !tag.chars().all(|ch| ch.is_ascii_alphabetic() || ch == '_') {
        return None;
    }
    Some((tag, end + 1))
}

fn silence_for(tag: &str) -> Option<ScriptBeat> {
    let (millis, label) = match tag {
        "beat" => (250, "beat"),
        "pause" | "short" | "short_pause" => (400, "pause"),
        "breath" => (550, "breath"),
        "long" | "long_pause" => (900, "long"),
        _ => return None,
    };
    Some(ScriptBeat::Silence { millis, label })
}

fn delivery_for(tag: &str) -> Option<Delivery> {
    Some(match tag {
        "normal" => Delivery::Normal,
        "excited" => Delivery::Excited,
        "calm" => Delivery::Calm,
        "firm" => Delivery::Firm,
        "warm" => Delivery::Warm,
        "quiet" => Delivery::Quiet,
        "urgent" => Delivery::Urgent,
        _ => return None,
    })
}

fn shape_for(tag: &str) -> Option<LineShape> {
    Some(match tag {
        "question" => LineShape::Question,
        "stress" => LineShape::Stress,
        "aside" => LineShape::Aside,
        "plain" => LineShape::Plain,
        _ => return None,
    })
}

pub fn apply_performance(text: &str, delivery: Delivery, shape: LineShape) -> String {
    let mut out = text.trim().to_string();
    if out.is_empty() {
        return out;
    }
    out = match shape {
        LineShape::Plain => out,
        LineShape::Question => ensure_ending(out, '?'),
        LineShape::Stress => ensure_ending(out, '!'),
        LineShape::Aside => wrap_aside(out),
    };
    out = match delivery {
        Delivery::Normal => out,
        Delivery::Excited | Delivery::Urgent => ensure_ending(out, '!'),
        Delivery::Calm | Delivery::Warm | Delivery::Quiet => soft_ending(out),
        Delivery::Firm => ensure_ending(out, '.'),
    };
    out
}

fn wrap_aside(text: String) -> String {
    let trimmed = text.trim();
    if trimmed.starts_with('(') && trimmed.ends_with(')') {
        return trimmed.to_string();
    }
    format!("({trimmed})")
}

fn ensure_ending(mut text: String, mark: char) -> String {
    while text
        .chars()
        .last()
        .is_some_and(|ch| matches!(ch, '.' | '!' | '?' | '।' | ',' | ';' | ':'))
    {
        text.pop();
        while text.ends_with(char::is_whitespace) {
            text.pop();
        }
    }
    text.push(mark);
    text
}

fn soft_ending(text: String) -> String {
    match text.chars().last() {
        Some('?' | '!' | '.' | '।') => text,
        _ => ensure_ending(text, '.'),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::ScriptLanguage;

    #[test]
    fn silence_and_delivery_markers_split_the_script() {
        let beats = parse_cues("வணக்கம் [pause] [excited] வாருங்கள்");
        assert_eq!(
            beats,
            vec![
                ScriptBeat::Speak {
                    text: "வணக்கம்".into(),
                    delivery: Delivery::Normal,
                    shape: LineShape::Plain,
                },
                ScriptBeat::Silence {
                    millis: 400,
                    label: "pause",
                },
                ScriptBeat::Speak {
                    text: "வாருங்கள்".into(),
                    delivery: Delivery::Excited,
                    shape: LineShape::Plain,
                },
            ]
        );
    }

    #[test]
    fn markup_spans_carry_delivery_and_silence() {
        let beats = parse_cues(
            "வணக்கம்{|silence:pause|}{|delivery:excited|}வாருங்கள்{|/|}",
        );
        assert_eq!(
            beats,
            vec![
                ScriptBeat::Speak {
                    text: "வணக்கம்".into(),
                    delivery: Delivery::Normal,
                    shape: LineShape::Plain,
                },
                ScriptBeat::Silence {
                    millis: 400,
                    label: "pause",
                },
                ScriptBeat::Speak {
                    text: "வாருங்கள்".into(),
                    delivery: Delivery::Excited,
                    shape: LineShape::Plain,
                },
            ]
        );
    }

    #[test]
    fn markup_combined_delivery_and_shape() {
        let beats = parse_cues("{|delivery:calm;shape:question|}ready{|/|}");
        assert_eq!(
            beats,
            vec![ScriptBeat::Speak {
                text: "ready".into(),
                delivery: Delivery::Calm,
                shape: LineShape::Question,
            }]
        );
    }

    #[test]
    fn prepare_script_inserts_silence_items() {
        let prepared = prepare_script(
            "ஆம் [breath] இல்லை",
            ScriptLanguage::Ta,
            false,
            false,
        );
        assert!(prepared.speak_count >= 2);
        assert!(prepared
            .items
            .iter()
            .any(|item| matches!(item, RenderItem::Silence { millis: 550 })));
    }

    #[test]
    fn question_shape_adds_mark() {
        assert_eq!(
            apply_performance("நீங்கள் வருவீர்களா", Delivery::Normal, LineShape::Question),
            "நீங்கள் வருவீர்களா?"
        );
    }
    #[test]
    fn harness_score_reaches_model_instructions() {
        use crate::expression::{adapt_gemini, adapt_openai};
        use crate::db::ScriptLanguage;

        let draft = "Hello {|silence:pause|}{|delivery:excited;shape:question|}are you ready{|/|}";
        let prepared = prepare_script(draft, ScriptLanguage::Ta, false, false);
        assert!(prepared.speak_count >= 2, "expected split speak chunks");

        let mut saw_excited = false;
        for item in &prepared.items {
            match item {
                RenderItem::Silence { millis } => {
                    assert!(*millis == 400 || *millis == 250);
                }
                RenderItem::Speak { text, score } => {
                    if text.contains("ready") || score.delivery == "excited" {
                        saw_excited = true;
                        assert_eq!(score.delivery, "excited");
                        assert_eq!(score.shape, "question");
                        let openai = adapt_openai(score);
                        let gemini = adapt_gemini(score);
                        assert!(openai.contains("DELIVERY [excited]"), "{openai}");
                        assert!(openai.contains("SHAPE [question]"), "{openai}");
                        assert!(openai.contains("PROSODY CONSTRAINTS"), "{openai}");
                        assert!(gemini.contains("Speak the following text exactly:"), "{gemini}");
                        assert!(gemini.contains(text), "{gemini}");
                        assert!(!score.text.is_empty());
                        // Model must not receive markup braces
                        assert!(!score.text.contains("{|"));
                        assert!(!openai.contains("{|delivery"));
                    }
                }
            }
        }
        assert!(saw_excited, "excited marked span did not compile into a score");
    }

}
