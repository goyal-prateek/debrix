import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { FailureRegressionDetail, FixedProof } from "../lib/types";
import { FailureRegressions } from "./FailureRegressions";

const fixedProof: FixedProof = {
  id: "fixed_proof_01arz3ndektsv4rrffq69g5fav",
  failureId: "failure_01arz3ndektsv4rrffq69g5fav",
  attemptId: "verification_01arz3ndektsv4rrffq69g5fav",
  outcomeResultId: "outcome_result_01arz3ndektsv4rrffq69g5fav",
  failureVersion: 3,
  actor: { kind: "desktop_user", label: "Desktop user" },
  fixedAt: "2026-07-26T00:00:00.000Z",
};

const regression = {
  regression: {
    id: "regression_01arz3ndektsv4rrffq69g5fav",
    failureId: fixedProof.failureId,
    sourceAttemptId: fixedProof.attemptId,
    sourceOutcomeResultId: fixedProof.outcomeResultId,
    contractId: "outcome_contract_01arz3ndektsv4rrffq69g5fav",
    contractRevision: 2,
    actualChangeId: "actual_change_01arz3ndektsv4rrffq69g5fav",
    actualChangeRevision: 3,
    originalSnapshotId: "snapshot_original",
    originalSnapshotDigest: "a".repeat(64),
    verificationSnapshotId: "verification_snapshot_01arz3ndektsv4rrffq69g5fav",
    currentRecipeRevision: 1,
    status: "active",
    version: 1,
    createdAt: "2026-07-26T00:00:00.000Z",
    updatedAt: "2026-07-26T00:00:00.000Z",
    recipes: [
      {
        regressionId: "regression_01arz3ndektsv4rrffq69g5fav",
        revision: 1,
        name: "Destination list remains populated",
        instructions: "Invoke the project scenario and inspect the result.",
        entrypointRef: "tests/regression/destinations",
        executionOwner: "coding_agent",
        provenance: { source: "desktop" },
        actor: { kind: "desktop_user", label: "Desktop user" },
        createdAt: "2026-07-26T00:00:00.000Z",
      },
    ],
  },
  recurrenceState: "not_run",
  sourceFixedProof: fixedProof,
  sourceOutcomeResult: {
    id: fixedProof.outcomeResultId,
    failureId: fixedProof.failureId,
    attemptId: fixedProof.attemptId,
    contractId: "outcome_contract_01arz3ndektsv4rrffq69g5fav",
    contractRevision: 2,
    result: "passed",
    validatorKind: "human_verdict",
    validator: {},
    evidence: {},
    actor: { kind: "desktop_user", label: "Desktop user" },
    evaluatedAt: "2026-07-26T00:00:00.000Z",
  },
  history: [],
} as FailureRegressionDetail;

describe("FailureRegressions", () => {
  it("renders an auditable user-owned recipe without an execute command", () => {
    const html = renderToStaticMarkup(
      <FailureRegressions
        fixedProof={fixedProof}
        regressions={[regression]}
        activeVerification={false}
        onChanged={async () => undefined}
        onStarted={async () => undefined}
      />,
    );
    expect(html).toContain('aria-labelledby="regressions-heading"');
    expect(html).toContain("Destination list remains populated");
    expect(html).toContain("Source Fixed proof");
    expect(html).toContain("Project-owned instructions");
    expect(html).toContain("Start rerun");
    expect(html).toContain("Ready for its first user-owned rerun.");
    expect(html).not.toContain("npm ");
    expect(html).not.toContain("python ");
  });

  it("explains the generation gate before Fixed proof exists", () => {
    const html = renderToStaticMarkup(
      <FailureRegressions
        fixedProof={null}
        regressions={[]}
        activeVerification={false}
        onChanged={async () => undefined}
        onStarted={async () => undefined}
      />,
    );
    expect(html).toContain(
      "only after a current-compatible verification pass creates Fixed proof",
    );
    expect(html).not.toContain("Generate regression recipe");
  });

  it("prefills an optional recipe from the verified flow", () => {
    const html = renderToStaticMarkup(
      <FailureRegressions
        fixedProof={fixedProof}
        regressions={[]}
        activeVerification={false}
        defaults={{
          name: "duplicate_charge_auto_refund",
          instructions:
            "Run the support scenario and require auto_refund.",
          entrypointRef: "uv run debrix-real-demo run support",
        }}
        onChanged={async () => undefined}
        onStarted={async () => undefined}
      />,
    );
    expect(html).toContain('value="duplicate_charge_auto_refund"');
    expect(html).toContain(
      "Run the support scenario and require auto_refund.",
    );
    expect(html).toContain(
      'value="uv run debrix-real-demo run support"',
    );
  });
});
