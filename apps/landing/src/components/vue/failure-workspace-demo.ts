export type ExperimentTone = 'failed' | 'diagnostic' | 'verified'
export type EvidenceSource = 'Recorded' | 'Edited' | 'Live' | 'Failed' | 'Passed'

export interface EvidencePair {
  label: string
  original: string
  branch?: string
  originalLabel?: string
  branchLabel?: string
}

export interface ProvenanceItem {
  label: string
  source: EvidenceSource
  detail?: string
}

export interface ResultItem {
  label: string
  value: string
  tone: 'failed' | 'passed' | 'neutral'
}

export interface RegressionSummary {
  name: string
  source: string
  result: string
}

export interface InvestigationExperiment {
  id: string
  code: string
  railLabel: string
  title: string
  status: string
  tone: ExperimentTone
  hypothesisLabel: string
  hypothesis: string
  pairs: readonly EvidencePair[]
  provenance: readonly ProvenanceItem[]
  results: readonly ResultItem[]
  finding: string
  nextFocus: string
  regression?: RegressionSummary
}

export const outcomeContract = 'destinations.length >= 1'

export const investigationExperiments: readonly InvestigationExperiment[] = [
  {
    id: 'original',
    code: 'Original',
    railLabel: 'Observed failure',
    title: 'Freeze the failed execution',
    status: 'Failed',
    tone: 'failed',
    hypothesisLabel: 'Starting point',
    hypothesis:
      'Capture the completed run and its violated expectation without assigning a root cause.',
    pairs: [
      { label: 'Prompt', original: 'Plan a weekend in France.' },
      {
        label: 'Tool call',
        original: 'search_places({ query: "France" })',
      },
      { label: 'Tool result', original: '[]' },
      { label: 'Final response', original: 'No destinations found.' },
    ],
    provenance: [
      { label: 'Prompt', source: 'Recorded' },
      { label: 'Tool arguments', source: 'Recorded' },
      { label: 'Tool result', source: 'Recorded' },
      { label: 'Final response', source: 'Recorded' },
      {
        label: 'Outcome contract',
        source: 'Failed',
        detail: 'deterministic assertion',
      },
    ],
    results: [
      { label: 'Expected', value: '≥ 1 destination', tone: 'neutral' },
      { label: 'Observed', value: '0 destinations', tone: 'failed' },
    ],
    finding:
      'The run completed, but its outcome violated the product expectation. The evidence says what happened—not why.',
    nextFocus:
      'Reproduce this baseline, then change one boundary at a time.',
  },
  {
    id: 'branch-result',
    code: 'Branch B1',
    railLabel: 'Valid result override',
    title: 'Test the downstream path',
    status: 'Diagnostic pass',
    tone: 'diagnostic',
    hypothesisLabel: 'Hypothesis',
    hypothesis:
      'The downstream planner may work if it receives valid destination data.',
    pairs: [
      {
        label: 'Tool result',
        original: '[]',
        branch: '["Paris"]',
        originalLabel: 'Recorded',
        branchLabel: 'Temporary override',
      },
      {
        label: 'Final response',
        original: 'No destinations found.',
        branch: 'Paris itinerary ready.',
        originalLabel: 'Original',
        branchLabel: 'Live continuation',
      },
    ],
    provenance: [
      { label: 'Prompt', source: 'Recorded' },
      { label: 'Tool arguments', source: 'Recorded' },
      { label: 'Tool result', source: 'Edited' },
      { label: 'Final response', source: 'Live' },
      {
        label: 'Outcome contract',
        source: 'Passed',
        detail: 'deterministic assertion',
      },
    ],
    results: [
      { label: 'Original', value: 'Failed', tone: 'failed' },
      { label: 'Branch B1', value: 'Passed', tone: 'passed' },
    ],
    finding:
      'The downstream planner can produce a valid itinerary when it receives destination data.',
    nextFocus:
      'Test whether the real tool can return valid data when given a stricter argument.',
  },
  {
    id: 'branch-arguments',
    code: 'Branch B2',
    railLabel: 'Correct tool arguments',
    title: 'Test the tool boundary',
    status: 'Diagnostic pass',
    tone: 'diagnostic',
    hypothesisLabel: 'Hypothesis',
    hypothesis:
      'The tool works, but the original call used the wrong argument contract.',
    pairs: [
      {
        label: 'Tool arguments',
        original: '{ query: "France" }',
        branch: '{ country_code: "FR" }',
        originalLabel: 'Original',
        branchLabel: 'Controlled branch',
      },
      {
        label: 'Tool result',
        original: '[]',
        branch: '["Paris"]',
        originalLabel: 'Recorded',
        branchLabel: 'Live tool',
      },
    ],
    provenance: [
      { label: 'Prompt', source: 'Recorded' },
      { label: 'Tool arguments', source: 'Edited' },
      { label: 'Tool result', source: 'Live' },
      { label: 'Final response', source: 'Live' },
      {
        label: 'Outcome contract',
        source: 'Passed',
        detail: 'deterministic assertion',
      },
    ],
    results: [
      { label: 'Original arguments', value: '0 / 3 passed', tone: 'failed' },
      { label: 'Corrected arguments', value: '3 / 3 passed', tone: 'passed' },
    ],
    finding:
      'The live tool consistently returns valid data with country_code. The fault boundary has moved to the contract or the code, prompt, or state that formed the original call.',
    nextFocus:
      'Change the production tool contract, then rerun the original scenario without overrides.',
  },
  {
    id: 'verified-fix',
    code: 'Fix v1',
    railLabel: 'Require country_code',
    title: 'Verify the production change',
    status: 'Verified',
    tone: 'verified',
    hypothesisLabel: 'Production change',
    hypothesis:
      'A required country_code contract should make the agent form the correct call without intervention.',
    pairs: [
      {
        label: 'Tool schema',
        original: 'query?: string',
        branch: 'country_code: string',
        originalLabel: 'Before',
        branchLabel: 'After',
      },
      {
        label: 'Agent call',
        original: '{ query: "France" }',
        branch: '{ country_code: "FR" }',
        originalLabel: 'Failed run',
        branchLabel: 'Real rerun',
      },
    ],
    provenance: [
      { label: 'Prompt', source: 'Live' },
      { label: 'Tool arguments', source: 'Live' },
      { label: 'Tool result', source: 'Live' },
      { label: 'Final response', source: 'Live' },
      {
        label: 'Outcome contract',
        source: 'Passed',
        detail: 'no overrides',
      },
    ],
    results: [
      { label: 'No-override runs', value: '3 / 3 passed', tone: 'passed' },
      { label: 'Exploratory overrides', value: 'None', tone: 'neutral' },
    ],
    finding:
      'The schema change makes the original scenario pass through the real agent with no exploratory overrides.',
    nextFocus:
      'Keep the verified scenario as a rerunnable regression tied to Failure #42.',
    regression: {
      name: 'destination_suggestions_not_empty',
      source: 'Verified no-override run',
      result: 'Passed',
    },
  },
] as const
