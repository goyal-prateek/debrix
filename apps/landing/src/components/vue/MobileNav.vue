<script setup lang="ts">
import { ref } from 'vue'
import { Menu, X } from '@lucide/vue'

defineProps<{
  links: readonly { label: string; href: string }[]
  ctaHref: string
  ctaLabel: string
}>()

const open = ref(false)

function close() {
  open.value = false
}
</script>

<template>
  <div>
    <button
      type="button"
      class="inline-flex h-9 w-9 items-center justify-center rounded-md border border-border"
      :aria-expanded="open"
      aria-controls="mobile-nav"
      :aria-label="open ? 'Close menu' : 'Open menu'"
      @click="open = !open"
    >
      <X v-if="open" class="h-4 w-4" aria-hidden="true" />
      <Menu v-else class="h-4 w-4" aria-hidden="true" />
    </button>

    <div
      v-if="open"
      id="mobile-nav"
      class="absolute inset-x-0 top-16 border-b border-border bg-background px-6 py-4 shadow-sm"
    >
      <nav class="flex flex-col gap-3" aria-label="Mobile">
        <a
          v-for="link in links"
          :key="link.href"
          :href="link.href"
          class="text-sm text-muted-foreground transition-colors hover:text-foreground"
          @click="close"
        >
          {{ link.label }}
        </a>
        <a
          :href="ctaHref"
          class="mt-2 inline-flex h-9 items-center justify-center rounded-md bg-primary px-3 text-sm font-medium text-primary-foreground"
          @click="close"
        >
          {{ ctaLabel }}
        </a>
      </nav>
    </div>
  </div>
</template>
