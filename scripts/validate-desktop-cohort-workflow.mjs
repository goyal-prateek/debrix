#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const root = path.resolve(import.meta.dirname, "..");
const workflow = fs.readFileSync(
  path.join(root, ".github/workflows/desktop-cohort.yml"),
  "utf8",
);

function requireContract(condition, code) {
  if (!condition) {
    console.error(`Desktop cohort workflow contract failed: ${code}`);
    process.exit(1);
  }
}

for (const value of [
  "workflow_dispatch:",
  "name: desktop-production",
  "Type APPLY",
  'test "$COHORT_CONFIRMATION" = "APPLY"',
  "set +x",
  "--max-filesize 65536",
  'Idempotency-Key: cohort-${GITHUB_RUN_ID}-${GITHUB_RUN_ATTEMPT}-${COHORT_ACTION}',
  "/admin/accounts/invites",
  "/admin/accounts/$COHORT_ACCOUNT_ID/revoke",
  "/admin/accounts/$COHORT_ACCOUNT_ID/device-limit",
  "/admin/installations/$COHORT_INSTALLATION_ID/revoke",
]) {
  requireContract(workflow.includes(value), `MISSING_${value.replace(/\W+/g, "_")}`);
}

requireContract(
  workflow.includes(
    "DESKTOP_GATE_PUBLISHER_TOKEN: ${{ secrets.DESKTOP_GATE_PUBLISHER_TOKEN }}",
  ),
  "PUBLISHER_TOKEN_NOT_FROM_PROTECTED_SECRET",
);
requireContract(
  !/workflow_dispatch:[\s\S]*DESKTOP_GATE_PUBLISHER_TOKEN/.test(
    workflow.slice(
      workflow.indexOf("workflow_dispatch:"),
      workflow.indexOf("\npermissions:"),
    ),
  ),
  "PUBLISHER_TOKEN_MUST_NOT_BE_AN_INPUT",
);
requireContract(!/\bset\s+-x\b/.test(workflow), "SHELL_TRACE_MUST_STAY_DISABLED");
requireContract(
  !/echo[^\n]*\$COHORT_EMAIL/.test(workflow),
  "RAW_EMAIL_MUST_NOT_ENTER_SUMMARY",
);
requireContract(
  !/echo[^\n]*\$DESKTOP_GATE_PUBLISHER_TOKEN/.test(workflow),
  "PUBLISHER_TOKEN_MUST_NOT_ENTER_LOGS",
);

console.log("Desktop private-cohort workflow contract is valid");
