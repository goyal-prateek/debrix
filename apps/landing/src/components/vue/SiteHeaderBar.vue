<script setup lang="ts">
import debrixLogoLight from '@debrix/design-system/assets/debrix-logo-light.svg'
import { onMounted, onUnmounted, ref, watch } from 'vue'
import MobileNav from '@/components/vue/MobileNav.vue'
import { openWaitlistDialog } from '@/lib/waitlist-open'

const debrixLogoSrc = debrixLogoLight.src

const props = withDefaults(
  defineProps<{
    revealAfterHero?: boolean
    brand: string
    links: readonly { label: string; href: string }[]
    ctaLabel: string
  }>(),
  { revealAfterHero: false },
)

const visible = ref(!props.revealAfterHero)

let observer: IntersectionObserver | null = null

function setVisible(next: boolean) {
  if (visible.value === next) return
  visible.value = next
}

function syncFromHero() {
  const hero = document.getElementById('hero')
  if (!hero) {
    setVisible(true)
    return
  }
  setVisible(hero.getBoundingClientRect().bottom <= 8)
}

function onScroll() {
  if (!props.revealAfterHero) return
  syncFromHero()
}

onMounted(() => {
  if (!props.revealAfterHero) {
    setVisible(true)
    return
  }

  // Start hidden, then sync after paint so the first transition can run
  setVisible(false)
  requestAnimationFrame(() => {
    syncFromHero()
  })

  const hero = document.getElementById('hero')
  if (hero && 'IntersectionObserver' in window) {
    observer = new IntersectionObserver(
      ([entry]) => {
        setVisible(!entry.isIntersecting)
      },
      { threshold: 0 },
    )
    observer.observe(hero)
  } else {
    window.addEventListener('scroll', onScroll, { passive: true })
    syncFromHero()
  }
})

onUnmounted(() => {
  observer?.disconnect()
  window.removeEventListener('scroll', onScroll)
})

watch(visible, (isVisible) => {
  if (!isVisible) {
    document.dispatchEvent(new CustomEvent('debrix:header-hide'))
  }
})
</script>

<template>
  <header
    class="site-header fixed inset-x-0 top-0 z-40 border-b bg-background/85 backdrop-blur-md"
    :class="visible ? 'site-header--visible' : 'site-header--hidden'"
    :aria-hidden="revealAfterHero && !visible ? 'true' : undefined"
    :inert="revealAfterHero && !visible"
  >
    <div class="mx-auto flex h-16 max-w-6xl items-center justify-between px-6">
      <a href="/" class="text-base" aria-label="Debrix home">
        <span class="inline-flex items-center gap-2.5">
          <img
            :src="debrixLogoSrc"
            alt=""
            width="28"
            height="28"
            class="size-7 shrink-0 rounded-[22%]"
            decoding="async"
          />
          <span class="font-display text-base font-semibold tracking-tight text-foreground">
            {{ brand }}
          </span>
        </span>
      </a>

      <nav class="hidden items-center gap-8 md:flex" aria-label="Primary">
        <a
          v-for="link in links"
          :key="link.href"
          :href="link.href"
          class="text-sm text-muted-foreground transition-colors duration-200 hover:text-foreground"
        >
          {{ link.label }}
        </a>
        <button
          type="button"
          class="inline-flex h-9 cursor-pointer items-center rounded-md bg-verify px-3 text-sm font-medium text-verify-foreground transition-opacity duration-200 hover:opacity-90"
          @click="openWaitlistDialog"
        >
          {{ ctaLabel }}
        </button>
      </nav>

      <div class="md:hidden">
        <MobileNav :links="links" :cta-label="ctaLabel" />
      </div>
    </div>
  </header>
</template>
