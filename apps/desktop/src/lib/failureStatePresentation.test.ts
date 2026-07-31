import { describe, expect, it } from "vitest";
import {
  evidenceStatePresentation,
  experimentStatePresentation,
  investigationStatePresentation,
  regressionStatePresentation,
  validatorStatePresentation,
  verificationStatePresentation,
  type VisibleStatePresentation,
} from "./failureStatePresentation";

function assertComplete(state: VisibleStatePresentation) {
  expect(state.code).toMatch(/^[A-Z0-9_]+$/);
  expect(state.label.length).toBeGreaterThan(3);
  expect(state.explanation.length).toBeGreaterThan(12);
  expect(state.nextAction.length).toBeGreaterThan(8);
  expect(typeof state.terminal).toBe("boolean");
  expect(typeof state.retryable).toBe("boolean");
  expect(typeof state.blocksFixedProof).toBe("boolean");
}

describe("canonical visible Failure states", () => {
  it("gives every evidence and investigation state explicit copy and action", () => {
    for (const state of ["complete", "partial", "corrupt", "unavailable"] as const) {
      assertComplete(evidenceStatePresentation(state));
    }
    for (const state of ["investigating", "paused", "dismissed", "fixed"] as const) {
      assertComplete(investigationStatePresentation(state));
    }
  });

  it("keeps diagnostic pass, Fixed proof, and recurrence textually distinct", () => {
    const diagnostic = experimentStatePresentation("completed");
    const fixed = investigationStatePresentation("fixed");
    const recurrence = regressionStatePresentation("recurrence_detected");

    expect(diagnostic.label).toContain("Diagnostic");
    expect(diagnostic.explanation).toContain("not Fixed proof");
    expect(fixed.label).toContain("Fixed");
    expect(fixed.explanation).toContain("no-override");
    expect(recurrence.label).toContain("Recurrence");
    expect(new Set([diagnostic.code, fixed.code, recurrence.code]).size).toBe(3);
  });

  it("never aliases inconclusive, failed, control-failed, or stale verification", () => {
    const states = [
      verificationStatePresentation("inconclusive"),
      verificationStatePresentation("failed"),
      verificationStatePresentation("control_failed"),
      verificationStatePresentation("stale"),
    ];
    expect(new Set(states.map((state) => state.code)).size).toBe(4);
    expect(new Set(states.map((state) => state.label)).size).toBe(4);
    for (const state of states) {
      assertComplete(state);
      expect(state.blocksFixedProof).toBe(true);
    }
  });

  it("covers every experiment, validator, verification, and regression state", () => {
    for (const state of [
      "ready",
      "draft",
      "armed",
      "replaying",
      "paused",
      "running_live",
      "completed",
      "cancelled",
      "failed",
      "control_failed",
      "promoted",
      "discarded",
    ] as const) {
      assertComplete(experimentStatePresentation(state));
    }
    for (const state of ["passed", "failed", "inconclusive", "unavailable"] as const) {
      assertComplete(validatorStatePresentation(state));
    }
    for (const state of [
      "ready",
      "armed",
      "bound",
      "awaiting_result",
      "passed",
      "failed",
      "inconclusive",
      "cancelled",
      "control_failed",
      "stale",
    ] as const) {
      assertComplete(verificationStatePresentation(state));
    }
    for (const state of [
      "not_run",
      "armed",
      "bound",
      "awaiting_result",
      "passed",
      "inconclusive",
      "cancelled",
      "control_failed",
      "recurrence_detected",
      "failed_historical",
      "archived",
    ] as const) {
      assertComplete(regressionStatePresentation(state));
    }
  });
});
