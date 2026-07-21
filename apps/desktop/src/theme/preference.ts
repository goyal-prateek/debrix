export type ColorSchemePreference = "system" | "light" | "dark";
export type ResolvedColorScheme = "light" | "dark";

export const COLOR_SCHEME_STORAGE_KEY = "debrix.color-scheme";
export const LEGACY_THEME_STORAGE_KEY = "debrix.theme";

type StorageReader = Pick<Storage, "getItem"> &
  Partial<Pick<Storage, "setItem" | "removeItem">>;

export function isColorSchemePreference(
  value: string | null,
): value is ColorSchemePreference {
  return value === "system" || value === "light" || value === "dark";
}
export function readStoredColorSchemePreference(
  storage: StorageReader | null,
): ColorSchemePreference {
  if (!storage) return "system";

  try {
    const stored = storage.getItem(COLOR_SCHEME_STORAGE_KEY);
    if (isColorSchemePreference(stored)) return stored;

    const legacy = storage.getItem(LEGACY_THEME_STORAGE_KEY);
    if (isColorSchemePreference(legacy)) {
      storage.setItem?.(COLOR_SCHEME_STORAGE_KEY, legacy);
      storage.removeItem?.(LEGACY_THEME_STORAGE_KEY);
      return legacy;
    }
  } catch {
    // Storage can be unavailable in hardened WebViews. System remains safe.
  }

  return "system";
}

export function resolveColorScheme(
  preference: ColorSchemePreference,
  systemDark: boolean,
): ResolvedColorScheme {
  if (preference === "light" || preference === "dark") return preference;
  return systemDark ? "dark" : "light";
}
