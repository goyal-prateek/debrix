import { createApp, nextTick } from 'vue'
import WaitlistDialog from '@/components/vue/WaitlistDialog.vue'

let mounted = false

export async function mountWaitlistDialog(root: HTMLElement) {
  if (mounted) return

  createApp(WaitlistDialog).mount(root)
  mounted = true
  await nextTick()
}
