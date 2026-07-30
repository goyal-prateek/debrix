# Desktop keyboard and state contract

Gate 8 makes the desktop Failure workflow operable without a pointer and gives
every safety-relevant state a stable, visible meaning.

## Keyboard path

1. `Tab` reaches **Skip to workspace**. Activating it focuses the current
   workspace heading.
2. Failure workspace tabs use one roving tab stop:
   - `ArrowRight` and `ArrowLeft` move and activate with wraparound.
   - `Home` activates **Evidence**.
   - `End` activates **Audit**.
   - `Tab` leaves the tab list for the selected panel.
3. Route, Failure, and Failure-tab changes focus the visible workspace heading
   so the new context is announced.
4. Dialogs trap focus, close with `Escape` unless a non-interruptible action is
   running, and restore focus to the invoking control.
5. Native required fields focus the first invalid value. Structured experiment
   constants return focus to the JSON editor when parsing fails.
6. A required update removes normal product views from the accessibility tree.
   Only update, authentication, diagnostics, recovery export, retry, and
   sign-out actions remain.

## Visible state contract

Evidence, investigation, experiment, validator, verification, and regression
states render through the same summary shape:

- human-readable label;
- stable machine code;
- explicit terminal and retryable meaning;
- an explicit **Blocks Fixed proof** marker when applicable;
- a plain-language explanation;
- the next safe action.

Unknown safety enums are rejected at typed boundaries. Inconclusive,
unavailable, failed, stale, cancelled, and control-failed states are never
collapsed into a successful or fixed presentation.

## Verification

Automated tests cover every state mapping, the roving-tab calculation, linked
tab/panel markup, and the shared state summary. The Gate 8 browser walkthrough
also verifies tab focus/selection synchronization, modal focus and Escape
behavior, skip navigation, required-update isolation, and a clean browser
console.
