import { describe, expect, it } from "vitest";
import {
  EVIDENCE_PROVENANCE_LABELS,
  filterVisibleSpanAttributes,
  SEMANTIC_STATUS_LABELS,
} from "./presentation";

describe("forensic presentation language", () => {
  it("keeps result meaning explicit instead of relying on color", () => {
    expect(Object.values(SEMANTIC_STATUS_LABELS)).toEqual([
      "Failed",
      "Diagnostic pass",
      "Inconclusive",
      "Verified",
    ]);
  });

  it("keeps evidence provenance explicit", () => {
    expect(Object.values(EVIDENCE_PROVENANCE_LABELS)).toEqual([
      "Recorded",
      "Edited",
      "Live",
    ]);
  });

  it("hides duplicate payload and replay metadata from LLM details", () => {
    const attributes = [
      { key: "debrix.messages.preview", value: "request" },
      { key: "debrix.response.preview", value: "response" },
      { key: "debrix.replay.input", value: "replay request" },
      { key: "debrix.replay.output", value: "replay response" },
      { key: "debrix.replay.sequence_index", value: "0" },
      { key: "gen_ai.request.model", value: "test-model" },
    ];

    expect(filterVisibleSpanAttributes("llm", attributes)).toEqual([
      { key: "gen_ai.request.model", value: "test-model" },
    ]);
  });

  it("keeps replay arguments and results visible for tool details", () => {
    const attributes = [
      { key: "debrix.replay.input", value: '{"topic":"debrix"}' },
      { key: "debrix.replay.output", value: '"result"' },
      { key: "debrix.replay.sequence_index", value: "0" },
    ];

    expect(filterVisibleSpanAttributes("tool", attributes)).toEqual(attributes);
  });
});
