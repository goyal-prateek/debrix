<script setup lang="ts">
import { nextTick, ref } from 'vue'
import type { InvestigationExperiment } from './failure-workspace-demo'

const props = defineProps<{
  experiments: readonly InvestigationExperiment[]
  activeIndex: number
}>()

const emit = defineEmits<{
  select: [index: number]
}>()

const tabRefs = ref<HTMLButtonElement[]>([])

function setTabRef(element: unknown, index: number) {
  if (element instanceof HTMLButtonElement) tabRefs.value[index] = element
}

function select(index: number, moveFocus = false) {
  emit('select', index)
  if (moveFocus) void nextTick(() => tabRefs.value[index]?.focus())
}

function onKeydown(event: KeyboardEvent, index: number) {
  let nextIndex: number | null = null
  if (event.key === 'ArrowRight' || event.key === 'ArrowDown') {
    nextIndex = (index + 1) % props.experiments.length
  }
  if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') {
    nextIndex = (index - 1 + props.experiments.length) % props.experiments.length
  }
  if (event.key === 'Home') nextIndex = 0
  if (event.key === 'End') nextIndex = props.experiments.length - 1
  if (nextIndex === null) return
  event.preventDefault()
  select(nextIndex, true)
}

function statusClass(tone: InvestigationExperiment['tone']) {
  if (tone === 'failed') return 'text-destructive'
  if (tone === 'verified') return 'text-verify'
  return 'text-foreground/75'
}
</script>

<template>
  <div class="border-b border-border bg-muted/25 p-3 md:border-r md:border-b-0 md:p-4">
    <p class="font-mono text-[11px] tracking-wide text-muted-foreground uppercase">
      Investigation
    </p>

    <div
      role="tablist"
      aria-label="Investigation experiments"
      aria-orientation="vertical"
      class="mt-3 grid grid-cols-2 gap-2 md:grid-cols-1"
    >
      <button
        v-for="(experiment, index) in experiments"
        :id="`experiment-tab-${experiment.id}`"
        :key="experiment.id"
        :ref="(element) => setTabRef(element, index)"
        type="button"
        role="tab"
        :aria-selected="activeIndex === index"
        :aria-controls="`experiment-panel-${experiment.id}`"
        :tabindex="activeIndex === index ? 0 : -1"
        class="relative min-h-14 cursor-pointer border border-border px-3 py-2.5 text-left transition-colors duration-150 focus-visible:z-10 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-verify"
        :class="activeIndex === index ? 'bg-background' : 'bg-transparent hover:bg-background/70'"
        @click="select(index)"
        @keydown="onKeydown($event, index)"
      >
        <span
          class="absolute inset-y-0 left-0 w-0.5"
          :class="activeIndex === index ? 'bg-verify' : 'bg-transparent'"
          aria-hidden="true"
        />
        <span class="block font-mono text-[10px] tracking-wide text-muted-foreground uppercase">
          {{ experiment.code }}
        </span>
        <span class="mt-0.5 block text-xs font-medium leading-snug text-foreground">
          {{ experiment.railLabel }}
        </span>
        <span class="mt-1 block font-mono text-[10px]" :class="statusClass(experiment.tone)">
          {{ experiment.status }}
        </span>
      </button>
    </div>

    <div class="mt-3 ml-4 border-l border-verify/40 pl-3 md:ml-5" aria-label="Saved regression">
      <p class="font-mono text-[10px] tracking-wide text-verify uppercase">Regression</p>
      <p class="mt-1 break-words text-[11px] leading-snug text-foreground/80">
        destination_suggestions_not_empty
      </p>
      <p class="mt-1 font-mono text-[10px] text-verify">Passing</p>
    </div>
  </div>
</template>
