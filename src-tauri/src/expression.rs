//! Voice expression harness: compile cue skills into a Performance Score,
//! then adapt that score per TTS provider.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db::TtsProvider;
use crate::harness::{Delivery, LineShape};

const CUE_SKILLS_JSON: &str = include_str!("../../src/harness/cue-skills.json");

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProsodyConstraints {
    pub energy: String,
    pub pace: String,
    pub pitch: String,
    pub volume: String,
    pub contour: String,
    pub emphasis: String,
    pub add_words: bool,
}

impl Default for ProsodyConstraints {
    fn default() -> Self {
        Self {
            energy: "neutral".into(),
            pace: "neutral".into(),
            pitch: "neutral".into(),
            volume: "neutral".into(),
            contour: "statement".into(),
            emphasis: "none".into(),
            add_words: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PerformanceScore {
    pub text: String,
    pub delivery: String,
    pub shape: String,
    pub directives: Vec<String>,
    pub constraints: ProsodyConstraints,
}

impl PerformanceScore {
    pub fn is_neutral(&self) -> bool {
        self.delivery == "normal" && self.shape == "plain"
    }

    /// Imperative instruction block for instruction-capable TTS APIs.
    pub fn instructions(&self) -> String {
        if self.is_neutral() || self.directives.is_empty() {
            return String::new();
        }
        let mut parts = self.directives.clone();
        parts.push(format!(
            "PROSODY CONSTRAINTS (mandatory): energy={}; pace={}; pitch={}; volume={}; contour={}; emphasis={}; addWords={}.",
            self.constraints.energy,
            self.constraints.pace,
            self.constraints.pitch,
            self.constraints.volume,
            self.constraints.contour,
            self.constraints.emphasis,
            self.constraints.add_words
        ));
        parts.push(
            "Speak ONLY the script text that follows your system role. Never narrate these constraints."
                .into(),
        );
        parts.join("\n\n")
    }

    pub fn to_json_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpressionSupport {
    /// Full performance score → model instructions / prompt.
    Full,
    /// Silence stitch + text reshape only; model style ignored.
    LocalReshape,
    /// Best-effort OpenAI-compatible instructions field.
    BestEffort,
}

impl ExpressionSupport {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::LocalReshape => "local_reshape",
            Self::BestEffort => "best_effort",
        }
    }

    pub fn for_provider(provider: TtsProvider) -> Self {
        match provider {
            TtsProvider::Openai | TtsProvider::Gemini => Self::Full,
            TtsProvider::Ollama => Self::BestEffort,
            TtsProvider::Local => Self::LocalReshape,
        }
    }
}

fn catalog() -> &'static Value {
    static CELL: OnceLock<Value> = OnceLock::new();
    CELL.get_or_init(|| {
        serde_json::from_str(CUE_SKILLS_JSON).expect("cue-skills.json must be valid JSON")
    })
}

fn skill(id: &str) -> Option<&'static Value> {
    catalog()
        .get("skills")?
        .as_array()?
        .iter()
        .find(|item| item.get("id").and_then(Value::as_str) == Some(id))
}

fn skill_instruction(id: &str) -> Option<String> {
    skill(id)?
        .pointer("/model/instruction")
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn skill_prosody(id: &str) -> ProsodyConstraints {
    let Some(node) = skill(id).and_then(|item| item.get("prosody")) else {
        return ProsodyConstraints::default();
    };
    ProsodyConstraints {
        energy: node
            .get("energy")
            .and_then(Value::as_str)
            .unwrap_or("neutral")
            .into(),
        pace: node
            .get("pace")
            .and_then(Value::as_str)
            .unwrap_or("neutral")
            .into(),
        pitch: node
            .get("pitch")
            .and_then(Value::as_str)
            .unwrap_or("neutral")
            .into(),
        volume: node
            .get("volume")
            .and_then(Value::as_str)
            .unwrap_or("neutral")
            .into(),
        contour: node
            .get("contour")
            .and_then(Value::as_str)
            .unwrap_or("statement")
            .into(),
        emphasis: node
            .get("emphasis")
            .and_then(Value::as_str)
            .unwrap_or("none")
            .into(),
        add_words: node
            .get("addWords")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

fn merge_prosody(delivery: &ProsodyConstraints, shape: &ProsodyConstraints) -> ProsodyConstraints {
    fn pick<'a>(a: &'a str, b: &'a str) -> &'a str {
        if a != "neutral" && a != "none" && a != "statement" {
            a
        } else {
            b
        }
    }
    ProsodyConstraints {
        energy: pick(&delivery.energy, &shape.energy).into(),
        pace: pick(&delivery.pace, &shape.pace).into(),
        pitch: pick(&delivery.pitch, &shape.pitch).into(),
        volume: pick(&delivery.volume, &shape.volume).into(),
        // Shape owns contour.
        contour: if shape.contour != "statement" {
            shape.contour.clone()
        } else {
            delivery.contour.clone()
        },
        emphasis: pick(&shape.emphasis, &delivery.emphasis).into(),
        add_words: false,
    }
}

pub fn delivery_id(delivery: Delivery) -> &'static str {
    match delivery {
        Delivery::Normal => "normal",
        Delivery::Excited => "excited",
        Delivery::Calm => "calm",
        Delivery::Firm => "firm",
        Delivery::Warm => "warm",
        Delivery::Quiet => "quiet",
        Delivery::Urgent => "urgent",
    }
}

pub fn shape_id(shape: LineShape) -> &'static str {
    match shape {
        LineShape::Plain => "plain",
        LineShape::Question => "question",
        LineShape::Stress => "stress",
        LineShape::Aside => "aside",
    }
}

/// Compile sticky delivery + shape + spoken text into a Performance Score.
pub fn compile_score(text: &str, delivery: Delivery, shape: LineShape) -> PerformanceScore {
    let delivery_key = delivery_id(delivery);
    let shape_key = shape_id(shape);
    let mut directives = Vec::new();

    if !(delivery_key == "normal" && shape_key == "plain") {
        if let Some(header) = catalog()
            .pointer("/composition/header")
            .and_then(Value::as_str)
        {
            directives.push(header.to_string());
        }
        if delivery_key != "normal" {
            if let Some(line) = skill_instruction(delivery_key) {
                directives.push(line);
            }
        }
        if shape_key != "plain" {
            if let Some(line) = skill_instruction(shape_key) {
                directives.push(line);
            }
        }
        if let Some(footer) = catalog()
            .pointer("/composition/footer")
            .and_then(Value::as_str)
        {
            directives.push(footer.to_string());
        }
    }

    let constraints = merge_prosody(
        &skill_prosody(delivery_key),
        &skill_prosody(shape_key),
    );

    PerformanceScore {
        text: text.to_string(),
        delivery: delivery_key.into(),
        shape: shape_key.into(),
        directives,
        constraints,
    }
}

/// OpenAI / instruction-field adapter.
pub fn adapt_openai(score: &PerformanceScore) -> String {
    score.instructions()
}

/// Gemini prompt adapter: directives first, then exact text.
pub fn adapt_gemini(score: &PerformanceScore) -> String {
    let instructions = score.instructions();
    if instructions.is_empty() {
        return score.text.clone();
    }
    format!(
        "{instructions}\n\nPERFORMANCE SCORE (JSON — obey, do not read aloud):\n{}\n\nSpeak the following text exactly:\n{}",
        serde_json::to_string_pretty(&score.to_json_value()).unwrap_or_else(|_| "{}".into()),
        score.text
    )
}

/// Ollama / OpenAI-compatible best-effort instructions.
pub fn adapt_ollama(score: &PerformanceScore) -> String {
    score.instructions()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::{Delivery, LineShape};

    #[test]
    fn neutral_score_has_empty_instructions() {
        let score = compile_score("hello", Delivery::Normal, LineShape::Plain);
        assert!(score.is_neutral());
        assert!(score.instructions().is_empty());
    }

    #[test]
    fn excited_question_compiles_full_score() {
        let score = compile_score("நீங்கள் வருவீர்களா?", Delivery::Excited, LineShape::Question);
        assert_eq!(score.delivery, "excited");
        assert_eq!(score.shape, "question");
        assert!(!score.directives.is_empty());
        let instructions = score.instructions();
        assert!(instructions.contains("DELIVERY [excited]"));
        assert!(instructions.contains("SHAPE [question]"));
        assert!(instructions.contains("PROSODY CONSTRAINTS"));
        assert_eq!(score.constraints.contour, "rising_terminal");
        assert_eq!(score.constraints.energy, "high");
        assert!(!score.constraints.add_words);
    }

    #[test]
    fn gemini_adapter_embeds_score_and_text() {
        let score = compile_score("Come in", Delivery::Warm, LineShape::Plain);
        let prompt = adapt_gemini(&score);
        assert!(prompt.contains("Speak the following text exactly:"));
        assert!(prompt.contains("Come in"));
        assert!(prompt.contains("\"delivery\": \"warm\""));
    }

    #[test]
    fn provider_expression_support_levels() {
        assert_eq!(
            ExpressionSupport::for_provider(TtsProvider::Openai).as_str(),
            "full"
        );
        assert_eq!(
            ExpressionSupport::for_provider(TtsProvider::Local).as_str(),
            "local_reshape"
        );
        assert_eq!(
            ExpressionSupport::for_provider(TtsProvider::Ollama).as_str(),
            "best_effort"
        );
    }
}
