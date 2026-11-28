import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { zodResolver } from "@hookform/resolvers/zod";
import { useForm } from "react-hook-form";
import { ChevronDown, ChevronRight, Trash2 } from "lucide-react";
import { z } from "zod";
import type { AppSettings } from "../lib/types";

export type MockRule = {
  id: string;
  kind: "tool" | "mcp" | string;
  name: string;
  server?: string | null;
  enabled: boolean;
  matchArgsJson?: string | null;
  mode: string;
  delayMs?: number | null;
  resultJson?: string | null;
  errorKind?: string | null;
  errorMessage?: string | null;
  createdAt: string;
  updatedAt: string;
};

export type DiscoveredTool = {
  kind: string;
  name: string;
  server?: string | null;
  lastInputJson?: string | null;
  lastOutputJson?: string | null;
  lastSeenNs: number;
};

/** Prefill payload from Observe “Add mock” or discover-from-last. */
export type MockRulePrefill = {
  kind?: "tool" | "mcp";
  name?: string;
  server?: string;
  matchArgsText?: string;
  mode?: "fixed" | "error" | "timeout" | "partial";
  delayMs?: string;
  resultText?: string;
  errorKind?: string;
  errorMessage?: string;
  /** When true, Save is enabled immediately (dirty from Observe prefill). */
  startDirty?: boolean;
};

const MODES = [
  {
    value: "fixed",
    label: "Fixed response",
    summary: "Return canned JSON/text",
    detail:
      "The tool call succeeds with the Result JSON below. Use for happy-path stubs.",
    resultPlaceholder: '"ok"',
  },
  {
    value: "error",
    label: "Error",
    summary: "Fail the tool call",
    detail:
      "The call fails with the error kind and message. Use for failure handling.",
    resultPlaceholder: undefined,
  },
  {
    value: "timeout",
    label: "Timeout",
    summary: "Simulate hang/timeout",
    detail:
      "Surfaces a timeout-style error after any optional delay. Use for retry/latency paths.",
    resultPlaceholder: undefined,
  },
  {
    value: "partial",
    label: "Partial",
    summary: "Incomplete success body",
    detail:
      "Returns a success-shaped body that is truncated, wrong, or incomplete.",
    resultPlaceholder: '{"items": []}',
  },
] as const;

type MockMode = (typeof MODES)[number]["value"];

function jsonObjectString(label: string) {
  return z.string().superRefine((raw, ctx) => {
    const text = raw.trim() || "{}";
    try {
      const parsed = JSON.parse(text) as unknown;
      if (
        parsed !== null &&
        (typeof parsed !== "object" || Array.isArray(parsed))
      ) {
        ctx.addIssue({
          code: "custom",
          message: `${label} must be a JSON object`,
        });
      }
    } catch {
      ctx.addIssue({
        code: "custom",
        message: `${label} must be valid JSON`,
      });
    }
  });
}

function jsonValueString(label: string) {
  return z.string().superRefine((raw, ctx) => {
    const text = raw.trim();
    if (!text) return;
    try {
      JSON.parse(text);
    } catch {
      ctx.addIssue({
        code: "custom",
        message: `${label} must be valid JSON (quote strings)`,
      });
    }
  });
}

export const mockRuleFormSchema = z
  .object({
    id: z.string().optional(),
    kind: z.enum(["tool", "mcp"]),
    name: z.string().trim().min(1, "Tool name is required"),
    server: z.string(),
    enabled: z.boolean(),
    matchArgsText: jsonObjectString("Match args"),
    mode: z.enum(["fixed", "error", "timeout", "partial"]),
    delayMs: z
      .string()
      .refine(
        (v) => v.trim() === "" || (/^\d+$/.test(v.trim()) && Number(v) >= 0),
        "Delay must be a non-negative integer (ms)",
      ),
    resultText: z.string(),
    errorKind: z.string(),
    errorMessage: z.string(),
  })
  .superRefine((values, ctx) => {
    if (values.mode === "fixed" || values.mode === "partial") {
      const result = jsonValueString("Result").safeParse(values.resultText);
      if (!result.success) {
        for (const issue of result.error.issues) {
          ctx.addIssue({ ...issue, path: ["resultText"] });
        }
      }
    }
  });

export type MockRuleFormValues = z.infer<typeof mockRuleFormSchema>;

function emptyValues(): MockRuleFormValues {
  return {
    kind: "tool",
    name: "",
    server: "",
    enabled: true,
    matchArgsText: "{}",
    mode: "fixed",
    delayMs: "",
    resultText: '""',
    errorKind: "failure",
    errorMessage: "",
  };
}

function normalizeMode(mode: string): MockMode {
  if (mode === "delay") return "fixed";
  if (
    mode === "fixed" ||
    mode === "error" ||
    mode === "timeout" ||
    mode === "partial"
  ) {
    return mode;
  }
  return "fixed";
}

function ruleToValues(rule: MockRule): MockRuleFormValues {
  return {
    id: rule.id,
    kind: rule.kind === "mcp" ? "mcp" : "tool",
    name: rule.name,
    server: rule.server ?? "",
    enabled: rule.enabled,
    matchArgsText: rule.matchArgsJson?.trim() || "{}",
    mode: normalizeMode(rule.mode),
    delayMs: rule.delayMs != null ? String(rule.delayMs) : "",
    resultText: rule.resultJson?.trim() || '""',
    errorKind: rule.errorKind ?? "failure",
    errorMessage: rule.errorMessage ?? "",
  };
}

export function prefillToValues(prefill: MockRulePrefill): MockRuleFormValues {
  const base = emptyValues();
  return {
    ...base,
    kind: prefill.kind ?? base.kind,
    name: prefill.name ?? base.name,
    server: prefill.server ?? base.server,
    matchArgsText: prefill.matchArgsText ?? base.matchArgsText,
    mode: prefill.mode ?? base.mode,
    delayMs: prefill.delayMs ?? base.delayMs,
    resultText: prefill.resultText ?? base.resultText,
    errorKind: prefill.errorKind ?? base.errorKind,
    errorMessage: prefill.errorMessage ?? base.errorMessage,
  };
}

function matcherSummary(matchArgsJson?: string | null): string {
  const raw = matchArgsJson?.trim();
  if (!raw || raw === "null" || raw === "{}") return "any args";
  try {
    const obj = JSON.parse(raw) as Record<string, unknown>;
    if (!obj || typeof obj !== "object" || Array.isArray(obj)) return "any args";
    const keys = Object.keys(obj);
    if (keys.length === 0) return "any args";
    return keys
      .slice(0, 3)
      .map((k) => `${k}=${JSON.stringify(obj[k])}`)
      .join(", ");
  } catch {
    return "invalid matcher";
  }
}

function isWildcard(matchArgsJson?: string | null): boolean {
  return matcherSummary(matchArgsJson) === "any args";
}

function tryFormatJson(raw: string): string | null {
  try {
    return JSON.stringify(JSON.parse(raw.trim() || "null"), null, 2);
  } catch {
    return null;
  }
}

const fieldClass =
  "rounded border border-border bg-surface px-2 py-1.5 text-sm normal-case tracking-normal text-fg transition-colors duration-150";
const labelClass =
  "flex flex-col gap-1 text-[10px] uppercase tracking-wider text-muted-foreground";
const monoFieldClass =
  "rounded border border-border bg-surface px-2 py-1.5 font-mono text-xs normal-case tracking-normal text-fg transition-colors duration-150";
const softBtn =
  "cursor-pointer rounded border border-border-strong px-2.5 py-1.5 text-sm text-fg transition-colors duration-150 hover:border-ring disabled:cursor-not-allowed disabled:opacity-50";
const softBtnMuted =
  "cursor-pointer rounded border border-border px-2.5 py-1.5 text-sm text-muted-foreground transition-colors duration-150 hover:border-border-strong hover:text-fg disabled:cursor-not-allowed disabled:opacity-50";

type EditorProps = {
  initial: MockRuleFormValues;
  /** Treat form as already dirty (Save enabled) — used for Observe prefill. */
  startDirty?: boolean;
  busy: boolean;
  onCancel: () => void;
  onSaved: (wasEdit: boolean) => void;
  onError: (message: string) => void;
  onClearError?: () => void;
};

function MockRuleEditor({
  initial,
  startDirty = false,
  busy,
  onCancel,
  onSaved,
  onError,
  onClearError,
}: EditorProps) {
  const {
    register,
    handleSubmit,
    watch,
    setValue,
    reset,
    formState: { errors, isDirty, isSubmitting },
  } = useForm<MockRuleFormValues>({
    resolver: zodResolver(mockRuleFormSchema),
    defaultValues: initial,
    mode: "onChange",
  });

  useEffect(() => {
    reset(initial);
  }, [initial, reset]);

  const kind = watch("kind");
  const mode = watch("mode");
  const name = watch("name");
  const matchArgsText = watch("matchArgsText");
  const resultText = watch("resultText");
  const isEdit = Boolean(initial.id);
  const saving = busy || isSubmitting;
  const nameOk = name.trim().length > 0;
  const canSave = (isDirty || startDirty) && nameOk && !saving;
  const activeMode = MODES.find((m) => m.value === mode) ?? MODES[0];

  const formatField = (field: "matchArgsText" | "resultText", raw: string) => {
    const formatted = tryFormatJson(raw);
    if (formatted == null) {
      onError(
        field === "matchArgsText"
          ? "Match args must be valid JSON before formatting"
          : "Result must be valid JSON before formatting",
      );
      return;
    }
    onClearError?.();
    setValue(field, formatted, { shouldDirty: true, shouldValidate: true });
  };

  const onSubmit = handleSubmit(async (values) => {
    const matchArgsJson = JSON.stringify(
      JSON.parse(values.matchArgsText.trim() || "{}"),
    );
    let resultJson: string | null = null;
    if (values.mode === "fixed" || values.mode === "partial") {
      const text = values.resultText.trim();
      resultJson = text ? text : "null";
    }
    const delayMs =
      values.delayMs.trim() === ""
        ? null
        : Number.parseInt(values.delayMs.trim(), 10);

    try {
      await invoke<MockRule>("upsert_mock_rule", {
        rule: {
          id: values.id ?? null,
          kind: values.kind,
          name: values.name.trim(),
          server: values.kind === "mcp" ? values.server.trim() || null : null,
          // List owns enable/disable for existing rules; new rules start enabled.
          enabled: isEdit ? initial.enabled : true,
          matchArgsJson,
          mode: values.mode,
          delayMs,
          resultJson,
          errorKind:
            values.mode === "error" || values.mode === "timeout"
              ? values.errorKind.trim() || values.mode
              : null,
          errorMessage:
            values.mode === "error" || values.mode === "timeout"
              ? values.errorMessage.trim() || null
              : null,
        },
      });
      onSaved(isEdit);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    }
  });

  return (
    <form
      className="mx-auto flex max-w-xl flex-col gap-3"
      onSubmit={(e) => {
        void onSubmit(e);
      }}
    >
      <h3 className="text-sm font-medium text-fg">
        {isEdit ? "Edit rule" : "New rule"}
      </h3>

      <label className={labelClass}>
        Kind
        <select {...register("kind")} className={fieldClass}>
          <option value="tool">Local tool</option>
          <option value="mcp">MCP tool</option>
        </select>
      </label>

      <label className={labelClass}>
        Tool name *
        <input
          {...register("name")}
          className={fieldClass}
          placeholder="lookup"
          required
        />
        {errors.name ? (
          <span className="normal-case tracking-normal text-danger-fg">
            {errors.name.message}
          </span>
        ) : null}
      </label>

      {kind === "mcp" ? (
        <label className={labelClass}>
          MCP server
          <input
            {...register("server")}
            className={fieldClass}
            placeholder="db"
          />
        </label>
      ) : null}

      <div className="flex flex-col gap-1">
        <div className="flex items-center justify-between gap-2">
          <span className="text-[10px] uppercase tracking-wider text-muted-foreground">
            Match when args contain
          </span>
          <button
            type="button"
            onClick={() => formatField("matchArgsText", matchArgsText)}
            className="cursor-pointer text-[11px] text-muted-foreground transition-colors duration-150 hover:text-fg"
          >
            Format JSON
          </button>
        </div>
        <textarea
          {...register("matchArgsText")}
          rows={4}
          className={monoFieldClass}
          spellCheck={false}
          placeholder='{"query": "example"}'
          aria-label="Match when args contain (JSON object)"
        />
        <span className="text-[11px] normal-case tracking-normal text-muted-foreground">
          JSON object; subset match. {"{}"} = any args.
        </span>
        {errors.matchArgsText ? (
          <span className="normal-case tracking-normal text-danger-fg">
            {errors.matchArgsText.message}
          </span>
        ) : null}
      </div>

      <div className="flex flex-col gap-2">
        <span className="text-[10px] uppercase tracking-wider text-muted-foreground">
          Mode
        </span>
        <div className="grid grid-cols-2 gap-1.5">
          {MODES.map((m) => {
            const selected = mode === m.value;
            return (
              <button
                key={m.value}
                type="button"
                onClick={() =>
                  setValue("mode", m.value, {
                    shouldDirty: true,
                    shouldValidate: true,
                  })
                }
                className={
                  selected
                    ? "cursor-pointer rounded border border-ring bg-accent/15 px-2.5 py-2 text-left transition-colors duration-150"
                    : "cursor-pointer rounded border border-border-strong px-2.5 py-2 text-left text-muted-foreground transition-colors duration-150 hover:border-border-hover hover:text-fg"
                }
              >
                <span className="block text-sm font-medium text-fg">
                  {m.label}
                </span>
                <span className="mt-0.5 block text-[11px] opacity-80">
                  {m.summary}
                </span>
              </button>
            );
          })}
        </div>
        <div className="rounded border border-border bg-inset px-3 py-2">
          <p className="text-[10px] uppercase tracking-wider text-muted-foreground">
            Selected — {activeMode.label}
          </p>
          <p className="mt-1 text-xs leading-relaxed text-fg">
            {activeMode.detail}
          </p>
        </div>
      </div>

      <label className={labelClass}>
        Delay (ms, optional)
        <input
          {...register("delayMs")}
          className={fieldClass}
          placeholder="0"
          inputMode="numeric"
        />
        <span className="normal-case tracking-normal text-[11px] text-muted-foreground">
          Sleep before returning the mock result or raising the error.
        </span>
        {errors.delayMs ? (
          <span className="normal-case tracking-normal text-danger-fg">
            {errors.delayMs.message}
          </span>
        ) : null}
      </label>

      {mode === "fixed" || mode === "partial" ? (
        <div className="flex flex-col gap-1">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[10px] uppercase tracking-wider text-muted-foreground">
              Result (JSON)
            </span>
            <button
              type="button"
              onClick={() => formatField("resultText", resultText)}
              className="cursor-pointer text-[11px] text-muted-foreground transition-colors duration-150 hover:text-fg"
            >
              Format JSON
            </button>
          </div>
          <textarea
            {...register("resultText")}
            rows={5}
            className={monoFieldClass}
            spellCheck={false}
            placeholder={activeMode.resultPlaceholder ?? '""'}
            aria-label="Result JSON"
          />
          {errors.resultText ? (
            <span className="normal-case tracking-normal text-danger-fg">
              {errors.resultText.message}
            </span>
          ) : null}
        </div>
      ) : (
        <>
          <label className={labelClass}>
            Error kind
            <input
              {...register("errorKind")}
              className={fieldClass}
              placeholder={mode === "timeout" ? "timeout" : "failure"}
            />
          </label>
          <label className={labelClass}>
            Error message
            <input
              {...register("errorMessage")}
              className={fieldClass}
              placeholder={
                mode === "timeout"
                  ? "mocked tool timeout"
                  : "mocked tool failure"
              }
            />
          </label>
        </>
      )}

      {isEdit ? (
        <p className="text-[11px] text-muted-foreground">
          Enable or disable this rule from the list on the left.
        </p>
      ) : null}

      <div className="flex gap-2 pt-1">
        <button
          type="submit"
          disabled={!canSave}
          className={
            canSave
              ? "cursor-pointer rounded border border-ring bg-accent/15 px-3 py-1.5 text-sm text-fg transition-colors duration-150 hover:bg-accent/25"
              : "cursor-not-allowed rounded border border-border bg-surface px-3 py-1.5 text-sm text-muted-foreground opacity-60"
          }
        >
          {saving ? "Saving…" : "Save"}
        </button>
        <button type="button" onClick={onCancel} className={softBtnMuted}>
          Cancel
        </button>
      </div>
    </form>
  );
}

type PanelProps = {
  /** Prefill from Observe “Add mock”; consumed once when set. */
  prefill?: MockRulePrefill | null;
  onPrefillConsumed?: () => void;
  /** Notify parent (activity rail badge) after mock rules / master switch change. */
  onMocksChanged?: () => void;
};

export function ToolMocksPanel({
  prefill,
  onPrefillConsumed,
  onMocksChanged,
}: PanelProps) {
  const [rules, setRules] = useState<MockRule[]>([]);
  const [discovered, setDiscovered] = useState<DiscoveredTool[]>([]);
  const [draft, setDraft] = useState<MockRuleFormValues | null>(null);
  const [draftKey, setDraftKey] = useState(0);
  const [startDirty, setStartDirty] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [mocksEnabled, setMocksEnabled] = useState(true);
  const [howOpen, setHowOpen] = useState(false);
  const [pendingDelete, setPendingDelete] = useState<{
    id: string;
    name: string;
  } | null>(null);

  const openDraft = useCallback(
    (values: MockRuleFormValues, opts?: { startDirty?: boolean }) => {
      setDraft(values);
      setDraftKey((k) => k + 1);
      setStartDirty(Boolean(opts?.startDirty));
      setError(null);
      setPendingDelete(null);
    },
    [],
  );

  const refresh = useCallback(async () => {
    try {
      const [rows, tools, settings] = await Promise.all([
        invoke<MockRule[]>("list_mock_rules"),
        invoke<DiscoveredTool[]>("discover_tools_from_spans", { limit: 40 }),
        invoke<AppSettings>("get_app_settings"),
      ]);
      setRules(rows);
      setDiscovered(tools);
      setMocksEnabled(settings.mocksEnabled ?? true);
      setError(null);
      onMocksChanged?.();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, [onMocksChanged]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    if (!prefill) return;
    openDraft(prefillToValues(prefill), {
      startDirty: prefill.startDirty ?? true,
    });
    setStatus("Prefilled from a trace span — review and save");
    onPrefillConsumed?.();
  }, [prefill, openDraft, onPrefillConsumed]);

  const sortedRules = useMemo(() => {
    return [...rules].sort((a, b) => {
      const ak = `${a.kind}:${a.name}:${a.server ?? ""}`;
      const bk = `${b.kind}:${b.name}:${b.server ?? ""}`;
      if (ak !== bk) return ak.localeCompare(bk);
      const aw = isWildcard(a.matchArgsJson) ? 1 : 0;
      const bw = isWildcard(b.matchArgsJson) ? 1 : 0;
      return aw - bw;
    });
  }, [rules]);

  const activeCount = useMemo(
    () => rules.filter((r) => r.enabled).length,
    [rules],
  );

  /** Hide tools that already have at least one mock rule. */
  const suggestedTools = useMemo(() => {
    const ruled = new Set(
      rules.map((r) => `${r.kind}:${r.name}:${r.server ?? ""}`),
    );
    return discovered.filter(
      (t) => !ruled.has(`${t.kind}:${t.name}:${t.server ?? ""}`),
    );
  }, [discovered, rules]);

  async function toggleMaster(enabled: boolean) {
    setBusy(true);
    try {
      const settings = await invoke<AppSettings>("set_mocks_enabled", {
        enabled,
      });
      setMocksEnabled(settings.mocksEnabled ?? enabled);
      setStatus(
        enabled
          ? "Mocks enabled — per-rule toggles apply again"
          : "All mocks paused — per-rule toggles preserved",
      );
      onMocksChanged?.();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function toggleEnabled(rule: MockRule) {
    setBusy(true);
    try {
      await invoke("set_mock_rule_enabled", {
        id: rule.id,
        enabled: !rule.enabled,
      });
      await refresh();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function confirmDelete() {
    if (!pendingDelete) return;
    const { id } = pendingDelete;
    setBusy(true);
    try {
      await invoke("delete_mock_rule", { id });
      if (draft?.id === id) setDraft(null);
      setPendingDelete(null);
      setStatus("Rule deleted");
      await refresh();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  function mockFromLastCall(tool: DiscoveredTool) {
    const next = emptyValues();
    next.kind = tool.kind === "mcp" ? "mcp" : "tool";
    next.name = tool.name;
    next.server = tool.server ?? "";
    if (tool.lastInputJson) {
      try {
        const parsed = JSON.parse(tool.lastInputJson) as unknown;
        next.matchArgsText = JSON.stringify(parsed, null, 2);
      } catch {
        next.matchArgsText = tool.lastInputJson;
      }
    }
    if (tool.lastOutputJson) {
      next.mode = "fixed";
      next.resultText = tool.lastOutputJson;
    }
    openDraft(next, { startDirty: true });
    setStatus(`Prefilled from last ${tool.name} call`);
  }

  function startNewRule() {
    openDraft(emptyValues());
    setStatus(null);
  }

  const selectedRuleId = draft?.id ?? null;

  return (
    <div className="flex h-full min-h-0 flex-col overflow-hidden">
      <div className="border-b border-border px-4 py-3">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0 flex-1">
            <p className="text-sm text-muted-foreground">
              Intercept local and MCP tool calls with fixed responses, errors,
              or delays.
            </p>
            <button
              type="button"
              onClick={() => setHowOpen((o) => !o)}
              className="mt-1.5 flex items-center gap-1 text-[11px] text-muted-foreground transition-colors duration-150 hover:text-fg"
              aria-expanded={howOpen}
            >
              {howOpen ? (
                <ChevronDown size={12} strokeWidth={1.75} />
              ) : (
                <ChevronRight size={12} strokeWidth={1.75} />
              )}
              How mocking works
            </button>
            {howOpen ? (
              <p className="mt-1.5 max-w-xl text-[11px] leading-relaxed text-muted-foreground">
                Local tools need{" "}
                <code className="text-fg">@trace_tool</code>; MCP tools need{" "}
                <code className="text-fg">debrix.mcp.MockableClient</code>.
                Optional delay applies before any mode. If Debrix is down, the
                SDK passes through to the real tool.
              </p>
            ) : null}
          </div>
          <div className="flex shrink-0 flex-col items-end gap-2">
            <span
              className={
                mocksEnabled
                  ? "rounded-full bg-accent/20 px-2.5 py-1 text-xs text-fg"
                  : "rounded-full bg-danger-bg px-2.5 py-1 text-xs text-danger-fg"
              }
            >
              {mocksEnabled
                ? `Mocks on · ${activeCount} active`
                : "Mocks paused"}
            </span>
            <label className="flex items-center gap-2 text-sm text-fg">
              <button
                type="button"
                role="switch"
                aria-checked={mocksEnabled}
                aria-label="Intercept mocks"
                disabled={busy}
                title={
                  mocksEnabled
                    ? "Pause all mocks (keeps per-rule toggles)"
                    : "Enable mocks (restores per-rule toggles)"
                }
                onClick={() => void toggleMaster(!mocksEnabled)}
                className={
                  mocksEnabled
                    ? "relative h-5 w-9 rounded-full bg-accent transition-colors duration-150"
                    : "relative h-5 w-9 rounded-full bg-surface-hover transition-colors duration-150"
                }
              >
                <span
                  className={
                    mocksEnabled
                      ? "absolute top-0.5 left-4 block h-4 w-4 rounded-full bg-card"
                      : "absolute top-0.5 left-0.5 block h-4 w-4 rounded-full bg-muted"
                  }
                />
              </button>
              <span className="text-xs">
                {mocksEnabled ? "Intercept on" : "Intercept paused"}
              </span>
            </label>
          </div>
        </div>
        <p className="mt-2 text-[11px] text-muted-foreground">
          When paused, all calls pass through; per-rule toggles are kept.
        </p>
        {!mocksEnabled ? (
          <p className="mt-2 rounded border border-border bg-surface px-2.5 py-1.5 text-xs text-muted-foreground">
            All mocks paused — per-rule enable toggles are preserved and will
            apply again when you turn intercept on.
          </p>
        ) : null}
        <div className="mt-3 flex flex-wrap gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={startNewRule}
            className={softBtn}
          >
            New rule
          </button>
        </div>
      </div>

      {error ? (
        <p
          role="alert"
          className="border-b border-danger-border bg-danger-bg px-4 py-2 text-sm text-danger-fg"
        >
          {error}
        </p>
      ) : null}
      {status ? (
        <p className="border-b border-border bg-surface-hover px-4 py-2 text-sm text-fg">
          {status}
        </p>
      ) : null}

      {pendingDelete ? (
        <div className="border-b border-warning-border bg-warning-bg px-4 py-3">
          <p className="text-sm font-medium text-fg">
            Delete rule “{pendingDelete.name}”?
          </p>
          <p className="mt-1 text-xs text-muted-foreground">
            This cannot be undone. Matching tool calls will pass through again.
          </p>
          <div className="mt-2 flex gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => void confirmDelete()}
              className="cursor-pointer rounded border border-danger-border bg-danger-bg px-2.5 py-1 text-xs text-danger-fg transition-colors duration-150 disabled:opacity-50"
            >
              Delete
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => setPendingDelete(null)}
              className="cursor-pointer rounded border border-border px-2.5 py-1 text-xs text-muted-foreground transition-colors duration-150 hover:text-fg disabled:opacity-50"
            >
              Cancel
            </button>
          </div>
        </div>
      ) : null}

      <div className="grid min-h-0 flex-1 grid-cols-1 lg:grid-cols-[minmax(280px,1fr)_minmax(320px,1.1fr)]">
        <aside className="flex min-h-0 flex-col overflow-hidden border-r border-border bg-panel">
          <div className="border-b border-border px-3 py-2">
            <h3 className="text-[10px] uppercase tracking-wider text-muted-foreground">
              Rules ({sortedRules.length})
            </h3>
          </div>
          <ul className="min-h-0 flex-1 overflow-y-auto">
            {sortedRules.length === 0 ? (
              <li className="px-3 py-8 text-center">
                <p className="text-sm text-muted-foreground">No mock rules yet.</p>
                <p className="mt-1 text-xs text-muted-foreground">
                  Create one, or add a mock from a tool span in Traces.
                </p>
                <button
                  type="button"
                  disabled={busy}
                  onClick={startNewRule}
                  className={`mt-3 ${softBtn}`}
                >
                  New rule
                </button>
              </li>
            ) : (
              sortedRules.map((rule) => {
                const selected = selectedRuleId === rule.id;
                return (
                  <li key={rule.id} className="border-b border-border">
                    <div
                      className={
                        selected
                          ? "flex items-start gap-2 border-l-2 border-ring bg-surface-active px-3 py-2.5"
                          : "flex items-start gap-2 border-l-2 border-transparent px-3 py-2.5"
                      }
                    >
                      <button
                        type="button"
                        role="switch"
                        aria-checked={rule.enabled}
                        aria-label={
                          rule.enabled
                            ? `Disable rule ${rule.name}`
                            : `Enable rule ${rule.name}`
                        }
                        disabled={!mocksEnabled || busy}
                        title={
                          !mocksEnabled
                            ? "Turn intercept on to change per-rule toggles"
                            : rule.enabled
                              ? "Disable"
                              : "Enable"
                        }
                        onClick={() => void toggleEnabled(rule)}
                        className={
                          !mocksEnabled
                            ? "mt-0.5 h-4 w-7 shrink-0 cursor-not-allowed rounded-full bg-surface-hover opacity-40"
                            : rule.enabled
                              ? "mt-0.5 h-4 w-7 shrink-0 cursor-pointer rounded-full bg-accent transition-colors duration-150"
                              : "mt-0.5 h-4 w-7 shrink-0 cursor-pointer rounded-full bg-surface-hover transition-colors duration-150"
                        }
                      >
                        <span
                          className={
                            rule.enabled
                              ? "ml-3 block h-3 w-3 rounded-full bg-card"
                              : "ml-0.5 block h-3 w-3 rounded-full bg-muted"
                          }
                        />
                      </button>
                      <button
                        type="button"
                        className="min-w-0 flex-1 cursor-pointer text-left transition-colors duration-150"
                        onClick={() => {
                          openDraft(ruleToValues(rule));
                          setStatus(null);
                        }}
                      >
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="rounded bg-surface-hover px-1.5 py-0.5 text-[10px] uppercase tracking-wide text-muted-foreground">
                            {rule.kind}
                          </span>
                          <span className="truncate text-sm font-medium text-fg">
                            {rule.name}
                          </span>
                          {rule.server ? (
                            <span className="truncate text-xs text-muted-foreground">
                              @{rule.server}
                            </span>
                          ) : null}
                        </div>
                        <p className="mt-0.5 text-xs text-muted-foreground">
                          {normalizeMode(rule.mode)}
                          {rule.delayMs ? ` · ${rule.delayMs}ms` : ""} ·{" "}
                          {matcherSummary(rule.matchArgsJson)}
                        </p>
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          setPendingDelete({ id: rule.id, name: rule.name })
                        }
                        className="mt-0.5 shrink-0 cursor-pointer rounded p-1 text-muted-foreground transition-colors duration-150 hover:bg-danger-bg hover:text-danger-fg"
                        aria-label={`Delete rule ${rule.name}`}
                        title="Delete rule"
                      >
                        <Trash2 size={14} strokeWidth={1.75} />
                      </button>
                    </div>
                  </li>
                );
              })
            )}
          </ul>

          <div className="border-t border-border px-3 py-2">
            <h3 className="mb-1 text-[10px] uppercase tracking-wider text-muted-foreground">
              From recent spans
            </h3>
            {discovered.length === 0 ? (
              <p className="text-xs text-muted-foreground">
                Run an agent with <code className="text-fg">@trace_tool</code>{" "}
                to discover tools.
              </p>
            ) : suggestedTools.length === 0 ? (
              <p className="text-xs text-muted-foreground">
                All recently seen tools already have mock rules.
              </p>
            ) : (
              <ul className="max-h-40 space-y-1 overflow-y-auto">
                {suggestedTools.map((tool) => (
                  <li key={`${tool.kind}:${tool.name}:${tool.server ?? ""}`}>
                    <button
                      type="button"
                      onClick={() => mockFromLastCall(tool)}
                      className="w-full cursor-pointer rounded px-1.5 py-1 text-left text-xs text-fg transition-colors duration-150 hover:bg-surface-hover"
                    >
                      <span className="text-muted-foreground">{tool.kind}</span>{" "}
                      {tool.name}
                      {tool.server ? (
                        <span className="text-muted-foreground"> @{tool.server}</span>
                      ) : null}
                      <span className="ml-1 text-muted-foreground">· mock from last</span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </aside>

        <section className="min-h-0 overflow-y-auto px-4 py-3">
          {!draft ? (
            <div className="flex flex-col items-start gap-3 py-10">
              <p className="text-sm text-muted-foreground">
                Select a rule to edit, or create a new one.
              </p>
              <button
                type="button"
                disabled={busy}
                onClick={startNewRule}
                className={softBtn}
              >
                New rule
              </button>
              <p className="text-xs text-muted-foreground">
                Tip: open a tool span in Traces and choose{" "}
                <span className="text-fg">Add mock</span> to prefill from a real
                call.
              </p>
            </div>
          ) : (
            <MockRuleEditor
              key={draftKey}
              initial={draft}
              startDirty={startDirty}
              busy={busy}
              onCancel={() => setDraft(null)}
              onSaved={(wasEdit) => {
                setStatus(wasEdit ? "Rule updated" : "Rule created");
                setDraft(null);
                setStartDirty(false);
                void refresh();
              }}
              onError={(message) => setError(message)}
              onClearError={() => setError(null)}
            />
          )}
        </section>
      </div>
    </div>
  );
}
