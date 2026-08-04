import { copyWithFeedback } from './copy-feedback.js'

export function mountUnsignedMacInstall(idPrefix) {
  const section = document.querySelector(`#${idPrefix}-unsigned-install`)
  const commandNode = document.querySelector(
    `#${idPrefix}-unsigned-install-command`,
  )
  const copyButton = document.querySelector(
    `#${idPrefix}-copy-unsigned-command`,
  )

  copyButton.addEventListener('click', () => {
    void copyWithFeedback(copyButton, commandNode.textContent.trim())
  })

  return {
    showFor(release) {
      section.hidden = release?.signingMode !== 'ADHOC'
    },
  }
}
