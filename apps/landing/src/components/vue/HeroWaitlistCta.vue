<script setup lang="ts">
import { ref } from "vue";
import { z } from "zod";
import { openWaitlistDialog } from "@/lib/waitlist-open";

const props = withDefaults(
  defineProps<{
    label?: string;
  }>(),
  { label: "Join waitlist" },
);

const email = ref("");
const error = ref("");

function onSubmit() {
  error.value = "";
  const parsed = z.string().trim().email().safeParse(email.value);
  if (!parsed.success) {
    error.value = "Enter a valid work email.";
    return;
  }
  openWaitlistDialog({ email: parsed.data });
}
</script>

<template>
  <form class="space-y-3" @submit.prevent="onSubmit" novalidate>
    <label class="sr-only" for="hero-waitlist-email">Work email</label>
    <div class="flex flex-col gap-2.5 sm:flex-row sm:items-stretch">
      <input
        id="hero-waitlist-email"
        v-model="email"
        type="email"
        name="email"
        autocomplete="email"
        placeholder="Enter your email"
        class="box-border min-h-11 w-full rounded-md border border-input bg-background px-3 py-2.5 text-base leading-normal outline-none transition-[border-color] duration-200 ring-verify focus-visible:border-verify focus-visible:ring-2 sm:h-11 sm:max-w-[14.5rem] sm:flex-1 sm:py-0 sm:text-sm"
        required
      />
      <button
        type="submit"
        class="inline-flex min-h-11 w-full shrink-0 cursor-pointer items-center justify-center rounded-md bg-verify px-6 text-base font-semibold text-verify-foreground transition-opacity duration-200 hover:opacity-90 sm:h-11 sm:w-auto sm:text-sm"
      >
        {{ props.label }}
      </button>
    </div>
    <p v-if="error" class="text-sm text-destructive" role="alert">
      {{ error }}
    </p>
  </form>
</template>
