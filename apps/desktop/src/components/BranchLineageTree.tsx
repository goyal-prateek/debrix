import {
  ChevronDown,
  ChevronRight,
  Focus,
  GitBranch,
  Minus,
  Plus,
} from "lucide-react";
import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
} from "react";
import {
  buildLineage,
  expandSelectedLineage,
  navigateLineageTree,
  ORIGINAL_LINEAGE_ID,
  type LineageId,
} from "../lib/branchLineage";
import type {
  BranchAttemptStatus,
  BranchGraph,
  BranchProvenance,
} from "../lib/types";
import { Badge } from "./ui/Badge";
import { Button } from "./ui/Button";

type Props = {
  graph: BranchGraph;
  selectedId: LineageId;
  activeBranchId: string | null;
  compact: boolean;
  onSelect: (id: LineageId, hasChildren: boolean) => void;
};

function statusLabel(status: BranchAttemptStatus | undefined): string {
  if (!status) return "Draft";
  return {
    armed: "Armed",
    replaying: "Replaying",
    waiting: "Paused",
    running_live: "Running Live",
    completed: "Completed",
    cancelled: "Cancelled",
    failed: "Failed",
  }[status];
}

function statusTone(
  status: BranchAttemptStatus | undefined,
): "neutral" | "recorded" | "live" | "failed" | "warning" {
  if (status === "running_live") return "live";
  if (status === "failed") return "failed";
  if (status === "armed" || status === "replaying" || status === "waiting") {
    return "warning";
  }
  if (status === "completed") return "recorded";
  return "neutral";
}

function provenanceLabel(provenance: BranchProvenance | null): string {
  if (provenance === "edited") return "Edited → Live";
  if (provenance === "recorded") return "Recorded → Live";
  return "No decision";
}

function provenanceTone(
  provenance: BranchProvenance | null,
): "neutral" | "recorded" | "edited" {
  if (provenance === "edited") return "edited";
  if (provenance === "recorded") return "recorded";
  return "neutral";
}

export function BranchLineageTree({
  graph,
  selectedId,
  activeBranchId,
  compact,
  onSelect,
}: Props) {
  const model = useMemo(() => buildLineage(graph), [graph]);
  const [expanded, setExpanded] = useState<Set<LineageId>>(
    () => new Set([ORIGINAL_LINEAGE_ID]),
  );
  const [focusId, setFocusId] = useState<LineageId>(selectedId);
  const [zoom, setZoom] = useState(1);
  const refs = useRef(new Map<LineageId, HTMLLIElement>());

  useEffect(() => {
    setExpanded((value) =>
      expandSelectedLineage(model, value, selectedId),
    );
    setFocusId(selectedId);
  }, [model, selectedId]);

  useEffect(() => {
    if (!activeBranchId || !model.nodes.has(activeBranchId as LineageId)) return;
    setExpanded((value) =>
      expandSelectedLineage(
        model,
        value,
        activeBranchId as LineageId,
      ),
    );
  }, [activeBranchId, model]);

  const move = (
    event: KeyboardEvent<HTMLLIElement>,
    id: LineageId,
  ) => {
    event.stopPropagation();
    if (
      ![
        "ArrowUp",
        "ArrowDown",
        "ArrowLeft",
        "ArrowRight",
        "Home",
        "End",
      ].includes(event.key)
    ) {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        onSelect(id, (model.nodes.get(id)?.children.length ?? 0) > 0);
      }
      return;
    }
    event.preventDefault();
    const result = navigateLineageTree(
      model,
      expanded,
      id,
      event.key as
        | "ArrowUp"
        | "ArrowDown"
        | "ArrowLeft"
        | "ArrowRight"
        | "Home"
        | "End",
    );
    setExpanded(result.expanded);
    setFocusId(result.focusId);
    refs.current.get(result.focusId)?.focus();
  };

  const renderNode = (id: LineageId) => {
    const node = model.nodes.get(id)!;
    const branch = node.graphNode?.branch;
    const attempt = node.graphNode?.latestAttempt;
    const hasChildren = node.children.length > 0;
    const isExpanded = expanded.has(id);
    const selected = id === selectedId;
    const active = branch?.id === activeBranchId;
    const label =
      id === ORIGINAL_LINEAGE_ID ? "Original evidence" : branch!.title;
    const parent = node.parentId ? model.nodes.get(node.parentId) : null;
    const position = parent ? parent.children.indexOf(id) + 1 : 1;
    const setSize = parent?.children.length ?? 1;

    return (
      <li
        key={id}
        ref={(element) => {
          if (element) refs.current.set(id, element);
          else refs.current.delete(id);
        }}
        role="treeitem"
        aria-level={node.level}
        aria-posinset={position}
        aria-setsize={setSize}
        aria-selected={selected}
        aria-expanded={hasChildren ? isExpanded : undefined}
        tabIndex={focusId === id ? 0 : -1}
        onFocus={() => setFocusId(id)}
        onClick={(event) => {
          event.stopPropagation();
          onSelect(id, hasChildren);
        }}
        onKeyDown={(event) => move(event, id)}
        className="group/treeitem cursor-pointer rounded-md outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
        aria-label={`${label}, ${id === ORIGINAL_LINEAGE_ID ? "Recorded immutable root" : statusLabel(attempt?.status)}, level ${node.level}`}
      >
        <div className={compact ? "relative" : "flex items-start"}>
          {id !== ORIGINAL_LINEAGE_ID ? (
            <div
              className={
                compact
                  ? "mb-1 ml-3 flex items-center gap-1.5"
                  : "mr-2 mt-7 flex w-28 shrink-0 items-center gap-1.5"
              }
              aria-hidden
            >
              <span className="h-px min-w-3 flex-1 bg-border-strong" />
              <Badge
                tone={provenanceTone(
                  node.graphNode?.latestProvenance ?? null,
                )}
                className="shrink-0 whitespace-nowrap px-1.5 text-[9px]"
              >
                {provenanceLabel(
                  node.graphNode?.latestProvenance ?? null,
                )}
              </Badge>
            </div>
          ) : null}
          <div
            className={`w-full rounded-md border p-3 transition-colors duration-150 motion-reduce:transition-none ${
              selected
                ? "border-ring bg-surface-active shadow-low"
                : active
                  ? "border-live/45 bg-live/5"
                  : "border-border bg-panel hover:border-border-hover hover:bg-surface-hover"
            } ${compact ? "" : "shrink-0"}`}
            style={compact ? undefined : { width: "15rem" }}
          >
            <div className="flex items-start gap-2">
              <span
                className={
                  id === ORIGINAL_LINEAGE_ID
                    ? "mt-0.5 rounded bg-recorded p-1 text-recorded-foreground"
                    : "mt-0.5 rounded bg-muted p-1 text-muted-foreground"
                }
              >
                {id === ORIGINAL_LINEAGE_ID ? (
                  <Focus size={13} aria-hidden />
                ) : (
                  <GitBranch size={13} aria-hidden />
                )}
              </span>
              <div className="min-w-0 flex-1">
                <div className="flex items-start justify-between gap-2">
                  <p className="truncate text-xs font-semibold text-fg">
                    {label}
                  </p>
                  {hasChildren ? (
                    <span
                      aria-hidden
                      title={`${isExpanded ? "Collapse" : "Expand"} ${label}`}
                      onClick={(event) => {
                        event.stopPropagation();
                        setExpanded((value) => {
                          const next = new Set(value);
                          if (next.has(id)) next.delete(id);
                          else next.add(id);
                          return next;
                        });
                      }}
                      className="rounded p-0.5 text-muted-foreground hover:bg-surface-hover hover:text-fg"
                    >
                      {isExpanded ? (
                        <ChevronDown size={14} aria-hidden />
                      ) : (
                        <ChevronRight size={14} aria-hidden />
                      )}
                    </span>
                  ) : null}
                </div>
                <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
                  {id === ORIGINAL_LINEAGE_ID ? (
                    <Badge tone="recorded">Recorded</Badge>
                  ) : (
                    <Badge tone={statusTone(attempt?.status)}>
                      {statusLabel(attempt?.status)}
                    </Badge>
                  )}
                  {branch ? (
                    <Badge
                      tone={
                        branch.interventionMode === "compound"
                          ? "warning"
                          : "edited"
                      }
                    >
                      {branch.interventionMode === "compound"
                        ? "Compound"
                        : "Controlled"}{" "}
                      · {branch.interventionCount}{" "}
                      {branch.interventionCount === 1
                        ? "intervention"
                        : "interventions"}
                    </Badge>
                  ) : null}
                  {branch?.skippedBoundaryCount ? (
                    <Badge tone="neutral">
                      {branch.skippedBoundaryCount} skipped
                    </Badge>
                  ) : null}
                  {active ? <Badge tone="live">Active</Badge> : null}
                  {node.graphNode?.latestAssessment ? (
                    <Badge
                      tone={
                        node.graphNode.latestAssessment.value === "failed"
                          ? "failed"
                          : node.graphNode.latestAssessment.value ===
                              "inconclusive"
                            ? "warning"
                            : node.graphNode.latestAssessment.value ===
                                "diagnostic_pass"
                              ? "recorded"
                              : "neutral"
                      }
                    >
                      {node.graphNode.latestAssessment.value.replace(/_/g, " ")}
                    </Badge>
                  ) : null}
                  {node.graphNode?.findingCount ? (
                    <Badge tone="neutral">
                      {node.graphNode.findingCount}{" "}
                      {node.graphNode.findingCount === 1
                        ? "finding"
                        : "findings"}
                    </Badge>
                  ) : null}
                  {node.orphaned ? <Badge tone="failed">Parent missing</Badge> : null}
                </div>
                {branch ? (
                  <p className="mt-2 line-clamp-2 text-[10px] leading-4 text-muted-foreground">
                    {branch.hypothesis}
                  </p>
                ) : (
                  <p className="mt-2 text-[10px] leading-4 text-muted-foreground">
                    Immutable Failure snapshot
                  </p>
                )}
              </div>
            </div>
          </div>
        </div>
        {hasChildren && isExpanded ? (
          <ul
            role="group"
            className={
              compact
                ? "ml-4 mt-2 space-y-2 border-l border-border pl-2"
                : "ml-[16.5rem] mt-2 space-y-2 border-l border-border-strong pl-4"
            }
          >
            {node.children.map(renderNode)}
          </ul>
        ) : null}
      </li>
    );
  };

  return (
    <section
      className="flex h-full min-h-0 flex-col rounded-lg border border-border bg-bg"
      aria-labelledby="branch-lineage-heading"
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border bg-panel px-3 py-2">
        <div>
          <h2 id="branch-lineage-heading" className="text-xs font-semibold text-fg">
            Experiment lineage
          </h2>
          <p className="mt-0.5 text-[10px] text-muted-foreground">
            Original root · {graph.nodes.length}{" "}
            {graph.nodes.length === 1 ? "branch" : "branches"}
          </p>
        </div>
        {!compact ? (
          <div className="flex items-center gap-1" aria-label="Graph zoom controls">
            <Button
              size="icon"
              variant="ghost"
              aria-label="Zoom out"
              disabled={zoom <= 0.7}
              onClick={() =>
                setZoom((value) => Math.max(0.7, value - 0.1))
              }
            >
              <Minus size={13} aria-hidden />
            </Button>
            <span className="w-10 text-center font-mono text-[10px] text-muted-foreground">
              {Math.round(zoom * 100)}%
            </span>
            <Button
              size="icon"
              variant="ghost"
              aria-label="Zoom in"
              disabled={zoom >= 1.2}
              onClick={() =>
                setZoom((value) => Math.min(1.2, value + 0.1))
              }
            >
              <Plus size={13} aria-hidden />
            </Button>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => setZoom(1)}
            >
              Reset
            </Button>
          </div>
        ) : null}
      </div>
      <div className="min-h-0 flex-1 overflow-auto p-3">
        <ul
          role="tree"
          aria-label="Controlled branch lineage"
          className={compact ? "space-y-2" : "min-w-max space-y-2"}
          style={
            compact
              ? undefined
              : ({ zoom, transformOrigin: "top left" } as CSSProperties)
          }
        >
          {renderNode(model.rootId)}
        </ul>
      </div>
    </section>
  );
}
