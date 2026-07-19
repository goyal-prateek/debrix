<script setup lang="ts">
import { ref } from 'vue'

const email = ref('')
const submitted = ref(false)
const error = ref('')

function onSubmit() {
  error.value = ''
  const value = email.value.trim()

  if (!value || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(value)) {
    error.value = 'Enter a valid email address.'
    return
  }

  // Demo-only: wire this to your form provider or API route.
  submitted.value = true
}
</script>

<template>
  <form class="space-y-3" @submit.prevent="onSubmit" novalidate>
    <label class="block text-sm font-medium" for="waitlist-email">
      Email
    </label>
    <div class="flex flex-col gap-3 sm:flex-row">
      <input
        id="waitlist-email"
        v-model="email"
        type="email"
        name="email"
        autocomplete="email"
        placeholder="you@company.com"
        class="h-11 flex-1 rounded-md border border-input bg-background px-3 text-sm outline-none ring-ring focus-visible:ring-2"
        :disabled="submitted"
        required
      />
      <button
        type="submit"
        class="inline-flex h-11 items-center justify-center rounded-md bg-primary px-5 text-sm font-medium text-primary-foreground transition-opacity hover:opacity-90 disabled:opacity-60"
        :disabled="submitted"
      >
        {{ submitted ? 'Joined' : 'Join waitlist' }}
      </button>
    </div>
    <p v-if="error" class="text-sm text-destructive" role="alert">{{ error }}</p>
    <p v-else-if="submitted" class="text-sm text-muted-foreground" role="status">
      Thanks — this demo form does not send data yet.
    </p>
  </form>
</template>
