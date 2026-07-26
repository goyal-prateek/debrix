type JsonObject = { [key: string]: unknown };

export type PayloadPresentation = {
  text: string;
  beautifiable: boolean;
};

const LABELED_JSON = /^([A-Z][A-Z0-9_]*)=(\s*[\[{][\s\S]*[\]}]\s*)$/;
const FENCED_JSON = /^```(?:json)?\s*([\s\S]*?)\s*```$/i;
const MAX_NESTED_JSON_DEPTH = 8;

function parseObjectOrArray(text: string): JsonObject | unknown[] | null {
  const trimmed = text.trim();
  const fenced = FENCED_JSON.exec(trimmed);
  const candidate = fenced ? fenced[1].trim() : trimmed;
  if (!(
    (candidate.startsWith("{") && candidate.endsWith("}")) ||
    (candidate.startsWith("[") && candidate.endsWith("]"))
  )) {
    return null;
  }
  try {
    const parsed: unknown = JSON.parse(candidate);
    return parsed !== null && typeof parsed === "object"
      ? (parsed as JsonObject | unknown[])
      : null;
  } catch {
    return null;
  }
}

function decodeNestedJson(
  value: unknown,
  depth: number,
): { value: unknown; changed: boolean } {
  if (depth >= MAX_NESTED_JSON_DEPTH) return { value, changed: false };

  if (typeof value === "string") {
    const labeled = LABELED_JSON.exec(value.trim());
    if (labeled) {
      const parsed = parseObjectOrArray(labeled[2]);
      if (parsed !== null) {
        const nested = decodeNestedJson(parsed, depth + 1);
        return {
          value: { [labeled[1]]: nested.value },
          changed: true,
        };
      }
    }
    const parsed = parseObjectOrArray(value);
    if (parsed !== null) {
      const nested = decodeNestedJson(parsed, depth + 1);
      return { value: nested.value, changed: true };
    }
    return { value, changed: false };
  }

  if (Array.isArray(value)) {
    let changed = false;
    const decoded = value.map((item) => {
      const nested = decodeNestedJson(item, depth + 1);
      changed ||= nested.changed;
      return nested.value;
    });
    return { value: decoded, changed };
  }

  if (value !== null && typeof value === "object") {
    let changed = false;
    const decoded: JsonObject = {};
    for (const [key, item] of Object.entries(value)) {
      const nested = decodeNestedJson(item, depth + 1);
      changed ||= nested.changed;
      decoded[key] = nested.value;
    }
    return { value: decoded, changed };
  }

  return { value, changed: false };
}

export function presentPayload(
  text: string,
  beautify: boolean,
): PayloadPresentation {
  const parsed = parseObjectOrArray(text);
  if (parsed === null) return { text, beautifiable: false };

  const decoded = decodeNestedJson(parsed, 0);
  return {
    text: JSON.stringify(decoded.value, null, beautify ? 2 : undefined),
    beautifiable: true,
  };
}
