export function paneRelativeScrollTop({
  containerScrollTop,
  containerTop,
  targetTop,
  offset = 16,
}: {
  containerScrollTop: number;
  containerTop: number;
  targetTop: number;
  offset?: number;
}): number {
  return Math.max(
    0,
    containerScrollTop + targetTop - containerTop - offset,
  );
}

export function scrollWithinPane(
  target: HTMLElement,
  pane: HTMLElement,
  behavior: ScrollBehavior,
): void {
  pane.scrollTo({
    top: paneRelativeScrollTop({
      containerScrollTop: pane.scrollTop,
      containerTop: pane.getBoundingClientRect().top,
      targetTop: target.getBoundingClientRect().top,
    }),
    behavior,
  });
  target.focus({ preventScroll: true });
}
