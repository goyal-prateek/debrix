/** Nested overlay-safe body scroll lock (mobile nav + waitlist dialog). */
const LOCK_COUNT_KEY = 'debrixScrollLockCount'

function readLockCount() {
  return Number.parseInt(document.body.dataset[LOCK_COUNT_KEY] ?? '0', 10)
}

export function lockBodyScroll() {
  if (typeof document === "undefined") return
  document.body.dataset[LOCK_COUNT_KEY] = String(readLockCount() + 1)
  document.body.style.overflow = "hidden"
}

export function unlockBodyScroll() {
  if (typeof document === "undefined") return
  const lockCount = Math.max(0, readLockCount() - 1)

  if (lockCount === 0) {
    delete document.body.dataset[LOCK_COUNT_KEY]
    document.body.style.overflow = ""
  } else {
    document.body.dataset[LOCK_COUNT_KEY] = String(lockCount)
  }
}
