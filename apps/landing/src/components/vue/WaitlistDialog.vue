<script setup lang="ts">
import { nextTick, onMounted, onUnmounted, ref } from "vue";
import WaitlistForm from "@/components/vue/WaitlistForm.vue";
import { lockBodyScroll, unlockBodyScroll } from "@/lib/body-scroll-lock";
import {
  WAITLIST_OPEN_EVENT,
  type WaitlistOpenDetail,
} from "@/lib/waitlist-open";
import { X } from "@lucide/vue";

const mounted = ref(false);
const open = ref(false);
const initialEmail = ref("");
const formKey = ref(0);
const panelRef = ref<HTMLElement | null>(null);
const previouslyFocused = ref<HTMLElement | null>(null);

function show(detail: WaitlistOpenDetail = {}) {
  previouslyFocused.value = document.activeElement as HTMLElement | null;
  initialEmail.value = detail.email?.trim() ?? "";
  formKey.value += 1;
  if (!open.value) lockBodyScroll();
  open.value = true;
  nextTick(() => {
    panelRef.value
      ?.querySelector<HTMLElement>("button, [href], input, textarea")
      ?.focus();
  });
}

function hide() {
  if (!open.value) return;
  open.value = false;
  unlockBodyScroll();
  previouslyFocused.value?.focus?.();
}

function onKeydown(event: KeyboardEvent) {
  if (!open.value) return;
  if (event.key === "Escape") {
    event.preventDefault();
    hide();
    return;
  }

  if (event.key !== "Tab" || !panelRef.value) return;

  const focusable = panelRef.value.querySelectorAll<HTMLElement>(
    'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])',
  );
  if (focusable.length === 0) return;

  const first = focusable[0];
  const last = focusable[focusable.length - 1];
  if (event.shiftKey && document.activeElement === first) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault();
    first.focus();
  }
}

function onOpenEvent(event: Event) {
  const detail = (event as CustomEvent<WaitlistOpenDetail>).detail ?? {};
  show(detail);
}

onMounted(() => {
  // Defer Teleport until after hydration to avoid SSR mismatch + broken patches.
  mounted.value = true;
  document.addEventListener(WAITLIST_OPEN_EVENT, onOpenEvent);
  document.addEventListener("keydown", onKeydown);
});

onUnmounted(() => {
  document.removeEventListener(WAITLIST_OPEN_EVENT, onOpenEvent);
  document.removeEventListener("keydown", onKeydown);
  if (open.value) unlockBodyScroll();
});
</script>

<template>
  <Teleport v-if="mounted" to="body">
    <div
      v-if="open"
      class="fixed inset-0 z-[60] flex items-end justify-center p-4 sm:items-center"
    >
      <button
        type="button"
        class="absolute inset-0 cursor-pointer bg-foreground/40 backdrop-blur-[2px]"
        aria-label="Close waitlist dialog"
        @click="hide"
      />
      <div
        ref="panelRef"
        role="dialog"
        aria-modal="true"
        aria-labelledby="waitlist-dialog-title"
        class="relative z-10 flex max-h-[min(90dvh,40rem)] w-full max-w-lg flex-col overflow-hidden rounded-lg border border-border bg-background shadow-lg"
      >
        <div
          class="flex items-start justify-between gap-4 border-b border-border px-5 py-4 sm:px-6"
        >
          <div>
            <h2
              id="waitlist-dialog-title"
              class="font-display text-xl font-semibold tracking-tight"
            >
              Join the waitlist
            </h2>
            <p class="mt-1 text-sm text-muted-foreground">
              Selected engineers get their first three months of Pro free.
            </p>
          </div>
          <button
            type="button"
            class="inline-flex size-11 shrink-0 cursor-pointer items-center justify-center rounded-md border border-border transition-colors hover:bg-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-verify"
            aria-label="Close"
            @click="hide"
          >
            <X class="size-4" aria-hidden="true" />
          </button>
        </div>
        <div class="overflow-y-auto px-5 py-5 sm:px-6">
          <WaitlistForm
            :key="formKey"
            :initial-email="initialEmail"
            id-prefix="waitlist-dialog"
          />
        </div>
      </div>
    </div>
  </Teleport>
</template>
