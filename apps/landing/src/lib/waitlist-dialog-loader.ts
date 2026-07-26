type WaitlistOpenDetail = {
  email?: string
}

const WAITLIST_OPEN_EVENT = 'debrix:waitlist-open'
let dialogReady = false
let loadPromise: Promise<void> | null = null
let pendingOpen: WaitlistOpenDetail | null = null

function primeDialog() {
  if (dialogReady || loadPromise) return

  loadPromise = import('@/lib/mount-waitlist-dialog')
    .then(async ({ mountWaitlistDialog }) => {
      const root = document.getElementById('waitlist-dialog-root')
      if (!root) throw new Error('Waitlist dialog root is missing')

      await mountWaitlistDialog(root)
      dialogReady = true

      if (pendingOpen) {
        const detail = pendingOpen
        pendingOpen = null
        document.dispatchEvent(
          new CustomEvent<WaitlistOpenDetail>(WAITLIST_OPEN_EVENT, { detail }),
        )
      }
    })
    .catch((error: unknown) => {
      loadPromise = null
      pendingOpen = null
      console.error('Could not load the waitlist dialog.', error)
    })
}

document.addEventListener(WAITLIST_OPEN_EVENT, (event) => {
  if (dialogReady) return

  pendingOpen =
    (event as CustomEvent<WaitlistOpenDetail>).detail ?? {}
  primeDialog()
})

function primeFromIntent(event: Event) {
  if (!(event.target instanceof Element)) return
  if (event.target.closest('[data-waitlist-intent]')) primeDialog()
}

document.addEventListener('focusin', primeFromIntent)
document.addEventListener('pointerover', primeFromIntent, { passive: true })
