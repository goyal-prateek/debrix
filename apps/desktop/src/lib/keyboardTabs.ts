export type TabNavigationKey =
  | "ArrowLeft"
  | "ArrowRight"
  | "Home"
  | "End";

export function nextTabForKey<T extends string>(
  tabs: readonly T[],
  current: T,
  key: string,
): T | null {
  const index = tabs.indexOf(current);
  if (index < 0 || tabs.length === 0) return null;
  switch (key as TabNavigationKey) {
    case "ArrowLeft":
      return tabs[(index - 1 + tabs.length) % tabs.length];
    case "ArrowRight":
      return tabs[(index + 1) % tabs.length];
    case "Home":
      return tabs[0];
    case "End":
      return tabs[tabs.length - 1];
    default:
      return null;
  }
}
