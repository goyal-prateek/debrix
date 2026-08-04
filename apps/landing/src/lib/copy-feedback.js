const resetTimers = new WeakMap()

function showCopyFeedback(button, message, tone) {
  const defaultLabel = button.dataset.copyLabel || button.textContent.trim()
  button.dataset.copyLabel = defaultLabel
  button.style.minWidth = `${button.getBoundingClientRect().width}px`
  button.textContent = message
  button.classList.toggle('text-verify', tone === 'success')
  button.classList.toggle('text-destructive', tone === 'error')

  const existingTimer = resetTimers.get(button)
  if (existingTimer) window.clearTimeout(existingTimer)
  resetTimers.set(
    button,
    window.setTimeout(() => {
      button.textContent = defaultLabel
      button.style.removeProperty('min-width')
      button.classList.remove('text-verify', 'text-destructive')
      resetTimers.delete(button)
    }, 2000),
  )
}

export async function copyWithFeedback(button, text) {
  try {
    await navigator.clipboard.writeText(text)
    showCopyFeedback(button, 'Copied', 'success')
  } catch {
    showCopyFeedback(button, 'Copy failed', 'error')
  }
}
