export const WORKSPACE_HEADING_ID = "workspace-heading";

type FocusTarget = {
  focus: () => void;
};

type DocumentLike = {
  getElementById: (id: string) => FocusTarget | null;
};

export function focusWorkspaceHeading(documentLike: DocumentLike): boolean {
  const heading = documentLike.getElementById(WORKSPACE_HEADING_ID);
  if (!heading) return false;
  heading.focus();
  return true;
}
