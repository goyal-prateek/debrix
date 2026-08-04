import { mountUnsignedMacInstall } from './unsigned-macos-install.js'

const API_BASE = 'https://api.debrix.io/www/desktop-gate/v1'

const statusNode = document.querySelector('#recovery-status')
const verifySection = document.querySelector('#recovery-verify')
const downloadSection = document.querySelector('#recovery-download')
const emailForm = document.querySelector('#recovery-email-form')
const codeForm = document.querySelector('#recovery-code-form')
const emailInput = document.querySelector('#recovery-email')
const codeInput = document.querySelector('#recovery-code')
const sendButton = document.querySelector('#recovery-send-code')
const verifyButton = document.querySelector('#recovery-verify-code')
const startOverButton = document.querySelector('#recovery-start-over')
const downloadButton = document.querySelector('#recovery-download-button')
const handoffButton = document.querySelector('#recovery-handoff-button')
const handoffPanel = document.querySelector('#recovery-handoff-panel')
const handoffCodeNode = document.querySelector('#recovery-handoff-code')
const copyHandoffButton = document.querySelector('#recovery-copy-handoff')

let email = ''
let handoffCode = ''
let handoffDeepLink = ''
let handoffExpiresAt = 0
let recoveryBrowserToken = ''

function idempotencyKey(prefix) {
  return `${prefix}-${crypto.randomUUID()}`
}

function opaqueToken() {
  const bytes = crypto.getRandomValues(new Uint8Array(32))
  return btoa(String.fromCharCode(...bytes))
    .replaceAll('+', '-')
    .replaceAll('/', '_')
    .replaceAll('=', '')
}

function setStatus(message, tone = 'neutral') {
  statusNode.textContent = message
  statusNode.classList.toggle('border-destructive', tone === 'error')
  statusNode.classList.toggle('text-destructive', tone === 'error')
}

const unsignedMacInstall = mountUnsignedMacInstall('recovery', setStatus)

async function api(path, options = {}) {
  const response = await fetch(`${API_BASE}${path}`, {
    credentials: 'include',
    cache: 'no-store',
    ...options,
    headers: {
      'Content-Type': 'application/json',
      ...(options.headers || {}),
    },
  })
  const body =
    response.status === 204 ? null : await response.json().catch(() => null)
  if (!response.ok) {
    const error = new Error(
      body?.error?.message || 'Debrix could not complete this request.',
    )
    error.code = body?.error?.code || 'INSTALLER_RECOVERY_FAILED'
    throw error
  }
  return body
}

function formatBytes(value) {
  if (!Number.isFinite(value) || value <= 0) return 'Unavailable'
  const units = ['B', 'KB', 'MB', 'GB']
  let size = value
  let unit = 0
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024
    unit += 1
  }
  return `${size.toFixed(unit > 1 ? 1 : 0)} ${units[unit]}`
}

function renderRelease(current) {
  const release = current.release
  document.querySelector('#recovery-version').textContent =
    release?.version || 'No build available'
  document.querySelector('#recovery-size').textContent = release
    ? formatBytes(release.sizeBytes)
    : 'Unavailable'
  document.querySelector('#recovery-sha').textContent =
    release?.sha256 || 'Unavailable'
  document.querySelector('#recovery-signing').textContent =
    release?.signingMode === 'DEVELOPER_ID'
      ? 'Developer ID signed and notarized'
      : release
        ? 'Ad-hoc signed private build'
        : 'Unavailable'
  document.querySelector('#recovery-guidance').textContent =
    release?.signingMode === 'DEVELOPER_ID'
      ? 'Open the DMG, drag Debrix into Applications, then launch it normally.'
      : release
        ? 'This private build is not notarized. After the first launch attempt, use System Settings → Privacy & Security → Open Anyway. Never disable Gatekeeper globally.'
        : 'A verified desktop build is not currently available. Contact support or retry later.'
  unsignedMacInstall.showFor(release)
  downloadButton.disabled = !release
  verifySection.hidden = true
  downloadSection.hidden = false
  downloadSection.focus()
  setStatus('Account verified. Installer recovery is active for 30 minutes.')
}

async function restoreVerifiedSession() {
  try {
    renderRelease(await api('/recovery/current'))
  } catch {
    // Missing and expired recovery cookies intentionally return to email entry.
  }
}

emailForm.addEventListener('submit', async (event) => {
  event.preventDefault()
  if (!emailForm.reportValidity()) return
  email = emailInput.value.trim().toLowerCase()
  sendButton.disabled = true
  setStatus('Requesting a verification code…')
  try {
    await api('/recovery/request-code', {
      method: 'POST',
      headers: { 'Idempotency-Key': idempotencyKey('recovery-code') },
      body: JSON.stringify({ email }),
    })
    emailForm.hidden = true
    codeForm.hidden = false
    setStatus(
      'If this email belongs to an active Debrix account, a code is on its way.',
    )
    codeInput.focus()
  } catch (error) {
    setStatus(error.message, 'error')
  } finally {
    sendButton.disabled = false
  }
})

codeInput.addEventListener('input', () => {
  codeInput.value = codeInput.value.replace(/\D/g, '').slice(0, 6)
})

codeForm.addEventListener('submit', async (event) => {
  event.preventDefault()
  if (!codeForm.reportValidity()) return
  verifyButton.disabled = true
  recoveryBrowserToken ||= opaqueToken()
  setStatus('Verifying your account…')
  try {
    await api('/recovery/verify-code', {
      method: 'POST',
      headers: { 'Idempotency-Key': idempotencyKey('recovery-verify') },
      body: JSON.stringify({
        email,
        code: codeInput.value,
        browserToken: recoveryBrowserToken,
      }),
    })
    renderRelease(await api('/recovery/current'))
  } catch (error) {
    setStatus(error.message, 'error')
    codeInput.select()
  } finally {
    verifyButton.disabled = false
  }
})

startOverButton.addEventListener('click', () => {
  email = ''
  codeInput.value = ''
  codeForm.hidden = true
  emailForm.hidden = false
  setStatus('Enter the active account email to request a new code.')
  emailInput.focus()
})

downloadButton.addEventListener('click', async () => {
  downloadButton.disabled = true
  setStatus('Preparing a private five-minute download…')
  try {
    const result = await api('/recovery/download', {
      method: 'POST',
      headers: { 'Idempotency-Key': idempotencyKey('recovery-download') },
      body: '{}',
    })
    window.location.assign(result.downloadUrl)
    setStatus('Download started. Return here if you also need a sign-in handoff.')
  } catch (error) {
    setStatus(error.message, 'error')
  } finally {
    downloadButton.disabled = false
  }
})

handoffButton.addEventListener('click', async () => {
  handoffButton.disabled = true
  if (!handoffCode || Date.now() >= handoffExpiresAt) {
    handoffCode = opaqueToken()
  }
  setStatus('Preparing a two-minute desktop sign-in handoff…')
  try {
    const result = await api('/recovery/handoffs', {
      method: 'POST',
      headers: { 'Idempotency-Key': idempotencyKey('recovery-handoff') },
      body: JSON.stringify({ handoffCode }),
    })
    handoffDeepLink = result.handoffDeepLink
    handoffExpiresAt = new Date(result.expiresAt).getTime()
    handoffCodeNode.textContent = handoffCode
    handoffPanel.hidden = false
    setStatus('Desktop sign-in handoff ready.')
    window.location.href = handoffDeepLink
  } catch (error) {
    setStatus(error.message, 'error')
  } finally {
    handoffButton.disabled = false
  }
})

copyHandoffButton.addEventListener('click', async () => {
  if (!handoffCode) return
  try {
    await navigator.clipboard.writeText(handoffCode)
    setStatus('One-time handoff code copied. Paste it into Debrix.')
  } catch {
    setStatus('Select and copy the one-time code shown above.', 'error')
  }
})

void restoreVerifiedSession()
