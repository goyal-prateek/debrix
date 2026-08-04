import { mountUnsignedMacInstall } from './unsigned-macos-install.js'

const API_BASE = 'https://api.debrix.io/www/desktop-gate/v1'
const invitationSecret = window.location.hash.startsWith('#')
  ? window.location.hash.slice(1)
  : ''
window.history.replaceState(null, '', '/invite')

const statusNode = document.querySelector('#invite-status')
const invalidNode = document.querySelector('#invalid-invitation')
const invalidTitle = document.querySelector('#invalid-title')
const invalidCopy = document.querySelector('#invalid-copy')
const installerRecoveryLink = document.querySelector(
  '#installer-recovery-link',
)
const retryInvitationButton = document.querySelector(
  '#retry-invitation-button',
)
const installStep = document.querySelector('#install-step')
const verifyStep = document.querySelector('#verify-step')
const successStep = document.querySelector('#success-step')
const emailForm = document.querySelector('#email-form')
const codeForm = document.querySelector('#code-form')
const emailInput = document.querySelector('#invite-email')
const codeInput = document.querySelector('#invite-code')
const sendCodeButton = document.querySelector('#send-code-button')
const verifyCodeButton = document.querySelector('#verify-code-button')
const resendCodeButton = document.querySelector('#resend-code-button')
const changeEmailButton = document.querySelector('#change-email-button')
const reservedEmail = document.querySelector('#reserved-email')
const correctionCopy = document.querySelector('#correction-copy')
const existingAccountRecoveryLink = document.querySelector(
  '#existing-account-recovery-link',
)
const downloadButton = document.querySelector('#download-button')
const copyChecksumButton = document.querySelector('#copy-checksum-button')
const openButton = document.querySelector('#open-button')
const probePanel = document.querySelector('#probe-panel')
const probeMessage = document.querySelector('#probe-message')
const manualContinue = document.querySelector('#manual-continue')
const retryHandoffButton = document.querySelector('#retry-handoff-button')
const copyHandoffButton = document.querySelector('#copy-handoff-button')
const handoffCodeNode = document.querySelector('#handoff-code')

let claimId = null
let currentEmail = ''
let handoffDeepLink = ''
let pendingHandoffCode = ''
let handoffExpiresAt = 0
let probeTimer = null
let initializing = false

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
  statusNode.hidden = false
}

const unsignedMacInstall = mountUnsignedMacInstall('invite', setStatus)

function showUnavailable(code = 'INVALID_INVITATION') {
  const presentations = {
    INVALID_INVITATION: [
      "This isn't a valid invite.",
      'Check that you opened the complete private invitation link. If you still cannot continue, ask the person who invited you for a new link.',
    ],
    EXPIRED_INVITATION: [
      'This invitation has expired.',
      'Ask the person who invited you to create a new private invitation.',
    ],
    CLAIMED_INVITATION: [
      'This invitation has already been claimed.',
      'If this is your account and you need Debrix again, use installer recovery.',
    ],
    REVOKED_INVITATION: [
      'This invitation is no longer available.',
      'Contact the person who invited you if you believe this was unexpected.',
    ],
    INVITATION_CHECK_FAILED: [
      'We could not verify this invitation.',
      'The invitation has not been consumed. Retry the check, or reopen the original private link if this page was refreshed.',
    ],
  }
  const [title, copy] =
    presentations[code] || presentations.INVALID_INVITATION
  invalidTitle.textContent = title
  invalidCopy.textContent = copy
  installerRecoveryLink.hidden = code !== 'CLAIMED_INVITATION'
  retryInvitationButton.hidden = code !== 'INVITATION_CHECK_FAILED'
  installStep.hidden = true
  verifyStep.hidden = true
  successStep.hidden = true
  invalidNode.hidden = false
  setStatus('Invitation unavailable.', 'error')
  invalidNode.focus()
}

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
    error.code = body?.error?.code || 'INVITATION_REQUEST_FAILED'
    error.retryable = body?.error?.retryable === true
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

const sessionBrowserToken = opaqueToken()
const sessionIdempotencyKey = idempotencyKey('invite-session')

function showVerifyStep() {
  installStep.hidden = true
  verifyStep.hidden = false
  document
    .querySelector('[data-progress-step="install"]')
    .removeAttribute('aria-current')
  const verifyProgress = document.querySelector(
    '[data-progress-step="verify"]',
  )
  verifyProgress.setAttribute('aria-current', 'step')
  verifyProgress.classList.add(
    'border-verify',
    'bg-verify/10',
    'text-foreground',
  )
  setStatus(
    'Desktop installation complete. Verify your email to claim the invitation.',
  )
  emailInput.focus()
}

async function initialize() {
  if (initializing) return
  if (!/^[A-Za-z0-9_-]{43,128}$/.test(invitationSecret)) {
    showUnavailable()
    return
  }
  initializing = true
  retryInvitationButton.disabled = true
  setStatus('Checking your invitation…')
  try {
    await api('/invitations/session', {
      method: 'POST',
      headers: { 'Idempotency-Key': sessionIdempotencyKey },
      body: JSON.stringify({
        invitationSecret,
        browserToken: sessionBrowserToken,
      }),
    })
    const current = await api('/invitations/current')
    invalidNode.hidden = true
    installStep.hidden = false
    document.querySelector('#release-version').textContent =
      current.release?.version || 'No build available'
    document.querySelector('#release-size').textContent = current.release
      ? formatBytes(current.release.sizeBytes)
      : 'Unavailable'
    document.querySelector('#release-sha').textContent =
      current.release?.sha256 || 'Unavailable'
    copyChecksumButton.disabled = !current.release
    document.querySelector('#release-signing').textContent =
      current.release?.signingMode === 'DEVELOPER_ID'
        ? 'Developer ID signed and notarized'
        : current.release
          ? 'Ad-hoc signed private build'
          : 'Unavailable'
    document.querySelector('#install-guidance').textContent =
      current.release?.signingMode === 'DEVELOPER_ID'
        ? 'Open the DMG, drag Debrix into Applications, then launch it normally.'
        : current.release
          ? 'Open the DMG and drag Debrix into Applications. Because this private build is not notarized, macOS may require System Settings → Privacy & Security → Open Anyway.'
          : 'A verified desktop build has not been published yet. You can return to this private link later.'
    unsignedMacInstall.showFor(current.release)
    downloadButton.disabled = !current.release
    setStatus(
      'Invitation accepted. Complete installation before verifying your email.',
    )
  } catch (error) {
    if (
      [
        'INVALID_INVITATION',
        'EXPIRED_INVITATION',
        'CLAIMED_INVITATION',
        'REVOKED_INVITATION',
      ].includes(error.code)
    ) {
      showUnavailable(error.code)
    } else {
      showUnavailable('INVITATION_CHECK_FAILED')
      setStatus('Debrix could not verify this invitation right now.', 'error')
    }
  } finally {
    initializing = false
    retryInvitationButton.disabled = false
  }
}

retryInvitationButton.addEventListener('click', () => {
  void initialize()
})

copyChecksumButton.addEventListener('click', async () => {
  const checksum = document.querySelector('#release-sha').textContent
  if (!/^[0-9a-f]{64}$/.test(checksum)) return
  try {
    await navigator.clipboard.writeText(checksum)
    setStatus('SHA-256 checksum copied.')
  } catch {
    setStatus('Select and copy the checksum shown above.', 'error')
  }
})

downloadButton.addEventListener('click', async () => {
  downloadButton.disabled = true
  setStatus('Preparing a private five-minute download…')
  try {
    const result = await api('/invitations/download', {
      method: 'POST',
      headers: { 'Idempotency-Key': idempotencyKey('invite-download') },
      body: '{}',
    })
    window.location.assign(result.downloadUrl)
    setStatus('Download started. Return here after installing Debrix.')
  } catch (error) {
    setStatus(error.message, 'error')
  } finally {
    downloadButton.disabled = false
  }
})

openButton.addEventListener('click', async () => {
  openButton.disabled = true
  probePanel.hidden = false
  probeMessage.textContent = 'Waiting for Debrix to confirm it opened…'
  try {
    const probe = await api('/invitations/probes', {
      method: 'POST',
      headers: { 'Idempotency-Key': idempotencyKey('invite-probe') },
      body: JSON.stringify({ code: opaqueToken() }),
    })
    window.location.href = probe.deepLink
    const deadline = new Date(probe.expiresAt).getTime()
    probeTimer = window.setInterval(async () => {
      if (Date.now() >= deadline) {
        clearInterval(probeTimer)
        probeMessage.textContent =
          'Automatic detection timed out. If Debrix opened, continue manually.'
        openButton.disabled = false
        return
      }
      try {
        const result = await api(`/invitations/probes/${probe.probeId}`)
        if (result.state === 'ACKNOWLEDGED') {
          clearInterval(probeTimer)
          showVerifyStep()
        }
      } catch {
        // The explicit timeout and manual continuation remain available.
      }
    }, 1000)
  } catch (error) {
    setStatus(error.message, 'error')
    openButton.disabled = false
  }
})

manualContinue.addEventListener('click', () => {
  if (probeTimer) clearInterval(probeTimer)
  showVerifyStep()
})

emailForm.addEventListener('submit', async (event) => {
  event.preventDefault()
  if (!emailForm.reportValidity()) return
  currentEmail = emailInput.value.trim().toLowerCase()
  sendCodeButton.disabled = true
  setStatus('Sending your private verification code…')
  try {
    const result = await api('/invitations/claims', {
      method: 'POST',
      headers: { 'Idempotency-Key': idempotencyKey('invite-claim') },
      body: JSON.stringify({ email: currentEmail }),
    })
    claimId = result.claimId
    existingAccountRecoveryLink.hidden = true
    reservedEmail.textContent = currentEmail
    correctionCopy.textContent = `${result.correctionsRemaining} email correction${result.correctionsRemaining === 1 ? '' : 's'} remaining.`
    emailForm.hidden = true
    codeForm.hidden = false
    setStatus('Verification code sent. It expires in ten minutes.')
    codeInput.focus()
  } catch (error) {
    setStatus(error.message, 'error')
  } finally {
    sendCodeButton.disabled = false
  }
})

codeInput.addEventListener('input', () => {
  codeInput.value = codeInput.value.replace(/\D/g, '').slice(0, 6)
})

codeForm.addEventListener('submit', async (event) => {
  event.preventDefault()
  if (!codeForm.reportValidity() || !claimId) return
  verifyCodeButton.disabled = true
  pendingHandoffCode ||= opaqueToken()
  setStatus('Verifying the code and preparing a one-time desktop handoff…')
  try {
    const result = await api(`/invitations/claims/${claimId}/verify`, {
      method: 'POST',
      headers: { 'Idempotency-Key': idempotencyKey('invite-verify') },
      body: JSON.stringify({
        email: currentEmail,
        code: codeInput.value,
        handoffCode: pendingHandoffCode,
      }),
    })
    handoffDeepLink = result.handoffDeepLink
    handoffExpiresAt = new Date(result.expiresAt).getTime()
    handoffCodeNode.textContent = pendingHandoffCode
    verifyStep.hidden = true
    successStep.hidden = false
    setStatus('Email verified. The invitation is now claimed.')
    successStep.focus()
    window.location.href = handoffDeepLink
  } catch (error) {
    existingAccountRecoveryLink.hidden =
      error.code !== 'ACCOUNT_ALREADY_EXISTS'
    setStatus(error.message, 'error')
    codeInput.select()
  } finally {
    verifyCodeButton.disabled = false
  }
})

resendCodeButton.addEventListener('click', async () => {
  if (!claimId) return
  resendCodeButton.disabled = true
  setStatus('Sending a new verification code…')
  try {
    const result = await api(`/invitations/claims/${claimId}/resend`, {
      method: 'POST',
      headers: { 'Idempotency-Key': idempotencyKey('invite-resend') },
      body: JSON.stringify({ email: currentEmail }),
    })
    correctionCopy.textContent = `${result.correctionsRemaining} email correction${result.correctionsRemaining === 1 ? '' : 's'} remaining.`
    setStatus('A new code was sent. Earlier codes no longer work.')
    codeInput.value = ''
    codeInput.focus()
  } catch (error) {
    setStatus(error.message, 'error')
  } finally {
    resendCodeButton.disabled = false
  }
})

changeEmailButton.addEventListener('click', () => {
  codeForm.hidden = true
  emailForm.hidden = false
  codeInput.value = ''
  existingAccountRecoveryLink.hidden = true
  setStatus(
    'Enter the corrected email address. Changing it uses one correction.',
  )
  emailInput.focus()
})

retryHandoffButton.addEventListener('click', () => {
  if (!handoffDeepLink) return
  if (Date.now() < handoffExpiresAt) {
    window.location.href = handoffDeepLink
    return
  }
  pendingHandoffCode = opaqueToken()
  retryHandoffButton.disabled = true
  setStatus('Creating a fresh two-minute desktop handoff…')
  void api(`/invitations/claims/${claimId}/verify`, {
    method: 'POST',
    headers: { 'Idempotency-Key': idempotencyKey('invite-handoff-retry') },
    body: JSON.stringify({
      email: currentEmail,
      code: codeInput.value,
      handoffCode: pendingHandoffCode,
    }),
  })
    .then((result) => {
      handoffDeepLink = result.handoffDeepLink
      handoffExpiresAt = new Date(result.expiresAt).getTime()
      handoffCodeNode.textContent = pendingHandoffCode
      setStatus('A fresh desktop handoff is ready.')
      window.location.href = handoffDeepLink
    })
    .catch((error) => setStatus(error.message, 'error'))
    .finally(() => {
      retryHandoffButton.disabled = false
    })
})

copyHandoffButton.addEventListener('click', async () => {
  if (!pendingHandoffCode) return
  try {
    await navigator.clipboard.writeText(pendingHandoffCode)
    setStatus('One-time handoff code copied. Paste it into Debrix.')
  } catch {
    setStatus('Select and copy the one-time handoff code shown above.', 'error')
  }
})

initialize()
