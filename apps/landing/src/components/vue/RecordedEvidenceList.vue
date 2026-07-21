<script setup lang="ts">
import type { EvidencePair } from "./failure-workspace-demo";

defineProps<{
  experimentId: string;
  pairs: readonly EvidencePair[];
}>();
</script>

<template>
  <div
    class="mt-5 flex flex-col gap-2"
    :aria-label="`Recorded evidence for ${experimentId}`"
  >
    <div
      v-for="pair in pairs"
      :key="pair.label"
      class="flex min-h-14 items-start justify-between gap-4 border border-border bg-background px-3 py-3"
    >
      <div class="min-w-0">
        <p
          class="font-mono text-[10px] tracking-wide text-muted-foreground uppercase"
        >
          {{ pair.label }}
        </p>
        <pre
          class="mt-1.5 overflow-x-auto whitespace-pre-wrap break-words font-mono text-xs leading-relaxed text-foreground"
        ><code>{{ pair.original }}</code></pre>
      </div>
      <span class="shrink-0 pt-0.5 font-mono text-[10px] text-recorded-foreground">
        {{ pair.originalLabel ?? "Recorded" }}
      </span>
    </div>
  </div>
</template>
