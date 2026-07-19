/** Custom event name to open the shared waitlist dialog */
export const WAITLIST_OPEN_EVENT = 'debrix:waitlist-open'

export type WaitlistOpenDetail = {
  email?: string
}

export function openWaitlistDialog(detail: WaitlistOpenDetail = {}) {
  if (typeof document === 'undefined') return
  document.dispatchEvent(
    new CustomEvent<WaitlistOpenDetail>(WAITLIST_OPEN_EVENT, { detail }),
  )
}
