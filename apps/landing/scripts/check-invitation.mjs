import { readFile } from 'node:fs/promises'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const appRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const html = await readFile(path.join(appRoot, 'dist/invite/index.html'), 'utf8')
const browserModule = await readFile(
  path.join(appRoot, 'src/lib/invitation-flow.js'),
  'utf8',
)
const recoveryHtml = await readFile(
  path.join(appRoot, 'dist/recover/index.html'),
  'utf8',
)
const recoveryModule = await readFile(
  path.join(appRoot, 'src/lib/installer-recovery-flow.js'),
  'utf8',
)
const unsignedInstallModule = await readFile(
  path.join(appRoot, 'src/lib/unsigned-macos-install.js'),
  'utf8',
)
const copyFeedbackModule = await readFile(
  path.join(appRoot, 'src/lib/copy-feedback.js'),
  'utf8',
)

function assert(condition, message) {
  if (!condition) throw new Error(message)
}

assert(
  html.includes('content="noindex, nofollow, noarchive"'),
  'invite: must be noindex',
)
assert(
  html.includes('<meta name="referrer" content="no-referrer">'),
  'invite: must suppress referrers',
)
assert(
  html.includes('Content-Security-Policy'),
  'invite: must carry a document CSP',
)
assert(
  (html.match(/<h1\b/gi) ?? []).length === 1,
  'invite: expected exactly one h1',
)
assert(
  !html.includes('application/ld+json'),
  'invite: private page must not emit JSON-LD',
)
assert(
  !/(posthog|sentry|googletagmanager|google-analytics|segment\.com)/i.test(
    html,
  ),
  'invite: third-party telemetry must not be present',
)
assert(
  !/(localStorage|sessionStorage|document\.cookie)/.test(browserModule),
  'invite: browser code must not persist or inspect secrets',
)
const scrubIndex = browserModule.indexOf(
  "window.history.replaceState(null, '', '/invite')",
)
const fetchIndex = browserModule.indexOf('fetch(')
assert(
  scrubIndex >= 0 && fetchIndex >= 0 && scrubIndex < fetchIndex,
  'invite: fragment must be scrubbed before any network request',
)
assert(
  browserModule.includes("credentials: 'include'"),
  'invite: API requests must use the scoped HttpOnly cookie',
)
assert(
  html.includes('id="copy-checksum-button"'),
  'invite: release checksum must have a copy action',
)
assert(
  html.includes('Verify your email, then open Debrix signed in.') &&
    html.includes('Step 1 of 2') &&
    html.includes('Step 2 of 2'),
  'invite: browser-first verification sequence must be explicit',
)
assert(
  browserModule.includes("verifyStep.hidden = false") &&
    browserModule.includes('/invitations/claims/${claimId}/handoffs') &&
    !browserModule.includes("api('/invitations/probes'"),
  'invite: verification must precede install and claimed handoff must open the app',
)
for (const [page, idPrefix, markup, module] of [
  ['invite', 'invite', html, browserModule],
  ['recover', 'recovery', recoveryHtml, recoveryModule],
]) {
  assert(
    markup.includes(`${idPrefix}-unsigned-install-command`) &&
      markup.includes('xattr -dr com.apple.quarantine') &&
      markup.includes('&quot;/Applications/Debrix.app&quot;'),
    `${page}: ad-hoc builds must include the scoped Terminal fallback`,
  )
  assert(
    module.includes(`mountUnsignedMacInstall('${idPrefix}')`),
    `${page}: ad-hoc installation guidance must be wired to release metadata`,
  )
}
assert(
  copyFeedbackModule.includes("showCopyFeedback(button, 'Copied', 'success')") &&
    copyFeedbackModule.includes("showCopyFeedback(button, 'Copy failed', 'error')") &&
    !browserModule.includes("setStatus('One-time handoff code copied") &&
    !recoveryModule.includes("setStatus('One-time handoff code copied") &&
    !unsignedInstallModule.includes("setStatus('Terminal command copied"),
  'copy actions: feedback must stay in place instead of replacing page status',
)
assert(
  unsignedInstallModule.includes("release?.signingMode !== 'ADHOC'"),
  'unsigned install: Terminal fallback must appear only for ad-hoc releases',
)
assert(
  !/spctl\s+--master-disable|csrutil\s+disable/.test(
    `${html}\n${recoveryHtml}\n${unsignedInstallModule}`,
  ),
  'unsigned install: guidance must not disable macOS security globally',
)
assert(
  browserModule.includes('const sessionBrowserToken = opaqueToken()') &&
    browserModule.includes(
      "const sessionIdempotencyKey = idempotencyKey('invite-session')",
    ),
  'invite: invitation-session retries must reuse caller-generated capabilities',
)
assert(
  browserModule.includes("'https://api.debrix.io/www/desktop-gate/v1'"),
  'invite: browser must talk only to the Debrix API',
)
assert(
  !/(supabase|amazonaws\.com|s3[.-])/i.test(browserModule),
  'invite: browser module must not know Supabase or S3',
)
assert(
  recoveryHtml.includes('content="noindex, nofollow, noarchive"') &&
    recoveryHtml.includes('<meta name="referrer" content="no-referrer">'),
  'recover: must be noindex and suppress referrers',
)
assert(
  (recoveryHtml.match(/<h1\b/gi) ?? []).length === 1,
  'recover: expected exactly one h1',
)
assert(
  !/(posthog|sentry|googletagmanager|google-analytics|segment\.com)/i.test(
    recoveryHtml,
  ),
  'recover: third-party telemetry must not be present',
)
assert(
  !/(localStorage|sessionStorage|document\.cookie)/.test(recoveryModule),
  'recover: browser code must not persist or inspect credentials',
)
assert(
  recoveryModule.includes("credentials: 'include'") &&
    recoveryModule.includes(
      "'https://api.debrix.io/www/desktop-gate/v1'",
    ),
  'recover: browser must use the scoped cookie and Debrix API',
)
assert(
  !/(supabase|amazonaws\.com|s3[.-])/i.test(recoveryModule),
  'recover: browser module must not know Supabase or S3',
)

const sitemapIndex = await readFile(
  path.join(appRoot, 'dist/sitemap-index.xml'),
  'utf8',
)
const sitemapNames = [
  ...sitemapIndex.matchAll(/<loc>[^<]*\/([^/]+\.xml)<\/loc>/g),
].map((match) => match[1])
const sitemap = (
  await Promise.all(
    sitemapNames.map((name) =>
      readFile(path.join(appRoot, 'dist', name), 'utf8'),
    ),
  )
).join('\n')
assert(!sitemap.includes('/invite'), 'invite: must not appear in the sitemap')
assert(!sitemap.includes('/recover'), 'recover: must not appear in the sitemap')

console.log('Private invitation and installer recovery page contracts are valid.')
