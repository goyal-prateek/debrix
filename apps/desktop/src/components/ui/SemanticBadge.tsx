import type { EvidenceProvenance, SemanticStatus } from "../../lib/presentation";
import {
  EVIDENCE_PROVENANCE_LABELS,
  SEMANTIC_STATUS_LABELS,
} from "../../lib/presentation";
import { Badge } from "./Badge";

export function SemanticStatusBadge({ status }: { status: SemanticStatus }) {
  const tone =
    status === "failed"
      ? "failed"
      : status === "verified"
        ? "verified"
        : status === "diagnostic-pass"
          ? "edited"
          : "neutral";
  return <Badge tone={tone}>{SEMANTIC_STATUS_LABELS[status]}</Badge>;
}
export function ProvenanceBadge({
  provenance,
}: {
  provenance: EvidenceProvenance;
}) {
  return (
    <Badge tone={provenance}>
      {EVIDENCE_PROVENANCE_LABELS[provenance]}
    </Badge>
  );
}
