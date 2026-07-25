<script setup lang="ts">
import debrixLogoLight from '@debrix/design-system/assets/debrix-logo-light.svg'
import { nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { Menu, X } from '@lucide/vue'
import { lockBodyScroll, unlockBodyScroll } from '@/lib/body-scroll-lock'
import { openWaitlistDialog } from '@/lib/waitlist-open'

const debrixLogoSrc = debrixLogoLight.src

defineProps<{
  links: readonly { label: string; href: string }[]
  ctaLabel: string
}>()

const mounted = ref(false)
const open = ref(false)
const triggerRef = ref<HTMLButtonElement | null>(null)
const panelRef = ref<HTMLElement | null>(null)
let returnFocus: HTMLElement | null = null

async function openMenu() {
  returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : triggerRef.value
  open.value = true
  await nextTick()
  panelRef.value?.querySelector<HTMLButtonElement>('[data-menu-close]')?.focus()
}

async function close(restoreFocus = true) {
  if (!open.value) return
  open.value = false
  await nextTick()

  if (restoreFocus && returnFocus?.isConnected) {
    returnFocus.focus()
  }
}

function toggleMenu() {
  if (open.value) void close()
  else void openMenu()
}

function onCta() {
  // Open waitlist first so its Teleport mounts while the drawer is still stable,
  // then close the drawer (avoids concurrent Teleport insert/remove crashes).
  triggerRef.value?.focus()
  openWaitlistDialog()
  void close(false)
}

function onHeaderHide() {
  void close(false)
}

function onKeydown(event: KeyboardEvent) {
  if (!open.value) return

  if (event.key === 'Escape') {
    event.preventDefault()
    void close()
    return
  }

  if (event.key !== 'Tab' || !panelRef.value) return

  const focusable = Array.from(
    panelRef.value.querySelectorAll<HTMLElement>(
      'a[href], button:not([disabled]), [tabindex]:not([tabindex="-1"])',
    ),
  ).filter((element) => !element.hasAttribute('hidden'))

  if (focusable.length === 0) {
    event.preventDefault()
    panelRef.value.focus()
    return
  }

  const first = focusable[0]
  const last = focusable[focusable.length - 1]
  const active = document.activeElement

  if (event.shiftKey && (active === first || !panelRef.value.contains(active))) {
    event.preventDefault()
    last.focus()
  } else if (!event.shiftKey && (active === last || !panelRef.value.contains(active))) {
    event.preventDefault()
    first.focus()
  }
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
      ref="triggerRef"
      type="button"
      class="inline-flex h-11 w-11 cursor-pointer items-center justify-center rounded-md border border-border focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-verify"
      :aria-expanded="open"
      aria-controls="mobile-nav"
      :aria-label="open ? 'Close menu' : 'Open menu'"
      @click="toggleMenu"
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
            @click="close()"
          />

          <aside
            id="mobile-nav"
            ref="panelRef"
            tabindex="-1"
            class="drawer-panel absolute inset-y-0 right-0 flex w-[min(100%,18.5rem)] flex-col border-l border-border bg-background shadow-lg"
          >
            <div class="flex h-16 shrink-0 items-center justify-between gap-3 border-b border-border px-5">
              <a href="/" class="inline-flex items-center gap-2.5" aria-label="Debrix home" @click="close(false)">
                <img
                  :src="debrixLogoSrc"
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
                data-menu-close
                class="inline-flex h-11 w-11 cursor-pointer items-center justify-center rounded-md border border-border focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-verify"
                aria-label="Close menu"
                @click="close()"
              >
                <X class="h-4 w-4" aria-hidden="true" />
              </button>
            </div>

            <nav class="flex flex-1 flex-col gap-1 overflow-y-auto px-3 py-4" aria-label="Mobile">
              <a
                v-for="link in links"
                :key="link.href"
                :href="link.href"
                class="flex min-h-11 items-center rounded-md px-3 py-2.5 text-sm text-muted-foreground transition-colors hover:bg-muted/60 hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-verify"
                @click="close(false)"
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
