<script setup lang="ts">
import { ref } from 'vue'
import { ChevronDown } from '@lucide/vue'

const props = defineProps<{
  items: readonly { question: string; answer: string }[]
}>()

const openIndex = ref<number | null>(0)

function toggle(index: number) {
  openIndex.value = openIndex.value === index ? null : index
}
</script>

<template>
  <div class="divide-y divide-border border-y border-border">
    <div v-for="(item, index) in props.items" :key="item.question">
      <h3>
        <button
          type="button"
          class="flex w-full cursor-pointer items-center justify-between gap-4 py-5 text-left text-sm font-medium transition-colors duration-200 hover:text-foreground"
          :aria-expanded="openIndex === index"
          :aria-controls="`faq-panel-${index}`"
          :id="`faq-trigger-${index}`"
          @click="toggle(index)"
        >
          <span>{{ item.question }}</span>
          <ChevronDown
            class="h-4 w-4 shrink-0 text-muted-foreground transition-transform"
            :class="{ 'rotate-180': openIndex === index }"
            aria-hidden="true"
          />
        </button>
      </h3>
      <div
        v-show="openIndex === index"
        :id="`faq-panel-${index}`"
        role="region"
        :aria-labelledby="`faq-trigger-${index}`"
        class="pb-5 text-sm leading-relaxed text-muted-foreground"
      >
        {{ item.answer }}
      </div>
    </div>
  </div>
</template>
