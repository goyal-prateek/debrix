<script setup lang="ts">
import { computed, ref } from 'vue'
import ExperimentDetail from './ExperimentDetail.vue'
import InvestigationRail from './InvestigationRail.vue'
import {
  investigationExperiments,
  outcomeContract,
} from './failure-workspace-demo'

const activeIndex = ref(2)
const activeExperiment = computed(() => investigationExperiments[activeIndex.value])
const workspaceStatus = computed(() =>
  activeExperiment.value.tone === 'verified' ? 'Verified' : 'Investigating',
)

function selectExperiment(index: number) {
  activeIndex.value = index
}
</script>

<template>
  <div class="min-w-0 overflow-hidden rounded-lg border border-border bg-card shadow-sm">
    <div class="flex flex-col gap-3 border-b border-border px-4 py-3 sm:flex-row sm:items-start sm:justify-between sm:px-5">
      <div class="min-w-0">
        <p class="font-display text-sm font-semibold tracking-tight text-foreground">
          Empty destination suggestions
        </p>
        <p class="mt-0.5 font-mono text-[10px] text-muted-foreground">
          Failure #42 · travel-agent
        </p>
      </div>
      <span
        class="w-fit shrink-0 border px-2.5 py-1 font-mono text-[10px]"
        :class="workspaceStatus === 'Verified'
          ? 'border-verify/35 bg-accent text-verify'
          : 'border-destructive/30 bg-destructive/10 text-destructive'"
      >
        {{ workspaceStatus }}
      </span>
    </div>

    <div class="flex flex-col gap-1 border-b border-border bg-muted/20 px-4 py-3 sm:flex-row sm:items-center sm:justify-between sm:px-5">
      <span class="font-mono text-[10px] tracking-wide text-muted-foreground uppercase">
        Outcome contract
      </span>
      <code class="break-all font-mono text-xs text-foreground">{{ outcomeContract }}</code>
    </div>

    <div class="min-w-0 md:grid md:grid-cols-[13rem_minmax(0,1fr)]">
      <InvestigationRail
        :experiments="investigationExperiments"
        :active-index="activeIndex"
        @select="selectExperiment"
      />
      <div class="min-w-0 md:grid">
        <ExperimentDetail
          v-for="(experiment, index) in investigationExperiments"
          :key="experiment.id"
          :experiment="experiment"
          :active="activeIndex === index"
        />
      </div>
    </div>
  </div>
</template>
