export interface GuideSummary {
  slug: 'debug-ai-agent-tool-calls' | 'ai-agent-replay-and-tracing'
  title: string
  description: string
  eyebrow: string
}

export const guides = [
  {
    slug: 'debug-ai-agent-tool-calls',
    title: 'How to Debug AI Agent Tool Calls',
    description:
      'Inspect tool arguments and results, reproduce the failure, test one controlled change, and verify the real fix.',
    eyebrow: 'Tool-call debugging',
  },
  {
    slug: 'ai-agent-replay-and-tracing',
    title: 'AI Agent Replay and Tracing Guide',
    description:
      'Understand what tracing records, what replay can prove, and how to keep diagnostic evidence separate from the production fix.',
    eyebrow: 'Replay and tracing',
  },
] as const satisfies readonly GuideSummary[]

export function guidePath(guide: GuideSummary) {
  return `/guides/${guide.slug}`
}
