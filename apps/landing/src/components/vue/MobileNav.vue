<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch } from 'vue'
import { Menu, X } from '@lucide/vue'
import { lockBodyScroll, unlockBodyScroll } from '@/lib/body-scroll-lock'
import { openWaitlistDialog } from '@/lib/waitlist-open'

defineProps<{
  links: readonly { label: string; href: string }[]
  ctaLabel: string
}>()

const mounted = ref(false)
const open = ref(false)

function close() {
  open.value = false
}

function onCta() {
  // Open waitlist first so its Teleport mounts while the drawer is still stable,
  // then close the drawer (avoids concurrent Teleport insert/remove crashes).
  openWaitlistDialog()
  close()
}

function onHeaderHide() {
  close()
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') close()
}

watch(open, (isOpen) => {
  if (isOpen) lockBodyScroll()
  else unlockBodyScroll()
})

onMounted(() => {
  mounted.value = true
  document.addEventListener('debrix:header-hide', onHeaderHide)
  document.addEventListener('keydown', onKeydown)
})

onUnmounted(() => {
  document.removeEventListener('debrix:header-hide', onHeaderHide)
  document.removeEventListener('keydown', onKeydown)
  if (open.value) unlockBodyScroll()
})
</script>

<template>
  <div>
    <button
      type="button"
      class="inline-flex h-9 w-9 cursor-pointer items-center justify-center rounded-md border border-border"
      :aria-expanded="open"
      aria-controls="mobile-nav"
      :aria-label="open ? 'Close menu' : 'Open menu'"
      @click="open = !open"
    >
      <X v-if="open" class="h-4 w-4" aria-hidden="true" />
      <Menu v-else class="h-4 w-4" aria-hidden="true" />
    </button>

    <Teleport v-if="mounted" to="body">
      <Transition name="mobile-drawer">
        <div
          v-if="open"
          class="fixed inset-0 z-50 md:hidden"
          role="dialog"
          aria-modal="true"
          aria-label="Menu"
        >
          <button
            type="button"
            class="absolute inset-0 cursor-pointer bg-foreground/20"
            aria-label="Close menu"
            @click="close"
          />

          <aside
            id="mobile-nav"
            class="drawer-panel absolute inset-y-0 right-0 flex w-[min(100%,18.5rem)] flex-col border-l border-border bg-background shadow-lg"
          >
            <div class="flex h-16 shrink-0 items-center justify-between gap-3 border-b border-border px-5">
              <a href="/" class="inline-flex items-center gap-2.5" aria-label="Debrix home" @click="close">
                <img
                  src="/debrix-logo.svg"
                  alt=""
                  width="28"
                  height="28"
                  class="size-7 shrink-0 rounded-[22%]"
                  decoding="async"
                />
                <span class="font-display text-base font-semibold tracking-tight text-foreground">
                  Debrix
                </span>
              </a>
              <button
                type="button"
                class="inline-flex h-9 w-9 cursor-pointer items-center justify-center rounded-md border border-border"
                aria-label="Close menu"
                @click="close"
              >
                <X class="h-4 w-4" aria-hidden="true" />
              </button>
            </div>

            <nav class="flex flex-1 flex-col gap-1 overflow-y-auto px-3 py-4" aria-label="Mobile">
              <a
                v-for="link in links"
                :key="link.href"
                :href="link.href"
                class="rounded-md px-3 py-2.5 text-sm text-muted-foreground transition-colors hover:bg-muted/60 hover:text-foreground"
                @click="close"
              >
                {{ link.label }}
              </a>
            </nav>

            <div class="shrink-0 border-t border-border px-5 py-4">
              <button
                type="button"
                class="inline-flex h-11 w-full cursor-pointer items-center justify-center rounded-md bg-verify px-3 text-sm font-medium text-verify-foreground transition-opacity hover:opacity-90"
                @click="onCta"
              >
                {{ ctaLabel }}
              </button>
            </div>
          </aside>
        </div>
      </Transition>
    </Teleport>
  </div>
</template>

<style scoped>
.mobile-drawer-enter-active,
.mobile-drawer-leave-active {
  transition: opacity 200ms ease;
}

.mobile-drawer-enter-active .drawer-panel,
.mobile-drawer-leave-active .drawer-panel {
  transition: transform 240ms cubic-bezier(0.22, 1, 0.36, 1);
}

.mobile-drawer-enter-from,
.mobile-drawer-leave-to {
  opacity: 0;
}

.mobile-drawer-enter-from .drawer-panel,
.mobile-drawer-leave-to .drawer-panel {
  transform: translateX(100%);
}
</style>
