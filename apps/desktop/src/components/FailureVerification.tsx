import { invoke } from "@tauri-apps/api/core";
import { Check, Copy, RefreshCw, ShieldCheck } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  compatibilityCopy,
  composeVerificationCommand,
  isActiveVerification,
  isCurrentVerificationLaunch,
  parseJsonScalarInput,
  selectLatestVerificationAttempt,
  selectAttemptOutcomeContract,
  verificationStartActionLabel,
  verificationStatusCopy,
} from "../lib/failureVerification";
import { buildFailureNarrative } from "../lib/failureNarrative";
import {
  compatibilityStatePresentation,
  verificationStatePresentation,
} from "../lib/failureStatePresentation";
import {
  coerceFailureServiceError,
  presentFailureError,
  presentUnknownFailureError,
} from "../lib/failureUi";
import { scrollWithinPane } from "../lib/paneScroll";
import { captureProductEvent } from "../lib/productAnalytics";
import type {
  ActualChangeType,
  BranchControlView,
  ExternalExecutionOwner,
  FailureDetail,
  FailureRegressionDetail,
  FailureVerificationSetup,
  FixedProof,
  OutcomeContractType,
  OutcomeResultValue,
  RegressionLaunch,
  VerificationAttempt,
  VerificationCompletion,
  VerificationLaunch,
  VerificationSnapshot,
} from "../lib/types";
import { Badge } from "./ui/Badge";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";
import { FailureRegressions } from "./FailureRegressions";
import { FailureStateSummary } from "./FailureStateSummary";
import { FailureNarrative } from "./FailureNarrative";
import {
  ActualChangeDialog,
  type ActualChangeDraft,
} from "./ActualChangeDialog";

type Action =
  | "idle"
  | "loading"
  | "saving_contract"
  | "saving_change"
  | "arming"
  | "refreshing"
  | "cancelling"
  | "submitting"
  | "evaluating"
  | "reopening";

type Props = {
  detail: FailureDetail;
  onReload: () => Promise<FailureDetail>;
  onOpenBranches: () => void;
};

const inputClass =
  "h-9 w-full rounded border border-border-strong bg-control px-3 text-sm text-fg outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring";
const textareaClass =
  "min-h-24 w-full resize-y rounded border border-border-strong bg-control px-3 py-2 text-sm text-fg outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring";

class LocalValidationError extends Error {}

function safeMessage(value: unknown): string {
  if (value instanceof LocalValidationError) return value.message;
  const structured = coerceFailureServiceError(value);
  return structured
    ? presentFailureError(structured).message
    : presentUnknownFailureError().message;
}

function currentContract(setup: FailureVerificationSetup | null) {
  const contract = setup?.outcomeContract;
  return (
    contract?.revisions.find(
      (revision) => revision.revision === contract.currentRevision,
    ) ?? null
  );
}

function currentChange(setup: FailureVerificationSetup | null) {
  const change = setup?.actualChange;
  return (
    change?.revisions.find(
      (revision) => revision.revision === change.currentRevision,
    ) ?? null
  );
}

function formatDate(value: string | null): string {
  if (!value) return "Not recorded";
  const date = new Date(value);
  return Number.isNaN(date.valueOf()) ? value : date.toLocaleString();
}

function label(value: string): string {
  return value
    .replace(/_/g, " ")
    .replace(/^./, (letter) => letter.toUpperCase());
}

function recordValue(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

function displayEvidenceValue(value: unknown): string {
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") {
    return String(value);
  }
  return "Not recorded";
}

function sameJson(left: unknown, right: unknown): boolean {
  return JSON.stringify(left) === JSON.stringify(right);
}

function predicateBehavior(
  attribute: string,
  operator: string,
  expected: unknown,
): string {
  const suffix =
    expected === undefined ? "" : ` ${JSON.stringify(expected)}`;
  return `${attribute.trim()} ${operator}${suffix}`;
}

function regressionName(title: string): string {
  const value = title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "");
  return `${value || "failure"}_regression`;
}

export function FailureVerification({
  detail,
  onReload,
  onOpenBranches,
}: Props) {
  const failure = detail.failure;
  const [setup, setSetup] = useState<FailureVerificationSetup | null>(null);
  const [attempts, setAttempts] = useState<VerificationAttempt[]>([]);
  const [snapshot, setSnapshot] = useState<VerificationSnapshot | null>(null);
  const [completion, setCompletion] = useState<VerificationCompletion | null>(
    null,
  );
  const [fixedProof, setFixedProof] = useState<FixedProof | null>(null);
  const [regressions, setRegressions] = useState<FailureRegressionDetail[]>([]);
  const [launch, setLaunch] = useState<VerificationLaunch | null>(null);
  const [action, setAction] = useState<Action>("loading");
  const [verificationLoaded, setVerificationLoaded] = useState(false);
  const [verificationError, setVerificationError] = useState<string | null>(
    null,
  );
  const [branchView, setBranchView] = useState<BranchControlView | null>(null);
  const [branchLoading, setBranchLoading] = useState(true);
  const [branchError, setBranchError] = useState<string | null>(null);
  const [message, setMessage] = useState("");
  const [messageTone, setMessageTone] = useState<"status" | "error">("status");
  const [existingCommand, setExistingCommand] = useState("");
  const [copied, setCopied] = useState(false);
  const [changeDialogOpen, setChangeDialogOpen] = useState(false);
  const copyFeedbackTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const autoEvaluatedAttempts = useRef(new Set<string>());

  const [intendedBehavior, setIntendedBehavior] = useState("");
  const [contractType, setContractType] =
    useState<OutcomeContractType>("trace_predicate");
  const [instructions, setInstructions] = useState("");
  const [testRef, setTestRef] = useState("");
  const [traceAttribute, setTraceAttribute] = useState("");
  const [traceOperator, setTraceOperator] = useState("exists");
  const [traceExpected, setTraceExpected] = useState("");
  const [stateRef, setStateRef] = useState("");
  const [stateExpression, setStateExpression] = useState("");
  const [judgeModel, setJudgeModel] = useState("");
  const [judgeRubric, setJudgeRubric] = useState("");
  const [judgeThreshold, setJudgeThreshold] = useState("0.8");
  const [judgeSamples, setJudgeSamples] = useState("3");
  const [changeType, setChangeType] = useState<ActualChangeType>("source");
  const [changeSummary, setChangeSummary] = useState("");
  const [changeReference, setChangeReference] = useState("");
  const [changeDetails, setChangeDetails] = useState("");
  const [changeRevision, setChangeRevision] = useState("");
  const [changeDigest, setChangeDigest] = useState("");
  const [verdict, setVerdict] = useState<OutcomeResultValue | null>(null);
  const [notes, setNotes] = useState("");
  const [resultSummary, setResultSummary] = useState("");
  const [assertionRef, setAssertionRef] = useState("");
  const [exitCode, setExitCode] = useState("");
  const [executionOwner, setExecutionOwner] =
    useState<ExternalExecutionOwner>("coding_agent");
  const [producer, setProducer] = useState("");
  const [runId, setRunId] = useState("");
  const [artifactRef, setArtifactRef] = useState("");
  const [observedAt, setObservedAt] = useState("");
  const [scores, setScores] = useState("");
  const [inconclusiveReason, setInconclusiveReason] = useState("");

  const latestAttempt = useMemo(
    () => selectLatestVerificationAttempt(attempts),
    [attempts],
  );
  const contractRevision = currentContract(setup);
  const resultContractRevision =
    selectAttemptOutcomeContract(setup, latestAttempt) ?? contractRevision;
  const actualChangeRevision = currentChange(setup);
  const busy = action !== "idle" || !verificationLoaded;
  const fixed = failure.status === "fixed";
  const activeLaunch = isCurrentVerificationLaunch(launch, latestAttempt)
    ? launch
    : null;
  const proofValidator = completion?.outcomeResult.validator ?? {};
  const proofEvidence = completion?.outcomeResult.evidence ?? {};
  const proofProvenance = recordValue(proofEvidence.provenance);

  const resetForms = useCallback((next: FailureVerificationSetup) => {
    const contract = currentContract(next);
    setContractType(contract?.contractType ?? "trace_predicate");
    setIntendedBehavior(contract?.intendedBehavior ?? "");
    setInstructions(
      contract?.contractType === "human_verdict" ||
        contract?.contractType === "deterministic_test" ||
        contract?.contractType === "state_predicate"
        ? (contract.definition.instructions ?? "")
        : "",
    );
    setTestRef(
      contract?.contractType === "deterministic_test"
        ? contract.definition.testRef
        : "",
    );
    setTraceAttribute(
      contract?.contractType === "trace_predicate"
        ? contract.definition.selector.attribute
        : "",
    );
    setTraceOperator(
      contract?.contractType === "trace_predicate"
        ? contract.definition.operator
        : "exists",
    );
    setTraceExpected(
      contract?.contractType === "trace_predicate" &&
        contract.definition.expected !== undefined
        ? JSON.stringify(contract.definition.expected)
        : "",
    );
    setStateRef(
      contract?.contractType === "state_predicate"
        ? contract.definition.stateRef
        : "",
    );
    setStateExpression(
      contract?.contractType === "state_predicate"
        ? contract.definition.expression
        : "",
    );
    setJudgeModel(
      contract?.contractType === "probabilistic_judge"
        ? contract.definition.model
        : "",
    );
    setJudgeRubric(
      contract?.contractType === "probabilistic_judge"
        ? contract.definition.rubric
        : "",
    );
    setJudgeThreshold(
      contract?.contractType === "probabilistic_judge"
        ? String(contract.definition.threshold)
        : "0.8",
    );
    setJudgeSamples(
      contract?.contractType === "probabilistic_judge"
        ? String(contract.definition.samples)
        : "3",
    );
    const change = currentChange(next);
    setChangeType(change?.changeType ?? "source");
    setChangeSummary(change?.summary ?? "");
    setChangeReference(change?.reference ?? "");
    setChangeDetails(change?.details ?? "");
    setChangeRevision(change?.revisionRef ?? "");
    setChangeDigest(change?.digestSha256 ?? "");
  }, []);

  const readData = useCallback(
    async (reset: boolean, quiet = false) => {
      if (!quiet) {
        setAction("loading");
        setVerificationLoaded(false);
        setVerificationError(null);
      }
      try {
        const [nextSetup, nextAttempts, nextProof, nextRegressions] =
          await Promise.all([
            invoke<FailureVerificationSetup>("get_failure_verification_setup", {
              failureId: failure.id,
            }),
            invoke<VerificationAttempt[]>(
              "list_failure_verification_attempts",
              {
                failureId: failure.id,
              },
            ),
            invoke<FixedProof | null>("get_failure_fixed_proof", {
              failureId: failure.id,
            }),
            invoke<FailureRegressionDetail[]>("list_failure_regressions", {
              failureId: failure.id,
            }),
          ]);
        const latest = selectLatestVerificationAttempt(nextAttempts);
        const [nextSnapshot, nextCompletion] = await Promise.all([
          latest?.boundTraceId
            ? invoke<VerificationSnapshot | null>(
                "get_failure_verification_snapshot",
                { attemptId: latest.id },
              )
            : Promise.resolve(null),
          latest &&
          (latest.status === "passed" ||
            latest.status === "failed" ||
            latest.status === "inconclusive")
            ? invoke<VerificationCompletion | null>(
                "get_failure_verification_completion",
                { attemptId: latest.id },
              )
            : Promise.resolve(null),
        ]);
        setSetup(nextSetup);
        setAttempts(nextAttempts);
        setFixedProof(nextProof);
        setRegressions(nextRegressions);
        setSnapshot(nextSnapshot);
        setCompletion(nextCompletion);
        setVerificationLoaded(true);
        setVerificationError(null);
        if (reset) resetForms(nextSetup);
        if (!quiet) {
          setMessage("");
          setMessageTone("status");
        }
      } catch (value) {
        if (!quiet) {
          const nextMessage = safeMessage(value);
          setVerificationError(nextMessage);
          setMessage(nextMessage);
          setMessageTone("error");
        }
      } finally {
        if (!quiet) setAction("idle");
      }
    },
    [failure.id, resetForms],
  );

  const readBranches = useCallback(async () => {
    setBranchLoading(true);
    setBranchError(null);
    try {
      const next = await invoke<BranchControlView>("get_branch_control_view", {
        failureId: failure.id,
      });
      setBranchView(next);
    } catch (value) {
      setBranchView(null);
      setBranchError(safeMessage(value));
    } finally {
      setBranchLoading(false);
    }
  }, [failure.id]);

  useEffect(() => {
    setSetup(null);
    setAttempts([]);
    setSnapshot(null);
    setCompletion(null);
    setFixedProof(null);
    setRegressions([]);
    setVerificationLoaded(false);
    setVerificationError(null);
    setBranchView(null);
    setBranchError(null);
    setLaunch(null);
    setExistingCommand("");
    setCopied(false);
    setVerdict(null);
    setNotes("");
    void readData(true);
    void readBranches();
  }, [failure.id, readBranches, readData]);

  useEffect(
    () => () => {
      if (copyFeedbackTimer.current) {
        clearTimeout(copyFeedbackTimer.current);
      }
    },
    [],
  );

  useEffect(() => {
    if (!launch || isCurrentVerificationLaunch(launch, latestAttempt)) return;
    setLaunch(null);
    setCopied(false);
  }, [launch, latestAttempt]);

  useEffect(() => {
    if (
      !latestAttempt ||
      (latestAttempt.status !== "armed" && latestAttempt.status !== "bound")
    ) {
      return;
    }
    const timer = setInterval(() => {
      void invoke<number>("refresh_failure_verification_evidence")
        .catch(() => undefined)
        .then(() => readData(false, true));
    }, 2_000);
    return () => clearInterval(timer);
  }, [latestAttempt?.id, latestAttempt?.status, readData]);

  const run = async (
    nextAction: Action,
    operation: () => Promise<void>,
  ): Promise<boolean> => {
    setAction(nextAction);
    setMessage("");
    setMessageTone("status");
    try {
      await operation();
      return true;
    } catch (value) {
      setMessage(safeMessage(value));
      setMessageTone("error");
      return false;
    } finally {
      setAction("idle");
    }
  };

  const contractDraft = () => {
    let definition: Record<string, unknown>;
    let generatedBehavior = intendedBehavior.trim();
    switch (contractType) {
      case "human_verdict":
        if (!instructions.trim()) {
          throw new LocalValidationError(
            "Add explicit engineer-verdict instructions.",
          );
        }
        definition = { instructions };
        break;
      case "deterministic_test":
        if (!testRef.trim()) {
          throw new LocalValidationError(
            "Add the project-owned deterministic test reference.",
          );
        }
        definition = {
          testRef,
          instructions: instructions.trim() || null,
        };
        break;
      case "state_predicate":
        if (!stateRef.trim() || !stateExpression.trim()) {
          throw new LocalValidationError(
            "Add both the project-owned state reference and expression.",
          );
        }
        definition = {
          stateRef,
          expression: stateExpression,
          instructions: instructions.trim() || null,
        };
        break;
      case "probabilistic_judge": {
        const threshold = Number(judgeThreshold);
        const samples = Number(judgeSamples);
        if (
          !judgeModel.trim() ||
          !judgeRubric.trim() ||
          !Number.isFinite(threshold) ||
          threshold < 0 ||
          threshold > 1 ||
          !Number.isInteger(samples) ||
          samples < 1 ||
          samples > 100
        ) {
          throw new LocalValidationError(
            "Add a model and rubric, a threshold from 0 to 1, and 1–100 samples.",
          );
        }
        definition = {
          model: judgeModel,
          rubric: judgeRubric,
          threshold,
          samples,
        };
        break;
      }
      case "trace_predicate": {
        if (!traceAttribute.trim()) {
          throw new LocalValidationError(
            "Add the exact case-sensitive trace attribute key.",
          );
        }
        const existenceOperator =
          traceOperator === "exists" || traceOperator === "not_exists";
        let expected: unknown;
        if (!existenceOperator) {
          try {
            expected = parseJsonScalarInput(traceExpected);
          } catch {
            throw new LocalValidationError(
              "Expected must be a JSON string, boolean, or number.",
            );
          }
          if (
            expected === null ||
            (typeof expected !== "string" &&
              typeof expected !== "boolean" &&
              typeof expected !== "number")
          ) {
            throw new LocalValidationError(
              "Expected must be a non-null JSON string, boolean, or number.",
            );
          }
          if (
            traceOperator === "contains" &&
            (typeof expected !== "string" || expected.length === 0)
          ) {
            throw new LocalValidationError(
              "Contains requires a non-empty JSON string.",
            );
          }
          if (
            ["gte", "gt", "lte", "lt"].includes(traceOperator) &&
            (typeof expected !== "number" || !Number.isFinite(expected))
          ) {
            throw new LocalValidationError(
              "Numeric comparison requires a finite JSON number.",
            );
          }
        }
        definition = {
          subject: "trace",
          selector: { attribute: traceAttribute.trim() },
          operator: traceOperator,
          ...(existenceOperator ? {} : { expected }),
        };
        generatedBehavior =
          generatedBehavior ||
          predicateBehavior(traceAttribute, traceOperator, expected);
        break;
      }
    }
    if (!generatedBehavior) {
      throw new LocalValidationError("Define the intended behavior.");
    }
    return {
      intendedBehavior: generatedBehavior,
      contractType,
      definition,
    };
  };

  const changeDraft = () => {
    if (!changeSummary.trim() || !changeReference.trim()) {
      throw new LocalValidationError(
        "Record both a change summary and project-owned reference.",
      );
    }
    return {
      changeType,
      summary: changeSummary.trim(),
      details: changeDetails.trim() || null,
      reference: changeReference.trim(),
      revisionRef: changeRevision.trim() || null,
      digestSha256: changeDigest.trim() || null,
    };
  };

  const persistContract = async () => {
    const draft = contractDraft();
    const current = currentContract(setup);
    if (
      current &&
      current.contractType === draft.contractType &&
      current.intendedBehavior === draft.intendedBehavior &&
      sameJson(current.definition, draft.definition)
    ) {
      return false;
    }
    await invoke("put_failure_outcome_contract", {
      input: {
        failureId: failure.id,
        expectedVersion: setup?.outcomeContract?.version ?? null,
        ...draft,
        definitionVersion: 1,
        provenance: { source: "desktop" },
      },
    });
    return true;
  };

  const persistChange = async () => {
    const draft = changeDraft();
    const current = currentChange(setup);
    if (
      current &&
      current.changeType === draft.changeType &&
      current.summary === draft.summary &&
      current.details === draft.details &&
      current.reference === draft.reference &&
      current.revisionRef === draft.revisionRef &&
      current.digestSha256 === draft.digestSha256
    ) {
      return false;
    }
    await invoke("put_failure_actual_change", {
      input: {
        failureId: failure.id,
        expectedVersion: setup?.actualChange?.version ?? null,
        ...draft,
        provenance: { source: "desktop" },
      },
    });
    return true;
  };

  const saveContract = () =>
    run("saving_contract", async () => {
      await persistContract();
      await readData(true, true);
      setMessage(
        `${label(contractType)} outcome saved as an immutable revision.`,
      );
    });

  const saveChange = async () => {
    const saved = await run("saving_change", async () => {
      await persistChange();
      await readData(true, true);
      setMessage("Actual change saved as an immutable revision.");
    });
    if (saved) setChangeDialogOpen(false);
  };

  const armLaunch = async () => {
    const next = await invoke<VerificationLaunch>(
      "arm_failure_verification",
      {
        input: {
          failureId: failure.id,
          expectedFailureVersion: failure.version,
        },
      },
    );
    void captureProductEvent({
      event: "VERIFICATION_STARTED",
      route: "FAILURES",
    }).catch(() => undefined);
    setLaunch(next);
    setCopied(false);
    setAttempts((current) => [next.attempt, ...current]);
    setCompletion(null);
    setSnapshot(null);
    setVerdict(null);
    setNotes("");
    setResultSummary("");
    setAssertionRef("");
    setExitCode("");
    setScores("");
    setInconclusiveReason("");
    return next;
  };

  const arm = () =>
    run("arming", async () => {
      await armLaunch();
      setMessage(
        "Launch context created. Invoke your existing scenario outside Debrix.",
      );
    });

  const refresh = () =>
    run("refreshing", async () => {
      await invoke<number>("refresh_failure_verification_evidence");
      await readData(false, true);
      setMessage("Verification state refreshed.");
    });

  const cancel = () => {
    if (!latestAttempt || !isActiveVerification(latestAttempt)) return;
    void run("cancelling", async () => {
      await invoke("cancel_failure_verification_attempt", {
        input: {
          attemptId: latestAttempt.id,
          expectedVersion: latestAttempt.version,
          reason: "Cancelled from the Desktop verification workflow",
        },
      });
      setLaunch(null);
      setCopied(false);
      await readData(false, true);
      setMessage("Verification attempt cancelled.");
    });
  };

  const submitVerdict = () => {
    if (!latestAttempt || !verdict) return;
    void run("submitting", async () => {
      const next = await invoke<VerificationCompletion>(
        "submit_failure_human_verdict",
        {
          input: {
            attemptId: latestAttempt.id,
            expectedAttemptVersion: latestAttempt.version,
            verdict,
            notes: notes || null,
          },
        },
      );
      setCompletion(next);
      void captureProductEvent({
        event:
          next.attempt.purpose === "regression_rerun"
            ? "REGRESSION_COMPLETED"
            : "VERIFICATION_COMPLETED",
        route: "FAILURES",
        outcome:
          next.outcomeResult.result === "passed"
            ? "SUCCEEDED"
            : next.outcomeResult.result === "inconclusive"
              ? "BLOCKED"
              : "FAILED",
      }).catch(() => undefined);
      setFixedProof((current) =>
        next.attempt.purpose === "regression_rerun" ? current : next.fixedProof,
      );
      setAttempts((current) =>
        current.map((item) =>
          item.id === next.attempt.id ? next.attempt : item,
        ),
      );
      setLaunch(null);
      setCopied(false);
      await onReload();
      await readData(false, true);
      setMessage(
        next.attempt.purpose === "regression_rerun"
          ? next.outcomeResult.result === "failed"
            ? "Regression outcome recorded: the failure recurred. Historical Fixed proof is unchanged."
            : `Regression outcome recorded as ${next.outcomeResult.result}. Historical Fixed proof is unchanged.`
          : next.fixedProof
            ? "Passing current evidence marked this Failure Fixed."
            : next.compatibility === "current"
              ? `Outcome recorded as ${next.outcomeResult.result}.`
              : "Outcome recorded, but the pinned revisions are stale and no Fixed proof was created.",
      );
    });
  };

  const externalProvenance = () => {
    if (!producer.trim() || !runId.trim() || !artifactRef.trim()) {
      throw new LocalValidationError(
        "Record the external producer, run ID, and project-owned artifact reference.",
      );
    }
    if (observedAt.trim() && Number.isNaN(Date.parse(observedAt))) {
      throw new LocalValidationError(
        "Observed at must be an RFC3339 timestamp.",
      );
    }
    return {
      executionOwner,
      producer,
      runId,
      artifactRef,
      observedAt: observedAt.trim() ? new Date(observedAt).toISOString() : null,
      metadata: {},
    };
  };

  const submitExternalResult = () => {
    if (!latestAttempt || !resultContractRevision) return;
    void run("submitting", async () => {
      const provenance = externalProvenance();
      let submission: Record<string, unknown>;
      switch (resultContractRevision.contractType) {
        case "deterministic_test": {
          if (!verdict || !resultSummary.trim()) {
            throw new LocalValidationError(
              "Select a result and add the external test summary.",
            );
          }
          const parsedExitCode = exitCode.trim() ? Number(exitCode) : null;
          if (
            parsedExitCode !== null &&
            (!Number.isInteger(parsedExitCode) ||
              parsedExitCode < -2_147_483_648 ||
              parsedExitCode > 2_147_483_647)
          ) {
            throw new LocalValidationError(
              "Exit code must be a signed 32-bit integer.",
            );
          }
          submission = {
            validatorKind: "deterministic_test",
            result: verdict,
            testRef: resultContractRevision.definition.testRef,
            summary: resultSummary,
            assertionRef: assertionRef.trim() || null,
            exitCode: parsedExitCode,
            provenance,
          };
          break;
        }
        case "state_predicate":
          if (!verdict || !resultSummary.trim() || !assertionRef.trim()) {
            throw new LocalValidationError(
              "Select a result and add both the assertion reference and summary.",
            );
          }
          submission = {
            validatorKind: "state_predicate",
            result: verdict,
            stateRef: resultContractRevision.definition.stateRef,
            assertionRef,
            summary: resultSummary,
            provenance,
          };
          break;
        case "probabilistic_judge": {
          const parsedScores = scores
            .split(/[\s,]+/)
            .filter(Boolean)
            .map(Number);
          if (
            parsedScores.some(
              (score) => !Number.isFinite(score) || score < 0 || score > 1,
            )
          ) {
            throw new LocalValidationError(
              "Every score must be a finite number from 0 to 1.",
            );
          }
          submission = {
            validatorKind: "probabilistic_judge",
            model: resultContractRevision.definition.model,
            scores: parsedScores,
            inconclusiveReason: inconclusiveReason.trim() || null,
            provenance,
          };
          break;
        }
        default:
          throw new LocalValidationError(
            "This outcome contract does not accept external evidence.",
          );
      }
      const next = await invoke<VerificationCompletion>(
        "submit_failure_external_validator_result",
        {
          input: {
            attemptId: latestAttempt.id,
            expectedAttemptVersion: latestAttempt.version,
            submission,
          },
        },
      );
      setCompletion(next);
      setFixedProof((current) =>
        next.attempt.purpose === "regression_rerun" ? current : next.fixedProof,
      );
      setAttempts((current) =>
        current.map((item) =>
          item.id === next.attempt.id ? next.attempt : item,
        ),
      );
      setLaunch(null);
      setCopied(false);
      await onReload();
      await readData(false, true);
      setMessage(
        next.attempt.purpose === "regression_rerun"
          ? next.outcomeResult.result === "failed"
            ? "Regression evidence recorded: the failure recurred. Historical Fixed proof is unchanged."
            : `Regression evidence recorded as ${next.outcomeResult.result}. Historical Fixed proof is unchanged.`
          : next.fixedProof
            ? "Passing current external evidence marked this Failure Fixed."
            : next.compatibility === "current"
              ? `External outcome recorded as ${next.outcomeResult.result}.`
              : "External outcome recorded, but its pinned revisions are stale.",
      );
    });
  };

  const completeTracePredicate = async (attempt: VerificationAttempt) => {
      const next = await invoke<VerificationCompletion>(
        "evaluate_failure_trace_predicate",
        {
          input: {
            attemptId: attempt.id,
            expectedAttemptVersion: attempt.version,
          },
        },
      );
      setCompletion(next);
      setFixedProof((current) =>
        next.attempt.purpose === "regression_rerun" ? current : next.fixedProof,
      );
      setAttempts((current) =>
        current.map((item) =>
          item.id === next.attempt.id ? next.attempt : item,
        ),
      );
      setLaunch(null);
      setCopied(false);
      await onReload();
      await readData(false, true);
      setMessage(
        next.attempt.purpose === "regression_rerun"
          ? next.outcomeResult.result === "failed"
            ? "The frozen regression predicate detected recurrence. Historical Fixed proof is unchanged."
            : `The regression predicate recorded ${next.outcomeResult.result}. Historical Fixed proof is unchanged.`
          : next.fixedProof
            ? "The frozen trace predicate passed and marked this Failure Fixed."
            : `Trace predicate recorded ${next.outcomeResult.result}.`,
      );
  };

  const evaluateTracePredicate = () => {
    if (!latestAttempt) return;
    void run("evaluating", async () => {
      await completeTracePredicate(latestAttempt);
    });
  };

  useEffect(() => {
    if (
      !latestAttempt ||
      latestAttempt.status !== "awaiting_result" ||
      resultContractRevision?.contractType !== "trace_predicate" ||
      autoEvaluatedAttempts.current.has(latestAttempt.id) ||
      action !== "idle"
    ) {
      return;
    }
    autoEvaluatedAttempts.current.add(latestAttempt.id);
    void run("evaluating", async () => {
      await completeTracePredicate(latestAttempt);
    }).then((succeeded) => {
      if (!succeeded) {
        autoEvaluatedAttempts.current.delete(latestAttempt.id);
      }
    });
  }, [
    action,
    latestAttempt?.id,
    latestAttempt?.status,
    resultContractRevision?.contractType,
  ]);

  const reopen = () =>
    run("reopening", async () => {
      await invoke("update_failure", {
        input: {
          failureId: failure.id,
          expectedVersion: failure.version,
          patch: {
            status: "investigating",
          },
        },
      });
      await onReload();
      setMessage(
        "Failure reopened. Historical verification proof is unchanged.",
      );
    });

  const refreshRegressions = async () => {
    await readData(false, true);
    await onReload();
  };

  const acceptRegressionLaunch = async (next: RegressionLaunch) => {
    const regressionCommand =
      next.recipe.entrypointRef?.trim() || existingCommand.trim();
    setLaunch(next.launch);
    setExistingCommand(regressionCommand);
    setCopied(false);
    setAttempts((current) => [
      next.launch.attempt,
      ...current.filter((item) => item.id !== next.launch.attempt.id),
    ]);
    setCompletion(null);
    setSnapshot(null);
    setVerdict(null);
    setNotes("");
    setResultSummary("");
    setAssertionRef("");
    setExitCode("");
    setScores("");
    setInconclusiveReason("");
    await readData(false, true);
    await onReload();
    if (regressionCommand) {
      try {
        await navigator.clipboard.writeText(
          composeVerificationCommand(regressionCommand, next.launch),
        );
        setCopied(true);
        setMessage(
          `Regression recipe r${next.recipe.revision} is armed and its one-time command was copied.`,
        );
      } catch {
        setMessageTone("error");
        setMessage(
          `Regression recipe r${next.recipe.revision} is armed. Clipboard access failed; use Copy command above.`,
        );
      }
    } else {
      setMessage(
        `Regression recipe r${next.recipe.revision} is armed. Add its command above, then copy it.`,
      );
    }
  };

  const copyLaunchCommand = async (nextLaunch: VerificationLaunch) => {
    const command = composeVerificationCommand(existingCommand, nextLaunch);
    if (!command) return;
    try {
      await navigator.clipboard.writeText(command);
      setCopied(true);
      setMessageTone("status");
      setMessage("Verification command copied.");
      if (copyFeedbackTimer.current) {
        clearTimeout(copyFeedbackTimer.current);
      }
      copyFeedbackTimer.current = setTimeout(() => {
        setCopied(false);
        copyFeedbackTimer.current = null;
      }, 1_500);
    } catch {
      setMessage(
        "Clipboard access is unavailable. Copy the masked command after clipboard access is restored.",
      );
      setMessageTone("error");
    }
  };

  const copyEnvironment = async () => {
    if (!activeLaunch) return;
    await copyLaunchCommand(activeLaunch);
  };

  const prepareAndCopy = () =>
    run("arming", async () => {
      if (!existingCommand.trim()) {
        throw new LocalValidationError("Add the command that runs this agent.");
      }
      await persistContract();
      await persistChange();
      const next = await armLaunch();
      await copyLaunchCommand(next);
      await readData(false, true);
    });

  const composedCommand = activeLaunch
    ? composeVerificationCommand(existingCommand, activeLaunch)
    : "";
  const visibleCommand =
    activeLaunch && composedCommand
      ? composedCommand.replace(
          activeLaunch.environment.DEBRIX_VERIFICATION_TOKEN,
          "•••••••••••••••••••••••••••••••••••••••••••",
        )
      : "";
  const narrative = useMemo(
    () =>
      buildFailureNarrative({
        detail,
        branchGraph: branchView?.graph ?? null,
        setup,
        attempts,
        completion,
        fixedProof,
        regressions,
      }),
    [
      attempts,
      branchView?.graph,
      completion,
      detail,
      fixedProof,
      regressions,
      setup,
    ],
  );
  const regressionDefaults = useMemo(
    () => ({
      name: regressionName(failure.title),
      instructions: `Run ${
        existingCommand.trim() || "the original agent scenario"
      } and require ${
        contractRevision?.intendedBehavior || "the pinned outcome contract"
      }.`,
      entrypointRef: existingCommand.trim(),
      executionOwner: "coding_agent" as const,
    }),
    [
      contractRevision?.intendedBehavior,
      existingCommand,
      failure.title,
    ],
  );
  const jumpTo = useCallback(
    (
      id:
        | "success-heading"
        | "change-heading"
        | "run-heading"
        | "outcome-heading"
        | "proof-heading"
        | "regressions-heading",
    ) => {
      if (id === "change-heading") {
        setMessage("");
        setMessageTone("status");
        setChangeDialogOpen(true);
        return;
      }
      const element = document.getElementById(id);
      if (!element) return;
      const behavior = window.matchMedia(
        "(prefers-reduced-motion: reduce)",
      ).matches
        ? "auto"
        : "smooth";
      const pane = element.closest<HTMLElement>(
        "[data-verification-scroll-container]",
      );
      if (pane) {
        scrollWithinPane(element, pane, behavior);
        return;
      }
      element.scrollIntoView({ block: "start", behavior });
      element.focus({ preventScroll: true });
    },
    [],
  );
  const startLabel = verificationStartActionLabel(latestAttempt);
  const progressIndex = completion
    ? 3
    : latestAttempt?.status === "awaiting_result"
      ? 2
      : latestAttempt?.status === "bound"
        ? 1
        : latestAttempt?.status === "armed"
          ? 0
          : -1;
  const progressLabels = [
    "Prepared",
    "Agent running",
    "Evidence frozen",
    "Result",
  ];
  const verificationState =
    (completion
      ? compatibilityStatePresentation(completion.compatibility)
      : null) ??
    verificationStatePresentation(latestAttempt?.status ?? "ready");
  const openOptionalRegression = () => {
    const section = document.getElementById("optional-regression");
    if (!section) return;
    if (section instanceof HTMLDetailsElement) section.open = true;
    const behavior = window.matchMedia(
      "(prefers-reduced-motion: reduce)",
    ).matches
      ? "auto"
      : "smooth";
    const pane = section.closest<HTMLElement>(
      "[data-verification-scroll-container]",
    );
    if (pane) {
      scrollWithinPane(section, pane, behavior);
    } else {
      section.scrollIntoView({ block: "start", behavior });
    }
    section.focus({ preventScroll: true });
  };

  return (
    <section aria-labelledby="verification-heading">
      <div className="mb-3 flex flex-wrap items-start justify-between gap-3">
        <div>
          <div className="flex items-center gap-2">
            <ShieldCheck size={16} aria-hidden className="text-verify" />
            <h2
              id="verification-heading"
              className="text-sm font-semibold text-fg"
            >
              Verified fix
            </h2>
          </div>
          <p className="mt-1 max-w-3xl text-xs text-muted-foreground">
            Define success, record the real change, then run your original
            scenario with Debrix diagnostic overrides disabled.
          </p>
        </div>
        {failure.status === "fixed" ? (
          <Badge tone="verified">Fixed with proof</Badge>
        ) : (
          <Badge tone="neutral">User-invoked runtime</Badge>
        )}
      </div>

      <div className="mb-3">
        <FailureStateSummary
          headingId="verification-state-heading"
          state={verificationState}
        />
      </div>

      <ol
        className="grid gap-px border border-border bg-border sm:grid-cols-4"
        aria-label="Verification progress"
      >
        {progressLabels.map((step, index) => {
          const complete = progressIndex > index;
          const current = progressIndex === index;
          return (
            <li
              key={step}
              aria-current={current ? "step" : undefined}
              className={`flex items-center gap-2 bg-panel px-3 py-2 text-[11px] ${
                current ? "font-semibold text-fg" : "text-muted-foreground"
              }`}
            >
              <span
                className={`h-2 w-2 rounded-full ${
                  complete
                    ? "bg-verify"
                    : current
                      ? "bg-primary"
                      : "bg-border-strong"
                }`}
                aria-hidden
              />
              {step}
            </li>
          );
        })}
      </ol>

      {message ? (
        <div className="mt-3">
          <StatusBanner tone={messageTone === "error" ? "failure" : "info"}>
            {message}
          </StatusBanner>
        </div>
      ) : null}
      <p className="sr-only" role="status" aria-live="polite">
        {action === "idle" ? message : label(action)}
      </p>

      <article
        className="mt-3 border border-border bg-panel p-4"
        aria-labelledby="compact-verification-heading"
      >
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <h3
              id="compact-verification-heading"
              className="text-sm font-semibold text-fg"
            >
              Prepare verification
            </h3>
            <p className="mt-1 text-xs text-muted-foreground">
              Define success, identify the real change, and copy one
              no-override command.
            </p>
          </div>
          {contractRevision && actualChangeRevision ? (
            <Badge tone="recorded">Audit setup recorded</Badge>
          ) : null}
        </div>

        <div className="mt-4 grid gap-4 lg:grid-cols-2">
          <fieldset className="min-w-0 space-y-3">
            <legend className="text-xs font-semibold text-fg">
              Success predicate
            </legend>
            {contractType === "trace_predicate" ? (
              <>
                <label className="block">
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Trace attribute
                  </span>
                  <input
                    className={`${inputClass} font-mono`}
                    value={traceAttribute}
                    maxLength={500}
                    disabled={fixed || busy}
                    placeholder="demo.support.resolution"
                    onChange={(event) =>
                      setTraceAttribute(event.currentTarget.value)
                    }
                  />
                </label>
                <div className="grid gap-3 sm:grid-cols-2">
                  <label>
                    <span className="mb-1 block text-xs font-medium text-fg">
                      Operator
                    </span>
                    <select
                      className={inputClass}
                      value={traceOperator}
                      disabled={fixed || busy}
                      onChange={(event) =>
                        setTraceOperator(event.currentTarget.value)
                      }
                    >
                      {[
                        "exists",
                        "not_exists",
                        "eq",
                        "ne",
                        "contains",
                        "gte",
                        "gt",
                        "lte",
                        "lt",
                      ].map((operator) => (
                        <option key={operator} value={operator}>
                          {label(operator)}
                        </option>
                      ))}
                    </select>
                  </label>
                  {!["exists", "not_exists"].includes(traceOperator) ? (
                    <label>
                      <span className="mb-1 block text-xs font-medium text-fg">
                        Expected value
                      </span>
                      <input
                        className={`${inputClass} font-mono`}
                        value={traceExpected}
                        disabled={fixed || busy}
                        placeholder={'"auto_refund"'}
                        autoCapitalize="none"
                        autoCorrect="off"
                        spellCheck={false}
                        onChange={(event) =>
                          setTraceExpected(event.currentTarget.value)
                        }
                      />
                    </label>
                  ) : null}
                </div>
              </>
            ) : (
              <StatusBanner tone="info">
                {label(contractType)} is selected. Its evidence fields are in
                Advanced options below.
              </StatusBanner>
            )}
          </fieldset>

          <fieldset className="min-w-0 space-y-3">
            <legend className="text-xs font-semibold text-fg">
              Actual change
            </legend>
            <label className="block">
              <span className="mb-1 block text-xs font-medium text-fg">
                Change summary
              </span>
              <input
                className={inputClass}
                value={changeSummary}
                maxLength={500}
                disabled={fixed || busy}
                placeholder="Convert billing minor units before building LLM context"
                onChange={(event) =>
                  setChangeSummary(event.currentTarget.value)
                }
              />
            </label>
            <label className="block">
              <span className="mb-1 block text-xs font-medium text-fg">
                Project-owned reference
              </span>
              <input
                className={`${inputClass} font-mono`}
                value={changeReference}
                maxLength={2_000}
                disabled={fixed || busy}
                placeholder="src/agent.py:format_amount"
                onChange={(event) =>
                  setChangeReference(event.currentTarget.value)
                }
              />
            </label>
          </fieldset>
        </div>

        <label className="mt-4 block">
          <span className="mb-1 block text-xs font-semibold text-fg">
            Agent command
          </span>
          <input
            className={`${inputClass} font-mono`}
            value={existingCommand}
            autoComplete="off"
            spellCheck={false}
            disabled={fixed || busy}
            placeholder="uv run debrix-real-demo run support"
            onChange={(event) => {
              setExistingCommand(event.currentTarget.value);
              setCopied(false);
            }}
          />
          <span className="mt-1 block text-[11px] text-muted-foreground">
            Volatile: Debrix copies this command with one-time bindings but
            never stores or executes it.
          </span>
        </label>

        <details className="mt-4 rounded border border-border bg-bg">
          <summary className="cursor-pointer px-3 py-2 text-xs font-medium text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring">
            Advanced options
          </summary>
          <div className="grid gap-3 border-t border-border p-3 sm:grid-cols-2">
            <label className="sm:col-span-2">
              <span className="mb-1 block text-xs font-medium text-fg">
                Validator type
              </span>
              <select
                className={inputClass}
                value={contractType}
                disabled={fixed || busy}
                onChange={(event) =>
                  setContractType(
                    event.currentTarget.value as OutcomeContractType,
                  )
                }
              >
                <option value="trace_predicate">Trace predicate</option>
                <option value="human_verdict">Human verdict</option>
                <option value="deterministic_test">Deterministic test</option>
                <option value="state_predicate">State predicate</option>
                <option value="probabilistic_judge">
                  Probabilistic judge
                </option>
              </select>
            </label>
            <label className="sm:col-span-2">
              <span className="mb-1 block text-xs font-medium text-fg">
                Intended behavior{" "}
                <span className="font-normal text-muted-foreground">
                  (generated for trace predicates)
                </span>
              </span>
              <textarea
                className={textareaClass}
                value={intendedBehavior}
                maxLength={50_000}
                disabled={fixed || busy}
                placeholder="Leave blank to describe the trace predicate automatically."
                onChange={(event) =>
                  setIntendedBehavior(event.currentTarget.value)
                }
              />
            </label>
            {contractType === "human_verdict" ? (
              <label className="sm:col-span-2">
                <span className="mb-1 block text-xs font-medium text-fg">
                  Engineer verdict instructions
                </span>
                <textarea
                  className={textareaClass}
                  value={instructions}
                  disabled={fixed || busy}
                  onChange={(event) =>
                    setInstructions(event.currentTarget.value)
                  }
                />
              </label>
            ) : null}
            {contractType === "deterministic_test" ? (
              <>
                <label className="sm:col-span-2">
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Project test reference
                  </span>
                  <input
                    className={inputClass}
                    value={testRef}
                    disabled={fixed || busy}
                    onChange={(event) =>
                      setTestRef(event.currentTarget.value)
                    }
                  />
                </label>
                <label className="sm:col-span-2">
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Workflow instructions
                  </span>
                  <textarea
                    className={textareaClass}
                    value={instructions}
                    disabled={fixed || busy}
                    onChange={(event) =>
                      setInstructions(event.currentTarget.value)
                    }
                  />
                </label>
              </>
            ) : null}
            {contractType === "state_predicate" ? (
              <>
                <label>
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Project state reference
                  </span>
                  <input
                    className={inputClass}
                    value={stateRef}
                    disabled={fixed || busy}
                    onChange={(event) =>
                      setStateRef(event.currentTarget.value)
                    }
                  />
                </label>
                <label>
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Expression
                  </span>
                  <input
                    className={`${inputClass} font-mono`}
                    value={stateExpression}
                    disabled={fixed || busy}
                    onChange={(event) =>
                      setStateExpression(event.currentTarget.value)
                    }
                  />
                </label>
              </>
            ) : null}
            {contractType === "probabilistic_judge" ? (
              <>
                <label className="sm:col-span-2">
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Judge model
                  </span>
                  <input
                    className={inputClass}
                    value={judgeModel}
                    disabled={fixed || busy}
                    onChange={(event) =>
                      setJudgeModel(event.currentTarget.value)
                    }
                  />
                </label>
                <label>
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Mean threshold
                  </span>
                  <input
                    className={inputClass}
                    type="number"
                    min="0"
                    max="1"
                    step="0.01"
                    value={judgeThreshold}
                    disabled={fixed || busy}
                    onChange={(event) =>
                      setJudgeThreshold(event.currentTarget.value)
                    }
                  />
                </label>
                <label>
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Samples
                  </span>
                  <input
                    className={inputClass}
                    type="number"
                    min="1"
                    max="100"
                    value={judgeSamples}
                    disabled={fixed || busy}
                    onChange={(event) =>
                      setJudgeSamples(event.currentTarget.value)
                    }
                  />
                </label>
                <label className="sm:col-span-2">
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Rubric
                  </span>
                  <textarea
                    className={textareaClass}
                    value={judgeRubric}
                    disabled={fixed || busy}
                    onChange={(event) =>
                      setJudgeRubric(event.currentTarget.value)
                    }
                  />
                </label>
              </>
            ) : null}
            <label>
              <span className="mb-1 block text-xs font-medium text-fg">
                Change type
              </span>
              <select
                className={inputClass}
                value={changeType}
                disabled={fixed || busy}
                onChange={(event) =>
                  setChangeType(
                    event.currentTarget.value as ActualChangeType,
                  )
                }
              >
                {["source", "prompt", "schema", "model", "tool", "policy"].map(
                  (value) => (
                    <option key={value} value={value}>
                      {label(value)}
                    </option>
                  ),
                )}
              </select>
            </label>
            <label>
              <span className="mb-1 block text-xs font-medium text-fg">
                Revision
              </span>
              <input
                className={`${inputClass} font-mono`}
                value={changeRevision}
                disabled={fixed || busy}
                onChange={(event) =>
                  setChangeRevision(event.currentTarget.value)
                }
              />
            </label>
            <label className="sm:col-span-2">
              <span className="mb-1 block text-xs font-medium text-fg">
                Change details
              </span>
              <textarea
                className={textareaClass}
                value={changeDetails}
                disabled={fixed || busy}
                onChange={(event) =>
                  setChangeDetails(event.currentTarget.value)
                }
              />
            </label>
            <label className="sm:col-span-2">
              <span className="mb-1 block text-xs font-medium text-fg">
                SHA-256
              </span>
              <input
                className={`${inputClass} font-mono`}
                value={changeDigest}
                disabled={fixed || busy}
                onChange={(event) =>
                  setChangeDigest(event.currentTarget.value)
                }
              />
            </label>
          </div>
        </details>

        {fixedProof ? (
          <div
            className="mt-4 border border-verify/40 bg-success-bg p-4 text-success-fg"
            role="status"
          >
            <div className="flex items-center gap-2">
              <ShieldCheck size={16} aria-hidden />
              <p className="text-sm font-semibold">Verification complete</p>
            </div>
            <p className="mt-1 text-xs">
              No further action is required for this fix. Immutable Fixed proof{" "}
              <span className="font-mono">{fixedProof.id}</span> preserves the
              passing evidence.
            </p>
            <div className="mt-3">
              <Button
                size="sm"
                variant="secondary"
                onClick={openOptionalRegression}
              >
                Optional: create a regression recipe
              </Button>
            </div>
          </div>
        ) : (
          <div className="mt-4 flex flex-wrap items-center justify-between gap-3 border-t border-border pt-4">
            <p className="text-xs text-muted-foreground">
              {latestAttempt
                ? verificationStatusCopy(latestAttempt)
                : "Ready to prepare a no-override run."}
            </p>
            <Button
              variant="primary"
              disabled={busy || isActiveVerification(latestAttempt)}
              onClick={() => void prepareAndCopy()}
            >
              <Copy size={14} aria-hidden />
              {action === "arming"
                ? "Preparing…"
                : "Prepare & copy verification command"}
            </Button>
          </div>
        )}

        {action === "evaluating" ? (
          <StatusBanner tone="info" className="mt-3">
            Evaluating the frozen trace against the pinned predicate…
          </StatusBanner>
        ) : completion && !completion.fixedProof ? (
          <StatusBanner
            tone={
              completion.outcomeResult.result === "passed"
                ? "success"
                : completion.outcomeResult.result === "failed"
                  ? "failure"
                  : "warning"
            }
            className="mt-3"
          >
            <p className="font-medium">
              Verification {completion.outcomeResult.result}
            </p>
            <p className="mt-1 text-xs">
              The attempt and its frozen evidence remain available for review.
            </p>
          </StatusBanner>
        ) : latestAttempt?.status === "awaiting_result" &&
          resultContractRevision?.contractType !== "trace_predicate" ? (
          <StatusBanner tone="warning" className="mt-3">
            Frozen evidence is ready. Open Detailed verification controls to
            record the selected validator’s explicit outcome.
          </StatusBanner>
        ) : null}

        {activeLaunch ? (
          <div className="mt-3 border border-warning-border bg-warning-bg p-3">
            <p className="text-xs font-semibold text-warning-fg">
              One-time command ready
            </p>
            {visibleCommand ? (
              <pre className="mt-2 overflow-x-auto border border-border bg-bg p-2 font-mono text-[11px] leading-5 text-fg">
                {visibleCommand}
              </pre>
            ) : null}
            <div className="mt-2 flex flex-wrap gap-2">
              <Button
                size="sm"
                disabled={!composedCommand}
                onClick={() => void copyEnvironment()}
              >
                {copied ? <Check size={13} aria-hidden /> : <Copy size={13} aria-hidden />}
                {copied ? "Copied" : "Copy command"}
              </Button>
              <Button
                size="sm"
                variant="danger"
                disabled={busy}
                onClick={cancel}
              >
                Cancel attempt
              </Button>
            </div>
          </div>
        ) : null}
      </article>

      <details className="mt-3 border border-border bg-panel">
        <summary className="cursor-pointer px-4 py-3 text-xs font-semibold text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring">
          Advanced verification records and evidence
        </summary>
        <div className="border-t border-border p-3">
          <FailureNarrative
            model={narrative}
            loading={!verificationLoaded && action === "loading"}
            verificationError={verificationError}
            branchLoading={branchLoading}
            branchError={branchError}
            onRetryVerification={() => void readData(true)}
            onRetryBranches={() => void readBranches()}
            onOpenBranches={onOpenBranches}
            onJumpTo={jumpTo}
          />
        </div>
      </details>

      <details className="mt-3 border border-border bg-panel">
        <summary className="cursor-pointer px-4 py-3 text-xs font-semibold text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring">
          Detailed verification controls
        </summary>
      <div className="space-y-3 border-t border-border p-3">
        <article
          className="border border-border bg-panel p-4"
          aria-labelledby="success-heading"
        >
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div>
              <h3
                id="success-heading"
                tabIndex={-1}
                className="text-xs font-semibold text-fg outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
              >
                1. Define success
              </h3>
              <p className="mt-1 text-[11px] text-muted-foreground">
                Choose a closed validator contract. Debrix never runs a project
                command.
              </p>
            </div>
            {contractRevision ? (
              <Badge
                tone={
                  contractRevision.contractType === "probabilistic_judge"
                    ? "warning"
                    : "recorded"
                }
              >
                {label(contractRevision.contractType)} · r
                {contractRevision.revision}
              </Badge>
            ) : null}
          </div>
          <div className="mt-3 grid gap-3 sm:grid-cols-2">
            <label className="sm:col-span-2">
              <span className="mb-1 block text-xs font-medium text-fg">
                Validator type
              </span>
              <select
                className={inputClass}
                value={contractType}
                disabled={fixed || busy}
                onChange={(event) =>
                  setContractType(
                    event.currentTarget.value as OutcomeContractType,
                  )
                }
              >
                <option value="human_verdict">Human verdict</option>
                <option value="deterministic_test">Deterministic test</option>
                <option value="trace_predicate">Trace predicate</option>
                <option value="state_predicate">State predicate</option>
                <option value="probabilistic_judge">Probabilistic judge</option>
              </select>
            </label>
            <label className="sm:col-span-2">
              <span className="mb-1 block text-xs font-medium text-fg">
                Intended behavior
              </span>
              <textarea
                className={textareaClass}
                value={intendedBehavior}
                maxLength={50_000}
                disabled={fixed || busy}
                onChange={(event) =>
                  setIntendedBehavior(event.currentTarget.value)
                }
              />
            </label>
            {contractType === "deterministic_test" ? (
              <>
                <label className="sm:col-span-2">
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Project test reference
                  </span>
                  <input
                    className={inputClass}
                    value={testRef}
                    maxLength={2_000}
                    disabled={fixed || busy}
                    placeholder="tests/test_destinations.py::test_not_empty"
                    onChange={(event) => setTestRef(event.currentTarget.value)}
                  />
                </label>
                <label className="sm:col-span-2">
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Workflow instructions{" "}
                    <span className="font-normal text-muted-foreground">
                      (optional)
                    </span>
                  </span>
                  <textarea
                    className={textareaClass}
                    value={instructions}
                    maxLength={10_000}
                    disabled={fixed || busy}
                    onChange={(event) =>
                      setInstructions(event.currentTarget.value)
                    }
                  />
                </label>
              </>
            ) : null}
            {contractType === "trace_predicate" ? (
              <>
                <label>
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Exact trace attribute
                  </span>
                  <input
                    className={`${inputClass} font-mono`}
                    value={traceAttribute}
                    maxLength={500}
                    disabled={fixed || busy}
                    placeholder="app.destinations_count"
                    onChange={(event) =>
                      setTraceAttribute(event.currentTarget.value)
                    }
                  />
                </label>
                <label>
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Operator
                  </span>
                  <select
                    className={inputClass}
                    value={traceOperator}
                    disabled={fixed || busy}
                    onChange={(event) =>
                      setTraceOperator(event.currentTarget.value)
                    }
                  >
                    {[
                      "exists",
                      "not_exists",
                      "eq",
                      "ne",
                      "contains",
                      "gte",
                      "gt",
                      "lte",
                      "lt",
                    ].map((operator) => (
                      <option key={operator} value={operator}>
                        {label(operator)}
                      </option>
                    ))}
                  </select>
                </label>
                {!["exists", "not_exists"].includes(traceOperator) ? (
                  <label className="sm:col-span-2">
                    <span className="mb-1 block text-xs font-medium text-fg">
                      Expected JSON scalar
                    </span>
                    <input
                      className={`${inputClass} font-mono`}
                      value={traceExpected}
                      disabled={fixed || busy}
                      placeholder={'1, true, or "useful"'}
                      autoCapitalize="none"
                      autoCorrect="off"
                      spellCheck={false}
                      onChange={(event) =>
                        setTraceExpected(event.currentTarget.value)
                      }
                    />
                  </label>
                ) : null}
              </>
            ) : null}
            {contractType === "state_predicate" ? (
              <>
                <label>
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Project state reference
                  </span>
                  <input
                    className={inputClass}
                    value={stateRef}
                    maxLength={2_000}
                    disabled={fixed || busy}
                    placeholder="orders/latest"
                    onChange={(event) => setStateRef(event.currentTarget.value)}
                  />
                </label>
                <label>
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Project-owned expression
                  </span>
                  <input
                    className={`${inputClass} font-mono`}
                    value={stateExpression}
                    maxLength={10_000}
                    disabled={fixed || busy}
                    placeholder="status == 'confirmed'"
                    onChange={(event) =>
                      setStateExpression(event.currentTarget.value)
                    }
                  />
                </label>
                <label className="sm:col-span-2">
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Adapter instructions{" "}
                    <span className="font-normal text-muted-foreground">
                      (optional)
                    </span>
                  </span>
                  <textarea
                    className={textareaClass}
                    value={instructions}
                    maxLength={10_000}
                    disabled={fixed || busy}
                    onChange={(event) =>
                      setInstructions(event.currentTarget.value)
                    }
                  />
                </label>
              </>
            ) : null}
            {contractType === "human_verdict" ? (
              <label className="sm:col-span-2">
                <span className="mb-1 block text-xs font-medium text-fg">
                  Engineer verdict instructions
                </span>
                <textarea
                  className={textareaClass}
                  value={instructions}
                  maxLength={10_000}
                  disabled={fixed || busy}
                  onChange={(event) =>
                    setInstructions(event.currentTarget.value)
                  }
                />
              </label>
            ) : null}
            {contractType === "probabilistic_judge" ? (
              <>
                <label className="sm:col-span-2">
                  <span className="mb-1 block text-xs font-medium text-fg">
                    External judge model
                  </span>
                  <input
                    className={inputClass}
                    value={judgeModel}
                    maxLength={500}
                    disabled={fixed || busy}
                    placeholder="provider/model"
                    onChange={(event) =>
                      setJudgeModel(event.currentTarget.value)
                    }
                  />
                </label>
                <label>
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Mean threshold
                  </span>
                  <input
                    className={inputClass}
                    type="number"
                    min="0"
                    max="1"
                    step="0.01"
                    value={judgeThreshold}
                    disabled={fixed || busy}
                    onChange={(event) =>
                      setJudgeThreshold(event.currentTarget.value)
                    }
                  />
                </label>
                <label>
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Samples
                  </span>
                  <input
                    className={inputClass}
                    type="number"
                    min="1"
                    max="100"
                    step="1"
                    value={judgeSamples}
                    disabled={fixed || busy}
                    onChange={(event) =>
                      setJudgeSamples(event.currentTarget.value)
                    }
                  />
                </label>
                <label className="sm:col-span-2">
                  <span className="mb-1 block text-xs font-medium text-fg">
                    Rubric
                  </span>
                  <textarea
                    className={textareaClass}
                    value={judgeRubric}
                    maxLength={20_000}
                    disabled={fixed || busy}
                    onChange={(event) =>
                      setJudgeRubric(event.currentTarget.value)
                    }
                  />
                </label>
              </>
            ) : null}
          </div>
          <div className="mt-3 flex justify-end">
            <Button
              size="sm"
              onClick={() => void saveContract()}
              disabled={fixed || busy}
            >
              {action === "saving_contract" ? "Saving…" : "Save outcome"}
            </Button>
          </div>
        </article>

        <article className="border border-border bg-panel p-4">
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div>
              <h3
                id="change-heading"
                className="text-xs font-semibold text-fg"
              >
                2. Record the actual change
              </h3>
              <p className="mt-1 text-[11px] text-muted-foreground">
                {actualChangeRevision
                  ? actualChangeRevision.summary
                  : "Reference the project-owned source, prompt, schema, model, or policy revision."}
              </p>
              {actualChangeRevision ? (
                <p
                  className="mt-2 break-all font-mono text-[10px] text-fg"
                  title={actualChangeRevision.reference}
                >
                  {actualChangeRevision.reference}
                </p>
              ) : null}
            </div>
            <Button
              size="sm"
              variant={actualChangeRevision ? "ghost" : "secondary"}
              onClick={() => {
                setMessage("");
                setMessageTone("status");
                setChangeDialogOpen(true);
              }}
              disabled={fixed}
            >
              {actualChangeRevision ? "Review change" : "Record change"}
            </Button>
          </div>
        </article>

        <article
          className="border border-border bg-panel p-4"
          aria-labelledby="run-heading"
        >
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div>
              <h3
                id="run-heading"
                tabIndex={-1}
                className="text-xs font-semibold text-fg outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
              >
                3. Run the original scenario without overrides
              </h3>
              <p className="mt-1 text-[11px] text-muted-foreground">
                Debrix returns environment bindings only. Run your existing
                command in your own terminal or coding agent.
              </p>
            </div>
            <div className="flex flex-wrap gap-2">
              <Button
                size="sm"
                onClick={() => void arm()}
                disabled={
                  fixed ||
                  busy ||
                  !setup?.readyToArm ||
                  isActiveVerification(latestAttempt)
                }
              >
                {action === "arming" ? "Starting…" : startLabel}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => void refresh()}
                disabled={busy}
              >
                <RefreshCw size={13} aria-hidden />
                Refresh
              </Button>
            </div>
          </div>

          <label className="mt-3 block">
            <span className="mb-1 block text-xs font-medium text-fg">
              Your existing command
            </span>
            <input
              className={`${inputClass} font-mono`}
              value={existingCommand}
              autoComplete="off"
              spellCheck={false}
              placeholder="uv run your-agent-command"
              onChange={(event) => {
                setExistingCommand(event.currentTarget.value);
                setCopied(false);
              }}
            />
            <span className="mt-1 block text-[11px] text-muted-foreground">
              Volatile: Debrix never saves or executes this command.
            </span>
          </label>

          {activeLaunch ? (
            <div className="mt-3 border border-warning-border bg-warning-bg p-3">
              <p className="text-xs font-semibold text-warning-fg">
                One-time{" "}
                {activeLaunch.attempt.purpose === "regression_rerun"
                  ? "regression "
                  : ""}
                launch context
              </p>
              <p className="mt-1 text-[11px] text-warning-fg">
                It is held only in this view. If it is dismissed or Debrix
                reloads, cancel this attempt and start another.
              </p>
              {visibleCommand ? (
                <pre className="mt-2 overflow-x-auto border border-border bg-bg p-2 font-mono text-[11px] leading-5 text-fg">
                  {visibleCommand}
                </pre>
              ) : (
                <StatusBanner tone="warning" className="mt-2">
                  Enter the command you already use, then copy the composed
                  command.
                </StatusBanner>
              )}
              <div className="mt-2 flex flex-wrap gap-2">
                <Button
                  size="sm"
                  disabled={!composedCommand}
                  onClick={() => void copyEnvironment()}
                >
                  {copied ? (
                    <Check size={13} aria-hidden />
                  ) : (
                    <Copy size={13} aria-hidden />
                  )}
                  {copied ? "Copied" : "Copy verification command"}
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => {
                    setLaunch(null);
                  }}
                >
                  Dismiss
                </Button>
              </div>
            </div>
          ) : latestAttempt?.status === "armed" ? (
            <div className="mt-3">
              <StatusBanner tone="warning">
                This armed attempt has no recoverable launch token in the
                current view. Cancel it and start a new attempt if the bindings
                were not copied.
              </StatusBanner>
            </div>
          ) : null}

          {latestAttempt ? (
            <div className="mt-3 border border-border bg-bg p-3">
              <div className="flex flex-wrap items-center gap-2">
                <Badge
                  tone={
                    latestAttempt.status === "control_failed"
                      ? "failed"
                      : latestAttempt.status === "awaiting_result"
                        ? "verified"
                        : "neutral"
                  }
                >
                  {label(latestAttempt.status)}
                </Badge>
                <span className="font-mono text-[11px] text-muted-foreground">
                  {latestAttempt.id}
                </span>
                <Badge tone="recorded">
                  {latestAttempt.purpose === "regression_rerun"
                    ? `Regression r${latestAttempt.regressionRecipeRevision}`
                    : "Fix verification"}
                </Badge>
              </div>
              <p className="mt-2 text-xs text-fg">
                {verificationStatusCopy(latestAttempt)}
              </p>
              <dl className="mt-2 grid gap-2 text-[11px] sm:grid-cols-2">
                <div>
                  <dt className="text-muted-foreground">Bound trace</dt>
                  <dd className="truncate font-mono text-fg">
                    {latestAttempt.boundTraceId ?? "Not bound"}
                  </dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">Updated</dt>
                  <dd className="text-fg">
                    {formatDate(latestAttempt.updatedAt)}
                  </dd>
                </div>
              </dl>
              {latestAttempt.failureMessage ? (
                <p className="mt-2 text-xs text-danger-fg">
                  {latestAttempt.failureMessage}
                </p>
              ) : null}
              {isActiveVerification(latestAttempt) ? (
                <div className="mt-2 flex justify-end">
                  <Button
                    size="sm"
                    variant="danger"
                    onClick={cancel}
                    disabled={busy}
                  >
                    {action === "cancelling" ? "Cancelling…" : "Cancel attempt"}
                  </Button>
                </div>
              ) : null}
            </div>
          ) : null}
        </article>

        <article
          className="border border-border bg-panel p-4"
          aria-labelledby="outcome-heading"
        >
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div>
              <h3
                id="outcome-heading"
                tabIndex={-1}
                className="text-xs font-semibold text-fg outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
              >
                4. Record the outcome
              </h3>
              <p className="mt-1 text-[11px] text-muted-foreground">
                A verdict is available only after Debrix freezes an audited
                no-override trace.
              </p>
            </div>
            {snapshot ? (
              <Badge tone="verified">
                Audit ready · {snapshot.spanCount} spans
              </Badge>
            ) : null}
          </div>
          {latestAttempt?.status === "awaiting_result" ? (
            <div className="mt-3">
              {resultContractRevision?.contractType === "human_verdict" ? (
                <>
                  <fieldset>
                    <legend className="text-xs font-medium text-fg">
                      Explicit engineer verdict
                    </legend>
                    <div className="mt-2 grid gap-2 sm:grid-cols-3">
                      {(["passed", "failed", "inconclusive"] as const).map(
                        (value) => (
                          <label
                            key={value}
                            className="flex cursor-pointer items-center gap-2 border border-border bg-bg px-3 py-2 text-xs text-fg focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-ring"
                          >
                            <input
                              type="radio"
                              name={`verification-verdict-${latestAttempt.id}`}
                              value={value}
                              checked={verdict === value}
                              disabled={busy}
                              onChange={() => setVerdict(value)}
                            />
                            {label(value)}
                          </label>
                        ),
                      )}
                    </div>
                  </fieldset>
                  <label className="mt-3 block">
                    <span className="mb-1 block text-xs font-medium text-fg">
                      Notes{" "}
                      <span className="font-normal text-muted-foreground">
                        (optional)
                      </span>
                    </span>
                    <textarea
                      className={textareaClass}
                      value={notes}
                      maxLength={10_000}
                      disabled={busy}
                      onChange={(event) => setNotes(event.currentTarget.value)}
                    />
                  </label>
                  <div className="mt-3 flex justify-end">
                    <Button
                      size="sm"
                      variant={verdict === "passed" ? "primary" : "secondary"}
                      onClick={submitVerdict}
                      disabled={busy || verdict === null}
                    >
                      {action === "submitting"
                        ? "Recording…"
                        : verdict === "passed"
                          ? "Record pass and evaluate Fixed"
                          : "Record outcome"}
                    </Button>
                  </div>
                </>
              ) : resultContractRevision?.contractType === "trace_predicate" ? (
                <>
                  <StatusBanner tone="info">
                    <p className="font-medium">Closed trace predicate v1</p>
                    <p className="mt-1 font-mono text-xs">
                      {resultContractRevision.definition.selector.attribute}{" "}
                      {resultContractRevision.definition.operator}
                      {resultContractRevision.definition.expected === undefined
                        ? ""
                        : ` ${JSON.stringify(resultContractRevision.definition.expected)}`}
                    </p>
                    <p className="mt-1 text-xs">
                      Debrix evaluates only this definition against the frozen
                      trace. No project instruction is executed.
                    </p>
                  </StatusBanner>
                  <div className="mt-3 flex justify-end">
                    <Button
                      size="sm"
                      onClick={evaluateTracePredicate}
                      disabled={busy}
                    >
                      {action === "evaluating"
                        ? "Evaluating…"
                        : "Evaluate frozen trace"}
                    </Button>
                  </div>
                </>
              ) : resultContractRevision &&
                (resultContractRevision.contractType === "deterministic_test" ||
                  resultContractRevision.contractType === "state_predicate" ||
                  resultContractRevision.contractType ===
                    "probabilistic_judge") ? (
                <>
                  {resultContractRevision.contractType ===
                  "probabilistic_judge" ? (
                    <StatusBanner tone="warning">
                      <p className="font-medium">
                        Probabilistic external evidence
                      </p>
                      <p className="mt-1 text-xs">
                        Debrix derives pass/fail from the submitted scores,
                        arithmetic mean, pinned{" "}
                        {resultContractRevision.definition.threshold} threshold,
                        and {resultContractRevision.definition.samples} samples.
                      </p>
                    </StatusBanner>
                  ) : (
                    <fieldset>
                      <legend className="text-xs font-medium text-fg">
                        External validator result
                      </legend>
                      <div className="mt-2 grid gap-2 sm:grid-cols-3">
                        {(["passed", "failed", "inconclusive"] as const).map(
                          (value) => (
                            <label
                              key={value}
                              className="flex cursor-pointer items-center gap-2 border border-border bg-bg px-3 py-2 text-xs text-fg focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-ring"
                            >
                              <input
                                type="radio"
                                name={`external-verdict-${latestAttempt.id}`}
                                value={value}
                                checked={verdict === value}
                                disabled={busy}
                                onChange={() => setVerdict(value)}
                              />
                              {label(value)}
                            </label>
                          ),
                        )}
                      </div>
                    </fieldset>
                  )}
                  <div className="mt-3 grid gap-3 sm:grid-cols-2">
                    {resultContractRevision.contractType !==
                    "probabilistic_judge" ? (
                      <>
                        <label className="sm:col-span-2">
                          <span className="mb-1 block text-xs font-medium text-fg">
                            Result summary
                          </span>
                          <textarea
                            className={textareaClass}
                            value={resultSummary}
                            maxLength={2_000}
                            disabled={busy}
                            onChange={(event) =>
                              setResultSummary(event.currentTarget.value)
                            }
                          />
                        </label>
                        <label>
                          <span className="mb-1 block text-xs font-medium text-fg">
                            Assertion reference
                            {resultContractRevision.contractType ===
                            "deterministic_test" ? (
                              <span className="font-normal text-muted-foreground">
                                {" "}
                                (optional)
                              </span>
                            ) : null}
                          </span>
                          <input
                            className={inputClass}
                            value={assertionRef}
                            maxLength={2_000}
                            disabled={busy}
                            onChange={(event) =>
                              setAssertionRef(event.currentTarget.value)
                            }
                          />
                        </label>
                        {resultContractRevision.contractType ===
                        "deterministic_test" ? (
                          <label>
                            <span className="mb-1 block text-xs font-medium text-fg">
                              Exit code{" "}
                              <span className="font-normal text-muted-foreground">
                                (optional)
                              </span>
                            </span>
                            <input
                              className={inputClass}
                              type="number"
                              step="1"
                              value={exitCode}
                              disabled={busy}
                              onChange={(event) =>
                                setExitCode(event.currentTarget.value)
                              }
                            />
                          </label>
                        ) : null}
                      </>
                    ) : (
                      <>
                        <label className="sm:col-span-2">
                          <span className="mb-1 block text-xs font-medium text-fg">
                            Scores
                          </span>
                          <textarea
                            className={`${textareaClass} font-mono`}
                            value={scores}
                            disabled={busy}
                            placeholder="0.82, 0.91, 0.88"
                            onChange={(event) =>
                              setScores(event.currentTarget.value)
                            }
                          />
                        </label>
                        <label className="sm:col-span-2">
                          <span className="mb-1 block text-xs font-medium text-fg">
                            Inconclusive reason{" "}
                            <span className="font-normal text-muted-foreground">
                              (only for an incomplete judge run)
                            </span>
                          </span>
                          <textarea
                            className={textareaClass}
                            value={inconclusiveReason}
                            maxLength={2_000}
                            disabled={busy}
                            onChange={(event) =>
                              setInconclusiveReason(event.currentTarget.value)
                            }
                          />
                        </label>
                      </>
                    )}
                    <label>
                      <span className="mb-1 block text-xs font-medium text-fg">
                        Executed by
                      </span>
                      <select
                        className={inputClass}
                        value={executionOwner}
                        disabled={busy}
                        onChange={(event) =>
                          setExecutionOwner(
                            event.currentTarget.value as ExternalExecutionOwner,
                          )
                        }
                      >
                        <option value="coding_agent">Coding agent</option>
                        <option value="user">User</option>
                      </select>
                    </label>
                    <label>
                      <span className="mb-1 block text-xs font-medium text-fg">
                        Producer / harness
                      </span>
                      <input
                        className={inputClass}
                        value={producer}
                        maxLength={200}
                        disabled={busy}
                        placeholder="pytest, state adapter, judge harness"
                        onChange={(event) =>
                          setProducer(event.currentTarget.value)
                        }
                      />
                    </label>
                    <label>
                      <span className="mb-1 block text-xs font-medium text-fg">
                        Project run ID
                      </span>
                      <input
                        className={inputClass}
                        value={runId}
                        maxLength={500}
                        disabled={busy}
                        onChange={(event) =>
                          setRunId(event.currentTarget.value)
                        }
                      />
                    </label>
                    <label>
                      <span className="mb-1 block text-xs font-medium text-fg">
                        Artifact reference
                      </span>
                      <input
                        className={inputClass}
                        value={artifactRef}
                        maxLength={2_000}
                        disabled={busy}
                        placeholder="artifacts/junit.xml or project URI"
                        onChange={(event) =>
                          setArtifactRef(event.currentTarget.value)
                        }
                      />
                    </label>
                    <label className="sm:col-span-2">
                      <span className="mb-1 block text-xs font-medium text-fg">
                        Observed at{" "}
                        <span className="font-normal text-muted-foreground">
                          (optional RFC3339)
                        </span>
                      </span>
                      <input
                        className={inputClass}
                        value={observedAt}
                        maxLength={100}
                        disabled={busy}
                        placeholder="2026-07-26T06:30:00Z"
                        onChange={(event) =>
                          setObservedAt(event.currentTarget.value)
                        }
                      />
                    </label>
                  </div>
                  <p className="mt-3 text-[11px] text-muted-foreground">
                    These are project-owned references and result data. Debrix
                    records them but never invokes them.
                  </p>
                  <div className="mt-3 flex justify-end">
                    <Button
                      size="sm"
                      variant={
                        resultContractRevision.contractType ===
                          "probabilistic_judge" || verdict === "passed"
                          ? "primary"
                          : "secondary"
                      }
                      onClick={submitExternalResult}
                      disabled={
                        busy ||
                        (resultContractRevision.contractType !==
                          "probabilistic_judge" &&
                          verdict === null)
                      }
                    >
                      {action === "submitting"
                        ? "Recording…"
                        : resultContractRevision.contractType ===
                            "probabilistic_judge"
                          ? "Record probabilistic evidence"
                          : "Record external outcome"}
                    </Button>
                  </div>
                </>
              ) : (
                <StatusBanner tone="failure">
                  The pinned validator definition is unavailable.
                </StatusBanner>
              )}
            </div>
          ) : (
            <p className="mt-3 text-xs text-muted-foreground">
              {completion
                ? "This attempt already has an immutable outcome."
                : "Complete a managed run to unlock the verdict."}
            </p>
          )}
          <section
          className="mt-4 border-t border-border pt-4"
          aria-labelledby="proof-heading"
        >
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div>
              <h3
                id="proof-heading"
                tabIndex={-1}
                className="text-xs font-semibold text-fg outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
              >
                Verification proof
              </h3>
              <p className="mt-1 text-[11px] text-muted-foreground">
                Verification evidence is distinct from the diagnostic branch
                history.
              </p>
            </div>
            {fixedProof ? (
              <Badge tone="verified">
                {completion?.attempt.purpose === "regression_rerun"
                  ? "Historical Fixed proof retained"
                  : "Immutable Fixed proof"}
              </Badge>
            ) : null}
          </div>
          {completion ? (
            <div className="mt-3 space-y-3">
              <StatusBanner
                tone={
                  completion.attempt.purpose === "regression_rerun"
                    ? completion.outcomeResult.result === "failed"
                      ? "failure"
                      : completion.outcomeResult.result === "passed"
                        ? "success"
                        : "warning"
                    : completion.fixedProof
                      ? "success"
                      : completion.compatibility === "current"
                        ? "info"
                        : "warning"
                }
              >
                <p className="font-medium">
                  {completion.attempt.purpose === "regression_rerun"
                    ? "Regression"
                    : "Outcome"}
                  : {label(completion.outcomeResult.result)}
                  {completion.attempt.purpose === "regression_rerun"
                    ? completion.outcomeResult.result === "failed"
                      ? " · Recurrence detected"
                      : " · Historical Fixed proof unchanged"
                    : completion.fixedProof
                      ? " · Failure Fixed"
                      : ""}
                </p>
                <p className="mt-1 text-xs">
                  {completion.attempt.purpose === "regression_rerun" &&
                  completion.compatibility === "current"
                    ? "The rerun matches its pinned contract, actual change, and immutable recipe revision."
                    : compatibilityCopy(completion.compatibility)}
                </p>
              </StatusBanner>
              <dl className="grid gap-3 border border-border bg-bg p-3 text-[11px] sm:grid-cols-2">
                <div>
                  <dt className="text-muted-foreground">Validator</dt>
                  <dd className="text-fg">
                    {label(completion.outcomeResult.validatorKind)}
                    {typeof proofValidator.label === "string"
                      ? ` · ${proofValidator.label}`
                      : ""}
                  </dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">Execution owner</dt>
                  <dd className="text-fg">
                    {label(displayEvidenceValue(proofValidator.executionOwner))}
                  </dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">Purpose</dt>
                  <dd className="text-fg">
                    {label(completion.attempt.purpose)}
                    {completion.attempt.regressionRecipeRevision
                      ? ` · recipe r${completion.attempt.regressionRecipeRevision}`
                      : ""}
                  </dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">Verification trace</dt>
                  <dd className="truncate font-mono text-fg">
                    {completion.attempt.boundTraceId}
                  </dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">Evaluated</dt>
                  <dd className="text-fg">
                    {formatDate(completion.outcomeResult.evaluatedAt)}
                  </dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">Contract revision</dt>
                  <dd className="font-mono text-fg">
                    {completion.attempt.contractRevision}
                  </dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">
                    Actual-change revision
                  </dt>
                  <dd className="font-mono text-fg">
                    {completion.attempt.actualChangeRevision}
                  </dd>
                </div>
                <div className="sm:col-span-2">
                  <dt className="text-muted-foreground">Evidence schema</dt>
                  <dd className="break-all font-mono text-fg">
                    {displayEvidenceValue(proofEvidence.schema)}
                  </dd>
                </div>
                {completion.outcomeResult.validatorKind ===
                "probabilistic_judge" ? (
                  <>
                    <div>
                      <dt className="text-muted-foreground">Derived mean</dt>
                      <dd className="font-mono text-fg">
                        {displayEvidenceValue(proofEvidence.mean)} / threshold{" "}
                        {displayEvidenceValue(proofEvidence.threshold)}
                      </dd>
                    </div>
                    <div>
                      <dt className="text-muted-foreground">Judge samples</dt>
                      <dd className="font-mono text-fg">
                        {displayEvidenceValue(proofEvidence.sampleCount)} /{" "}
                        {displayEvidenceValue(proofEvidence.pinnedSamples)}
                      </dd>
                    </div>
                  </>
                ) : null}
                {completion.outcomeResult.validatorKind ===
                "trace_predicate" ? (
                  <>
                    <div>
                      <dt className="text-muted-foreground">
                        Predicate evaluation
                      </dt>
                      <dd className="font-mono text-fg">
                        {displayEvidenceValue(proofEvidence.operator)} ·{" "}
                        {displayEvidenceValue(proofEvidence.evaluation)}
                      </dd>
                    </div>
                    <div>
                      <dt className="text-muted-foreground">
                        Selected attributes
                      </dt>
                      <dd className="font-mono text-fg">
                        {displayEvidenceValue(proofEvidence.selectedCount)}
                        {proofEvidence.sampleTruncated === true
                          ? " · sample truncated"
                          : ""}
                      </dd>
                    </div>
                    {typeof proofEvidence.reason === "string" ? (
                      <div className="sm:col-span-2">
                        <dt className="text-muted-foreground">Reason</dt>
                        <dd className="font-mono text-fg">
                          {label(proofEvidence.reason)}
                        </dd>
                      </div>
                    ) : null}
                  </>
                ) : null}
                {typeof proofProvenance.producer === "string" ? (
                  <>
                    <div>
                      <dt className="text-muted-foreground">
                        External producer
                      </dt>
                      <dd className="text-fg">{proofProvenance.producer}</dd>
                    </div>
                    <div>
                      <dt className="text-muted-foreground">Project run ID</dt>
                      <dd className="break-all font-mono text-fg">
                        {displayEvidenceValue(proofProvenance.runId)}
                      </dd>
                    </div>
                    <div className="sm:col-span-2">
                      <dt className="text-muted-foreground">
                        Project artifact
                      </dt>
                      <dd className="break-all font-mono text-fg">
                        {displayEvidenceValue(proofProvenance.artifactRef)}
                      </dd>
                    </div>
                  </>
                ) : null}
                <div className="sm:col-span-2">
                  <dt className="text-muted-foreground">Evidence digest</dt>
                  <dd className="break-all font-mono text-fg">
                    {String(
                      (
                        completion.outcomeResult.evidence
                          .verificationSnapshot as Record<string, unknown>
                      )?.digestSha256 ?? "Unavailable",
                    )}
                  </dd>
                </div>
                {completion.fixedProof ? (
                  <div className="sm:col-span-2">
                    <dt className="text-muted-foreground">Fixed proof</dt>
                    <dd className="font-mono text-fg">
                      {completion.fixedProof.id} · Failure v
                      {completion.fixedProof.failureVersion}
                    </dd>
                  </div>
                ) : null}
                {completion.attempt.purpose === "regression_rerun" &&
                fixedProof ? (
                  <div className="sm:col-span-2">
                    <dt className="text-muted-foreground">
                      Historical Fixed proof
                    </dt>
                    <dd className="break-all font-mono text-fg">
                      {fixedProof.id} · unchanged
                    </dd>
                  </div>
                ) : null}
              </dl>
            </div>
          ) : fixedProof ? (
            <p className="mt-3 font-mono text-xs text-fg">
              {fixedProof.id} · fixed {formatDate(fixedProof.fixedAt)}
            </p>
          ) : (
            <p className="mt-3 text-xs text-muted-foreground">
              No evaluated verification proof yet.
            </p>
          )}
          {failure.status === "fixed" ? (
            <div className="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-border pt-3">
              <p className="text-[11px] text-muted-foreground">
                Reopening preserves this proof and adds a dedicated history
                event.
              </p>
              <Button
                size="sm"
                variant="secondary"
                onClick={() => void reopen()}
                disabled={busy}
              >
                {action === "reopening" ? "Reopening…" : "Reopen investigation"}
              </Button>
            </div>
          ) : null}
          </section>
        </article>
      </div>
      </details>

      {fixedProof ? (
        <details
          id="optional-regression"
          tabIndex={-1}
          className="mt-3 border border-border bg-panel"
        >
          <summary className="cursor-pointer px-4 py-3 text-xs font-semibold text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring">
            Optional regression recipe
          </summary>
          <div className="border-t border-border p-3">
            <FailureRegressions
              fixedProof={fixedProof}
              regressions={regressions}
              activeVerification={isActiveVerification(latestAttempt)}
              defaults={regressionDefaults}
              disabled={busy}
              onChanged={refreshRegressions}
              onStarted={acceptRegressionLaunch}
            />
          </div>
        </details>
      ) : null}

      <ActualChangeDialog
        open={changeDialogOpen}
        draft={{
          changeType,
          reference: changeReference,
          summary: changeSummary,
          details: changeDetails,
          revision: changeRevision,
          digest: changeDigest,
        }}
        currentRevision={actualChangeRevision}
        fixed={fixed}
        busy={busy}
        saving={action === "saving_change"}
        error={messageTone === "error" ? message : null}
        onOpenChange={setChangeDialogOpen}
        onDraftChange={(draft: ActualChangeDraft) => {
          setChangeType(draft.changeType);
          setChangeReference(draft.reference);
          setChangeSummary(draft.summary);
          setChangeDetails(draft.details);
          setChangeRevision(draft.revision);
          setChangeDigest(draft.digest);
        }}
        onSave={() => void saveChange()}
      />
    </section>
  );
}
