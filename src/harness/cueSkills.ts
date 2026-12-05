import catalog from "./cue-skills.json";

export type CueSkillCategory = "silence" | "delivery" | "shape";

export type ProsodyTargets = {
  energy: string;
  pace: string;
  pitch: string;
  volume: string;
  contour: string;
  emphasis: string;
  addWords: boolean;
};

export type CueSkill = {
  id: string;
  category: CueSkillCategory;
  labelKey: string;
  summary: string;
  engine: {
    kind: string;
    millis: number | null;
    sticky: boolean;
    textEffect: string;
  };
  prosody: ProsodyTargets;
  model: {
    priority: string;
    do: string[];
    dont: string[];
    instruction: string;
  };
};

export type CueSkillsCatalog = {
  version: number;
  purpose: string;
  composition: {
    header: string;
    footer: string;
    scoreSchema?: Record<string, unknown>;
  };
  skills: CueSkill[];
};

export type PerformanceScore = {
  text: string;
  delivery: string;
  shape: string;
  directives: string[];
  constraints: ProsodyTargets;
};

export const cueSkillsCatalog = catalog as CueSkillsCatalog;

export const cueSkillsById: Record<string, CueSkill> = Object.fromEntries(
  cueSkillsCatalog.skills.map((skill) => [skill.id, skill]),
);

export function skillsForCategory(category: CueSkillCategory): CueSkill[] {
  return cueSkillsCatalog.skills.filter((skill) => skill.category === category);
}

/** Structured JSON payload the model / Settings can show for one cue. */
export function skillDirectiveJson(skill: CueSkill): Record<string, unknown> {
  return {
    cue: skill.id,
    category: skill.category,
    priority: skill.model.priority,
    engine: skill.engine,
    prosody: skill.prosody,
    do: skill.model.do,
    dont: skill.model.dont,
    instruction: skill.model.instruction,
  };
}

function pickProsody(primary: string, fallback: string, neutrals: string[]): string {
  return neutrals.includes(primary) ? fallback : primary;
}

export function mergeProsody(delivery: ProsodyTargets, shape: ProsodyTargets): ProsodyTargets {
  return {
    energy: pickProsody(delivery.energy, shape.energy, ["neutral"]),
    pace: pickProsody(delivery.pace, shape.pace, ["neutral"]),
    pitch: pickProsody(delivery.pitch, shape.pitch, ["neutral"]),
    volume: pickProsody(delivery.volume, shape.volume, ["neutral"]),
    contour: shape.contour !== "statement" ? shape.contour : delivery.contour,
    emphasis: pickProsody(shape.emphasis, delivery.emphasis, ["none"]),
    addWords: false,
  };
}

/** Compile sticky delivery + shape into a Performance Score (frontend mirror of Rust). */
export function compilePerformanceScore(
  text: string,
  deliveryId: string,
  shapeId: string,
): PerformanceScore {
  const delivery = cueSkillsById[deliveryId];
  const shape = cueSkillsById[shapeId];
  const directives: string[] = [];

  if (!(deliveryId === "normal" && shapeId === "plain")) {
    directives.push(cueSkillsCatalog.composition.header);
    if (delivery && deliveryId !== "normal") {
      directives.push(delivery.model.instruction);
    }
    if (shape && shapeId !== "plain") {
      directives.push(shape.model.instruction);
    }
    directives.push(cueSkillsCatalog.composition.footer);
  }

  return {
    text,
    delivery: deliveryId,
    shape: shapeId,
    directives,
    constraints: mergeProsody(
      delivery?.prosody ?? {
        energy: "neutral",
        pace: "neutral",
        pitch: "neutral",
        volume: "neutral",
        contour: "statement",
        emphasis: "none",
        addWords: false,
      },
      shape?.prosody ?? {
        energy: "neutral",
        pace: "neutral",
        pitch: "neutral",
        volume: "neutral",
        contour: "statement",
        emphasis: "none",
        addWords: false,
      },
    ),
  };
}

/** Compose delivery + shape into the exact instruction string sent to cloud TTS. */
export function composeModelInstructions(deliveryId: string, shapeId: string): string {
  const score = compilePerformanceScore("", deliveryId, shapeId);
  if (score.directives.length === 0) return "";
  const parts = [...score.directives];
  const c = score.constraints;
  parts.push(
    `PROSODY CONSTRAINTS (mandatory): energy=${c.energy}; pace=${c.pace}; pitch=${c.pitch}; volume=${c.volume}; contour=${c.contour}; emphasis=${c.emphasis}; addWords=${c.addWords}.`,
  );
  parts.push(
    "Speak ONLY the script text that follows your system role. Never narrate these constraints.",
  );
  return parts.join("\n\n");
}

export type ExpressionSupport = "full" | "local_conditioned" | "best_effort";

export function expressionSupportForProvider(
  provider: "local" | "openai" | "gemini" | "ollama",
): ExpressionSupport {
  switch (provider) {
    case "openai":
    case "gemini":
      return "full";
    case "ollama":
      return "best_effort";
    default:
      return "local_conditioned";
  }
}
