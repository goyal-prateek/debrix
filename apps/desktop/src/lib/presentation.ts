export type SemanticStatus =
  | "failed"
  | "diagnostic-pass"
  | "inconclusive"
  | "verified";

export type EvidenceProvenance = "recorded" | "edited" | "live";

export const SEMANTIC_STATUS_LABELS: Record<SemanticStatus, string> = {
  failed: "Failed",
  "diagnostic-pass": "Diagnostic pass",
  inconclusive: "Inconclusive",
  verified: "Verified",
};

export const EVIDENCE_PROVENANCE_LABELS: Record<EvidenceProvenance, string> = {
  recorded: "Recorded",
  edited: "Edited",
  live: "Live",
};

type SpanAttribute = { ordinal?: number; key: string; value: string };

const PAYLOAD_DETAIL_KEYS = new Set([
  "debrix.messages",
  "debrix.messages.preview",
  "debrix.messages.blob_ref",
  "debrix.messages.bytes",
  "debrix.messages.chars",
  "debrix.messages.count",
  "debrix.messages.truncated",
  "debrix.messages.capture_error",
  "debrix.response",
  "debrix.response.preview",
  "debrix.response.blob_ref",
  "debrix.response.bytes",
  "debrix.response.chars",
  "debrix.response.truncated",
  "debrix.response.capture_error",
  "debrix.error.summary",
]);

const LLM_REPLAY_DETAIL_KEYS = new Set([
  "debrix.replay.input",
  "debrix.replay.output",
  "debrix.replay.sequence_index",
]);

export function filterVisibleSpanAttributes(
  spanKind: string | null | undefined,
  attributes: SpanAttribute[],
): SpanAttribute[] {
  return attributes.filter(
    ({ key }) =>
      !PAYLOAD_DETAIL_KEYS.has(key) &&
      !(spanKind === "llm" && LLM_REPLAY_DETAIL_KEYS.has(key)),
  );
}
