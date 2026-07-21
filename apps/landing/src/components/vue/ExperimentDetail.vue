<script setup lang="ts">
import type {
  EvidenceSource,
  InvestigationExperiment,
} from './failure-workspace-demo'
import RecordedEvidenceList from './RecordedEvidenceList.vue'

defineProps<{
  experiment: InvestigationExperiment
  active: boolean
}>()

function statusClass(tone: InvestigationExperiment['tone']) {
  if (tone === 'failed') return 'border-danger-border bg-danger-bg text-danger-fg'
  if (tone === 'verified') return 'border-verify/40 bg-success-bg text-success-fg'
  return 'border-warning-border bg-diagnostic text-diagnostic-foreground'
}

function sourceClass(source: EvidenceSource) {
  if (source === 'Failed') return 'text-danger-fg'
  if (source === 'Passed') return 'text-success-fg'
  if (source === 'Live') return 'text-live-foreground'
  if (source === 'Edited') return 'text-edited-foreground'
  return 'text-recorded-foreground'
}

function resultClass(tone: InvestigationExperiment['results'][number]['tone']) {
  if (tone === 'failed') return 'text-danger-fg'
  if (tone === 'passed') return 'text-success-fg'
  return 'text-foreground'
}

function branchSurface(label?: string) {
  if (label?.toLowerCase().includes('live') || label?.toLowerCase().includes('rerun')) {
    return 'bg-live/10'
  }
  return 'bg-edited'
}

function branchLabel(label?: string) {
  if (label?.toLowerCase().includes('live') || label?.toLowerCase().includes('rerun')) {
    return 'text-live-foreground'
  }
  return 'text-edited-foreground'
}
</script>

<template>
  <section
    :id="`experiment-panel-${experiment.id}`"
    role="tabpanel"
    :aria-labelledby="`experiment-tab-${experiment.id}`"
    :aria-hidden="active ? undefined : 'true'"
    :inert="!active"
    class="min-w-0 p-4 sm:p-5 md:col-start-1 md:row-start-1"
    :class="active ? 'block md:visible' : 'hidden md:block md:pointer-events-none md:invisible'"
    :tabindex="active ? 0 : -1"
  >
    <div class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="min-w-0">
        <p class="font-mono text-[11px] tracking-wide text-muted-foreground uppercase">
          {{ experiment.code }}
        </p>
        <h3 class="mt-1 font-display text-lg font-semibold tracking-tight text-foreground">
          {{ experiment.title }}
        </h3>
      </div>
      <span
        class="w-fit shrink-0 border px-2.5 py-1 font-mono text-[10px]"
        :class="statusClass(experiment.tone)"
      >
        {{ experiment.status }}
        <template v-if="experiment.tone === 'diagnostic'"> · not fixed</template>
      </span>
    </div>

    <div class="mt-4 border-l-2 border-verify/45 pl-3">
      <p class="font-mono text-[10px] tracking-wide text-muted-foreground uppercase">
        {{ experiment.hypothesisLabel }}
      </p>
      <p class="mt-1 text-sm leading-relaxed text-foreground/90">
        {{ experiment.hypothesis }}
      </p>
    </div>

    <RecordedEvidenceList
      v-if="experiment.pairs.length > 2"
      :experiment-id="experiment.id"
      :pairs="experiment.pairs"
    />

    <div v-else class="mt-5 grid gap-3">
      <div
        v-for="pair in experiment.pairs"
        :key="pair.label"
        class="border border-border bg-background"
      >
        <p class="border-b border-border px-3 py-2 font-mono text-[10px] tracking-wide text-muted-foreground uppercase">
          {{ pair.label }}
        </p>
        <div :class="pair.branch ? 'grid sm:grid-cols-2' : ''">
          <div class="min-w-0 p-3" :class="pair.branch ? 'border-b border-border sm:border-r sm:border-b-0' : ''">
            <p class="font-mono text-[10px] text-muted-foreground">
              {{ pair.originalLabel ?? 'Recorded' }}
            </p>
            <pre class="mt-2 overflow-x-auto whitespace-pre-wrap break-words font-mono text-xs leading-relaxed text-foreground"><code>{{ pair.original }}</code></pre>
          </div>
          <div v-if="pair.branch" class="min-w-0 p-3" :class="branchSurface(pair.branchLabel)">
            <p class="font-mono text-[10px]" :class="branchLabel(pair.branchLabel)">
              {{ pair.branchLabel ?? 'Branch' }}
            </p>
            <pre class="mt-2 overflow-x-auto whitespace-pre-wrap break-words font-mono text-xs leading-relaxed text-foreground"><code>{{ pair.branch }}</code></pre>
          </div>
        </div>
      </div>
    </div>

    <div class="mt-5">
      <p class="font-mono text-[10px] tracking-wide text-muted-foreground uppercase">
        Execution provenance
      </p>
      <dl class="mt-2 grid grid-cols-2 gap-px border border-border bg-border sm:grid-cols-3">
        <div
          v-for="item in experiment.provenance"
          :key="item.label"
          class="min-w-0 bg-background p-2.5"
        >
          <dt class="text-[11px] leading-snug text-muted-foreground">{{ item.label }}</dt>
          <dd class="mt-1 font-mono text-[10px]" :class="sourceClass(item.source)">
            {{ item.source }}
            <span v-if="item.detail" class="block text-muted-foreground">{{ item.detail }}</span>
          </dd>
        </div>
      </dl>
    </div>

    <dl class="mt-4 grid grid-cols-2 gap-px border border-border bg-border">
      <div v-for="result in experiment.results" :key="result.label" class="bg-background p-3">
        <dt class="text-[11px] text-muted-foreground">{{ result.label }}</dt>
        <dd class="mt-1 text-xs font-medium" :class="resultClass(result.tone)">
          {{ result.value }}
        </dd>
      </div>
    </dl>

    <div class="mt-5 border-y border-border py-4">
      <p class="font-mono text-[10px] tracking-wide text-muted-foreground uppercase">
        Bounded finding
      </p>
      <p class="mt-2 text-sm leading-relaxed text-foreground">
        {{ experiment.finding }}
      </p>
      <p class="mt-2 text-xs leading-relaxed text-muted-foreground">
        <span class="font-medium text-foreground/80">Next focus:</span>
        {{ experiment.nextFocus }}
      </p>
    </div>

    <div v-if="experiment.regression" class="mt-5 border border-verify/35 bg-success-bg p-3">
      <div class="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
        <div class="min-w-0">
          <p class="font-mono text-[10px] tracking-wide text-verify uppercase">
            Regression · no overrides
          </p>
          <p class="mt-1 break-words font-display text-base font-semibold tracking-tight text-foreground">
            {{ experiment.regression.name }}
          </p>
        </div>
        <span class="w-fit shrink-0 bg-verify px-2.5 py-1 font-mono text-[10px] text-verify-foreground">
          {{ experiment.regression.result }}
        </span>
      </div>
      <p class="mt-2 text-xs leading-relaxed text-muted-foreground">
        Source: {{ experiment.regression.source }}. The production change—not either
        diagnostic branch—is now verified and protected.
      </p>
    </div>
  </section>
</template>
