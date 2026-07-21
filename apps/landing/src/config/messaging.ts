/**
 * Locked public marketing copy — keep aligned with Notion → Product → Positioning / Brand → Messaging
 */
export const messaging = {
  brand: "Debrix",
  identity: "the interactive debugger for AI agents",
  headline: "The interactive debugger for AI agents",
  subhead:
    "Open a failed run. Hold the evidence constant. Test one change at a time. Then verify the real fix with no overrides and save it as a regression.",
  antiLine:
    "Keep the tools that detect and monitor issues. Use Debrix when one failure needs a controlled local investigation.",
  offer:
    "Debrix is ready for controlled early access. We’re onboarding agent engineers in small batches so we can stay close to the debugging workflows that matter.",
  offerShort: "Selected engineers get their first three months of Pro free.",
  ctaLabel: "Join waitlist",
  loop: [
    {
      name: "Failure",
      title: "Own the failed execution",
      body: "Preserve the original evidence, the violated expectation, and every investigation decision in one durable Failure.",
    },
    {
      name: "Reproduce",
      title: "Hold the starting point still",
      body: "Reconstruct the baseline from recorded evidence so nondeterminism cannot move the failure before you test a hypothesis.",
    },
    {
      name: "Modify",
      title: "Run a controlled branch",
      body: "Change one event or input, label every recorded, edited, and live step, and use the outcome to narrow the fault boundary.",
    },
    {
      name: "Prevent",
      title: "Verify the actual fix",
      body: "Rerun the real code, prompt, schema, or policy change without exploratory overrides, then save the passing case as a regression.",
    },
  ],
  principles: [
    {
      name: "Local, in your runtime",
      body: "Evidence and experiments stay local while your existing agent and codebase continue to run normally.",
    },
    {
      name: "IDE-native",
      body: "Cursor, Claude Code, and Codex can inspect evidence and run your project’s existing workflow over MCP.",
    },
    {
      name: "Evidence-first",
      body: "Every branch keeps provenance. Your test, assertion, human verdict, or labelled judge defines success.",
    },
  ],
} as const;
