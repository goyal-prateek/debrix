import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { FailureWorkspaceTabs } from "./FailureWorkspace";

describe("FailureWorkspaceTabs", () => {
  it("exposes one selected, tabbable tab and linked panels", () => {
    const html = renderToStaticMarkup(
      <FailureWorkspaceTabs
        view="verification"
        onActivate={() => undefined}
      />,
    );

    expect(html).toContain('role="tablist"');
    expect(html.match(/role="tab"/g)).toHaveLength(4);
    expect(html).toContain(
      'aria-controls="failure-panel-verification" id="failure-tab-verification" type="button" role="tab" aria-selected="true" tabindex="0"',
    );
    expect(html).toContain(
      'aria-controls="failure-panel-evidence" id="failure-tab-evidence" type="button" role="tab" aria-selected="false" tabindex="-1"',
    );
  });
});
