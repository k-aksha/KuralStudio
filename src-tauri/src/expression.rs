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
    /// Local IndicF5: style ref + speed/cfg/gain + text reshape.
    LocalConditioned,
    /// Best-effort OpenAI-compatible instructions field.
    BestEffort,
}

impl ExpressionSupport {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::LocalConditioned => "local_conditioned",
            Self::BestEffort => "best_effort",
        }
    }

    pub fn for_provider(provider: TtsProvider) -> Self {
        match provider {
            TtsProvider::Openai | TtsProvider::Gemini => Self::Full,
            TtsProvider::Ollama => Self::BestEffort,
            TtsProvider::Local => Self::LocalConditioned,
        }
    }
}

/// Runtime plan for local IndicF5 (no instruction API).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalRuntimePlan {
    pub text: String,
    pub style_key: String,
    pub speed: f64,
    pub cfg_strength: f64,
    pub post_gain: f64,
}

impl LocalRuntimePlan {
    #[allow(dead_code)]
    pub fn is_default_knobs(&self) -> bool {
        (self.speed - 1.0).abs() < 0.001
            && (self.cfg_strength - 2.0).abs() < 0.001
            && (self.post_gain - 1.0).abs() < 0.001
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

fn skill_local_f64(id: &str, key: &str) -> Option<f64> {
    skill(id)?
        .pointer(&format!("/local/{key}"))
        .and_then(Value::as_f64)
}

fn skill_local_style_key(id: &str) -> Option<String> {
    skill(id)?
        .pointer("/local/preferredStyleKey")
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.max(min).min(max)
}

fn knobs_from_constraints(c: &ProsodyConstraints) -> (f64, f64, f64) {
    let mut speed: f64 = 1.0;
    let mut cfg: f64 = 2.0;
    let mut gain: f64 = 1.0;

    match c.pace.as_str() {
        "fast" => speed = 1.1,
        "slow" => speed = 0.9,
        _ => {}
    }
    match c.energy.as_str() {
        "high" => {
            cfg = 2.4;
            gain = 1.05;
        }
        "urgent" => {
            speed = speed.max(1.12);
            cfg = 2.6;
            gain = 1.08;
        }
        "low" => {
            cfg = 1.8;
            gain = 0.92;
        }
        _ => {}
    }
    match c.volume.as_str() {
        "firm" => gain = gain.max(1.06),
        "soft" => gain = gain.min(0.9),
        "intimate" => gain = gain.min(0.82),
        _ => {}
    }
    match c.pitch.as_str() {
        "bright" => cfg += 0.15,
        "low" => cfg += 0.1,
        "narrow" => cfg -= 0.1,
        _ => {}
    }

    (
        clamp(speed, 0.75, 1.35),
        clamp(cfg, 1.2, 4.0),
        clamp(gain, 0.6, 1.25),
    )
}

/// Local IndicF5 adapter: style key + inference/post knobs from the score.
pub fn adapt_local(score: &PerformanceScore) -> LocalRuntimePlan {
    let style_key = skill_local_style_key(&score.delivery)
        .unwrap_or_else(|| score.delivery.clone());

    let (fallback_speed, fallback_cfg, fallback_gain) =
        knobs_from_constraints(&score.constraints);

    let speed = skill_local_f64(&score.delivery, "speed").unwrap_or(fallback_speed);
    let cfg_strength =
        skill_local_f64(&score.delivery, "cfgStrength").unwrap_or(fallback_cfg);
    let post_gain =
        skill_local_f64(&score.delivery, "postGain").unwrap_or(fallback_gain);

    LocalRuntimePlan {
        text: score.text.clone(),
        style_key,
        speed: clamp(speed, 0.75, 1.35),
        cfg_strength: clamp(cfg_strength, 1.2, 4.0),
        post_gain: clamp(post_gain, 0.6, 1.25),
    }
}

/// Resolve same-speaker style ref for a plan; fall back to the profile default.
pub fn resolve_style_ref<'a>(
    plan: &LocalRuntimePlan,
    default_audio: &'a str,
    default_ref_text: &'a str,
    style_refs: &'a std::collections::BTreeMap<String, crate::db::StyleRef>,
) -> (&'a str, &'a str) {
    if plan.style_key == "normal" {
        return (default_audio, default_ref_text);
    }
    if let Some(style) = style_refs.get(&plan.style_key) {
        if !style.audio_path.is_empty() {
            return (&style.audio_path, &style.ref_text);
        }
    }
    (default_audio, default_ref_text)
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
            "local_conditioned"
        );
        assert_eq!(
            ExpressionSupport::for_provider(TtsProvider::Ollama).as_str(),
            "best_effort"
        );
    }

    #[test]
    fn adapt_local_maps_excited_knobs() {
        let score = compile_score("வணக்கம்", Delivery::Excited, LineShape::Plain);
        let plan = adapt_local(&score);
        assert_eq!(plan.style_key, "excited");
        assert!(plan.speed > 1.0, "speed={}", plan.speed);
        assert!(plan.cfg_strength > 2.0, "cfg={}", plan.cfg_strength);
        assert!(plan.post_gain >= 1.0, "gain={}", plan.post_gain);
    }

    #[test]
    fn adapt_local_calm_slows_and_softens() {
        let score = compile_score("வணக்கம்", Delivery::Calm, LineShape::Plain);
        let plan = adapt_local(&score);
        assert_eq!(plan.style_key, "calm");
        assert!(plan.speed < 1.0, "speed={}", plan.speed);
        assert!(plan.post_gain < 1.0, "gain={}", plan.post_gain);
    }

    #[test]
    fn resolve_style_ref_falls_back_and_picks() {
        use crate::db::StyleRef;
        use std::collections::BTreeMap;

        let score = compile_score("hi", Delivery::Excited, LineShape::Plain);
        let plan = adapt_local(&score);
        let empty = BTreeMap::new();
        let (path, text) = resolve_style_ref(&plan, "/default.wav", "default", &empty);
        assert_eq!(path, "/default.wav");
        assert_eq!(text, "default");

        let mut refs = BTreeMap::new();
        refs.insert(
            "excited".into(),
            StyleRef {
                audio_path: "/excited.wav".into(),
                ref_text: "excited take".into(),
                duration_sec: 6.0,
            },
        );
        let (path, text) = resolve_style_ref(&plan, "/default.wav", "default", &refs);
        assert_eq!(path, "/excited.wav");
        assert_eq!(text, "excited take");
    }
}
