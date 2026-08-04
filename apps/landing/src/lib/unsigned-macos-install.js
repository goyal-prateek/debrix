export function mountUnsignedMacInstall(idPrefix, setStatus) {
  const section = document.querySelector(`#${idPrefix}-unsigned-install`)
  const commandNode = document.querySelector(
    `#${idPrefix}-unsigned-install-command`,
  )
  const copyButton = document.querySelector(
    `#${idPrefix}-copy-unsigned-command`,
  )

  copyButton.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(commandNode.textContent.trim())
      setStatus('Terminal command copied.')
    } catch {
      setStatus('Select and copy the Terminal command shown above.', 'error')
    }
  })

  return {
    showFor(release) {
      section.hidden = release?.signingMode !== 'ADHOC'
    },
  }
}
