/**
 * Locked public marketing copy — keep aligned with Notion → Product → Positioning / Brand → Messaging
 */
export const messaging = {
  brand: "Debrix",
  identity: "the interactive debugger for AI agents",
  headline: "The interactive debugger for AI agents",
  subhead:
    "Debug failed agent runs with traces, tool mocking, replay, and IDE integration. Go from failure to a verified fix.",
  antiLine:
    "Not another observability dashboard. A debugger — like DevTools, for agents.",
  offer:
    "Join the waitlist for early access. Selected builders get their first year free.",
  offerShort: "Selected builders get their first year free.",
  ctaLabel: "Join waitlist",
  loop: [
    {
      name: "Observe",
      title: "See the full agent run",
      body: "See prompts, tool calls, MCP calls, and errors together, so you can find where the run went wrong.",
    },
    {
      name: "IDE MCP",
      title: "Pull the failed run into your IDE",
      body: "Let Cursor, Claude Code, or Codex inspect the real trace and help you patch what broke.",
    },
    {
      name: "Tool Mocker",
      title: "Break tools on purpose",
      body: "Simulate timeouts, errors, and fixed responses without hitting live services.",
    },
    {
      name: "Replay",
      title: "Reproduce the bug — then prove the fix",
      body: "Replay with recorded tool outputs to reproduce the bug. Patch it, replay again, and confirm it’s gone.",
    },
  ],
} as const;
