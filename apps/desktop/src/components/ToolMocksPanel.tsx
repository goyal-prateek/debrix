import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { zodResolver } from "@hookform/resolvers/zod";
import { useForm } from "react-hook-form";
import { Trash2 } from "lucide-react";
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
  { value: "fixed", label: "Fixed response" },
  { value: "error", label: "Error" },
  { value: "timeout", label: "Timeout" },
  { value: "partial", label: "Partial / incomplete" },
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

const mockRuleFormSchema = z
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

const fieldClass =
  "rounded border border-border bg-surface px-2 py-1.5 text-sm normal-case tracking-normal text-fg";
const labelClass =
  "flex flex-col gap-1 text-[10px] uppercase tracking-wider text-muted";
const monoFieldClass =
  "rounded border border-border bg-surface px-2 py-1.5 font-mono text-xs normal-case tracking-normal text-fg";

type EditorProps = {
  initial: MockRuleFormValues;
  /** Treat form as already dirty (Save enabled) — used for Observe prefill. */
  startDirty?: boolean;
  busy: boolean;
  /** When false, per-rule Enabled checkbox is locked. */
  mocksEnabled: boolean;
  onCancel: () => void;
  onSaved: (wasEdit: boolean) => void;
  onError: (message: string) => void;
};

function MockRuleEditor({
  initial,
  startDirty = false,
  busy,
  mocksEnabled,
  onCancel,
  onSaved,
  onError,
}: EditorProps) {
  const {
    register,
    handleSubmit,
    watch,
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
  const isEdit = Boolean(initial.id);
  const saving = busy || isSubmitting;
  const nameOk = name.trim().length > 0;
  const canSave = (isDirty || startDirty) && nameOk && !saving;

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
          enabled: values.enabled,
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

      <label className={labelClass}>
        Match args (JSON object · {"{}"} = any)
        <textarea
          {...register("matchArgsText")}
          rows={4}
          className={monoFieldClass}
          spellCheck={false}
        />
        {errors.matchArgsText ? (
          <span className="normal-case tracking-normal text-danger-fg">
            {errors.matchArgsText.message}
          </span>
        ) : null}
      </label>

      <label className={labelClass}>
        Mode
        <select {...register("mode")} className={fieldClass}>
          {MODES.map((m) => (
            <option key={m.value} value={m.value}>
              {m.label}
            </option>
          ))}
        </select>
      </label>

      <label className={labelClass}>
        Delay (ms, optional)
        <input
          {...register("delayMs")}
          className={fieldClass}
          placeholder="0"
          inputMode="numeric"
        />
        <span className="normal-case tracking-normal text-[11px] text-muted">
          Sleep before returning the mock result or raising the error.
        </span>
        {errors.delayMs ? (
          <span className="normal-case tracking-normal text-danger-fg">
            {errors.delayMs.message}
          </span>
        ) : null}
      </label>

      {mode === "fixed" || mode === "partial" ? (
        <label className={labelClass}>
          Result (JSON)
          <textarea
            {...register("resultText")}
            rows={5}
            className={monoFieldClass}
            spellCheck={false}
          />
          {errors.resultText ? (
            <span className="normal-case tracking-normal text-danger-fg">
              {errors.resultText.message}
            </span>
          ) : null}
        </label>
      ) : (
        <>
          <label className={labelClass}>
            Error kind
            <input {...register("errorKind")} className={fieldClass} />
          </label>
          <label className={labelClass}>
            Error message
            <input
              {...register("errorMessage")}
              className={fieldClass}
              placeholder="mocked tool timeout"
            />
          </label>
        </>
      )}

      <label
        className={
          mocksEnabled
            ? "flex items-center gap-2 text-sm text-fg"
            : "flex items-center gap-2 text-sm text-muted"
        }
        title={
          mocksEnabled
            ? undefined
            : "Turn mocks on to change per-rule enabled state"
        }
      >
        <input
          type="checkbox"
          {...register("enabled")}
          disabled={!mocksEnabled}
        />
        Enabled
        {!mocksEnabled ? (
          <span className="text-xs text-muted">(mocks paused)</span>
        ) : null}
      </label>

      <div className="flex gap-2 pt-1">
        <button
          type="submit"
          disabled={!canSave}
          className={
            canSave
              ? "cursor-pointer rounded border border-accent bg-accent/15 px-3 py-1.5 text-sm text-fg hover:bg-accent/25"
              : "cursor-not-allowed rounded border border-border bg-surface px-3 py-1.5 text-sm text-muted opacity-60"
          }
        >
          Save
        </button>
        <button
          type="button"
          onClick={onCancel}
          className="cursor-pointer rounded border border-border px-3 py-1.5 text-sm text-muted"
        >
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

  const openDraft = useCallback(
    (values: MockRuleFormValues, opts?: { startDirty?: boolean }) => {
      setDraft(values);
      setDraftKey((k) => k + 1);
      setStartDirty(Boolean(opts?.startDirty));
      setError(null);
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
    setStatus("Prefilled from Observe span — review and save");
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

  async function removeRule(id: string) {
    setBusy(true);
    try {
      await invoke("delete_mock_rule", { id });
      if (draft?.id === id) setDraft(null);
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

  return (
    <div className="flex h-full min-h-0 flex-col overflow-hidden">
      <div className="border-b border-border px-4 py-3">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <p className="min-w-0 flex-1 text-sm text-muted">
            Mock local <code className="text-fg">@trace_tool</code> and MCP{" "}
            <code className="text-fg">MockableClient</code> calls. Optional delay
            applies before any mode. SDK passthrough if Debrix is down.
          </p>
          <label className="flex shrink-0 items-center gap-2 text-sm text-fg">
            <button
              type="button"
              role="switch"
              aria-checked={mocksEnabled}
              disabled={busy}
              title={
                mocksEnabled
                  ? "Disable all mocks (keeps per-rule toggles)"
                  : "Enable mocks (restores per-rule toggles)"
              }
              onClick={() => void toggleMaster(!mocksEnabled)}
              className={
                mocksEnabled
                  ? "relative h-5 w-9 rounded-full bg-accent"
                  : "relative h-5 w-9 rounded-full bg-surface-hover"
              }
            >
              <span
                className={
                  mocksEnabled
                    ? "absolute top-0.5 left-4 block h-4 w-4 rounded-full bg-white"
                    : "absolute top-0.5 left-0.5 block h-4 w-4 rounded-full bg-muted"
                }
              />
            </button>
            <span className="text-xs">
              {mocksEnabled ? "Mocks on" : "Mocks paused"}
            </span>
          </label>
        </div>
        {!mocksEnabled ? (
          <p className="mt-2 rounded border border-border bg-surface px-2.5 py-1.5 text-xs text-muted">
            All mocks paused — per-rule enable toggles are preserved and will
            apply again when you turn mocks on.
          </p>
        ) : null}
        <div className="mt-3 flex flex-wrap gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={() => {
              openDraft(emptyValues());
              setStatus(null);
            }}
            className="cursor-pointer rounded border border-border-strong px-2.5 py-1.5 text-sm text-fg hover:border-accent"
          >
            New rule
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void refresh()}
            className="cursor-pointer rounded border border-border px-2.5 py-1.5 text-sm text-muted hover:border-border-strong"
          >
            Refresh
          </button>
        </div>
        {error ? (
          <p className="mt-2 text-sm text-danger-fg">{error}</p>
        ) : null}
        {status ? (
          <p className="mt-2 text-sm text-muted">{status}</p>
        ) : null}
      </div>

      <div className="grid min-h-0 flex-1 grid-cols-1 lg:grid-cols-[minmax(280px,1fr)_minmax(320px,1.1fr)]">
        <aside className="flex min-h-0 flex-col overflow-hidden border-r border-border bg-panel">
          <div className="border-b border-border px-3 py-2">
            <h3 className="text-[10px] uppercase tracking-wider text-muted">
              Rules ({sortedRules.length})
            </h3>
          </div>
          <ul className="min-h-0 flex-1 overflow-y-auto">
            {sortedRules.length === 0 ? (
              <li className="px-3 py-6 text-sm text-muted">
                No mock rules yet. Create one, or add a mock from a tool span in
                Observe.
              </li>
            ) : (
              sortedRules.map((rule) => (
                <li
                  key={rule.id}
                  className="border-b border-border px-3 py-2.5"
                >
                  <div className="flex items-start gap-2">
                    <button
                      type="button"
                      disabled={!mocksEnabled || busy}
                      title={
                        !mocksEnabled
                          ? "Turn mocks on to change per-rule toggles"
                          : rule.enabled
                            ? "Disable"
                            : "Enable"
                      }
                      onClick={() => void toggleEnabled(rule)}
                      className={
                        !mocksEnabled
                          ? "mt-0.5 h-4 w-7 shrink-0 cursor-not-allowed rounded-full bg-surface-hover opacity-40"
                          : rule.enabled
                            ? "mt-0.5 h-4 w-7 shrink-0 rounded-full bg-accent"
                            : "mt-0.5 h-4 w-7 shrink-0 rounded-full bg-surface-hover"
                      }
                    >
                      <span
                        className={
                          rule.enabled
                            ? "ml-3 block h-3 w-3 rounded-full bg-white"
                            : "ml-0.5 block h-3 w-3 rounded-full bg-muted"
                        }
                      />
                    </button>
                    <button
                      type="button"
                      className="min-w-0 flex-1 text-left"
                      onClick={() => {
                        openDraft(ruleToValues(rule));
                        setStatus(null);
                      }}
                    >
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="rounded bg-surface-hover px-1.5 py-0.5 text-[10px] uppercase tracking-wide text-muted">
                          {rule.kind}
                        </span>
                        <span className="truncate text-sm font-medium text-fg">
                          {rule.name}
                        </span>
                        {rule.server ? (
                          <span className="truncate text-xs text-muted">
                            @{rule.server}
                          </span>
                        ) : null}
                      </div>
                      <p className="mt-0.5 text-xs text-muted">
                        {normalizeMode(rule.mode)}
                        {rule.delayMs ? ` · ${rule.delayMs}ms` : ""} ·{" "}
                        {matcherSummary(rule.matchArgsJson)}
                      </p>
                    </button>
                    <button
                      type="button"
                      onClick={() => void removeRule(rule.id)}
                      className="mt-0.5 shrink-0 rounded p-1 text-muted hover:bg-danger-bg hover:text-danger-fg"
                      aria-label={`Delete rule ${rule.name}`}
                      title="Delete rule"
                    >
                      <Trash2 size={14} strokeWidth={1.75} />
                    </button>
                  </div>
                </li>
              ))
            )}
          </ul>

          <div className="border-t border-border px-3 py-2">
            <h3 className="mb-1 text-[10px] uppercase tracking-wider text-muted">
              From recent spans
            </h3>
            {discovered.length === 0 ? (
              <p className="text-xs text-muted">
                Run an agent with <code>@trace_tool</code> to discover tools.
              </p>
            ) : suggestedTools.length === 0 ? (
              <p className="text-xs text-muted">
                All recently seen tools already have mock rules.
              </p>
            ) : (
              <ul className="max-h-40 space-y-1 overflow-y-auto">
                {suggestedTools.map((tool) => (
                  <li key={`${tool.kind}:${tool.name}:${tool.server ?? ""}`}>
                    <button
                      type="button"
                      onClick={() => mockFromLastCall(tool)}
                      className="w-full rounded px-1.5 py-1 text-left text-xs text-fg hover:bg-surface-hover"
                    >
                      <span className="text-muted">{tool.kind}</span>{" "}
                      {tool.name}
                      {tool.server ? (
                        <span className="text-muted"> @{tool.server}</span>
                      ) : null}
                      <span className="ml-1 text-muted">· mock from last</span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </aside>

        <section className="min-h-0 overflow-y-auto px-4 py-3">
          {!draft ? (
            <div className="py-10 text-sm text-muted">
              Select a rule to edit, or create a new one. Local tools need{" "}
              <code className="text-fg">@trace_tool</code>; MCP tools need{" "}
              <code className="text-fg">debrix.mcp.MockableClient</code>.
            </div>
          ) : (
            <MockRuleEditor
              key={draftKey}
              initial={draft}
              startDirty={startDirty}
              busy={busy}
              mocksEnabled={mocksEnabled}
              onCancel={() => setDraft(null)}
              onSaved={(wasEdit) => {
                setStatus(wasEdit ? "Rule updated" : "Rule created");
                setDraft(null);
                setStartDirty(false);
                void refresh();
              }}
              onError={(message) => setError(message)}
            />
          )}
        </section>
      </div>
    </div>
  );
}
