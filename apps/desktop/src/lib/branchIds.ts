import type { BranchId } from "./types";

export type OccurrenceId = `occurrence_${string}`;

const BRANCH_ID_RE = /^branch_[0-9a-hjkmnp-tv-z]{26}$/;
const OCCURRENCE_ID_RE = /^occurrence_[0-9a-hjkmnp-tv-z]{26}$/;

export function isBranchId(value: string): value is BranchId {
  return BRANCH_ID_RE.test(value);
}

export function isOccurrenceId(value: string): value is OccurrenceId {
  return OCCURRENCE_ID_RE.test(value);
}
