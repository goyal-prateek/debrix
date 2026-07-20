<script setup lang="ts">
import { openWaitlistDialog } from '@/lib/waitlist-open'

withDefaults(
  defineProps<{
    label?: string
    class?: string
  }>(),
  {
    label: 'Join waitlist',
  },
)
</script>

<template>
  <button
    type="button"
    :class="
      $props.class ??
      'inline-flex min-h-11 cursor-pointer items-center justify-center rounded-md bg-verify px-5 text-base font-medium text-verify-foreground transition-opacity duration-200 hover:opacity-90 sm:text-sm'
    "
    @click="openWaitlistDialog"
  >
    {{ label }}
  </button>
</template>
