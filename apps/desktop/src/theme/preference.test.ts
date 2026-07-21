import { describe, expect, it } from "vitest";
import {
  COLOR_SCHEME_STORAGE_KEY,
  LEGACY_THEME_STORAGE_KEY,
  readStoredColorSchemePreference,
  resolveColorScheme,
} from "./preference";

function memoryStorage(initial: Record<string, string> = {}) {
  const values = new Map(Object.entries(initial));
  return {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => values.set(key, value),
    removeItem: (key: string) => values.delete(key),
    values,
  };
}

describe("color scheme preference", () => {
  it("defaults new users to system", () => {
    expect(readStoredColorSchemePreference(memoryStorage())).toBe("system");
  });

  it("migrates the legacy debrix.theme preference", () => {
    const storage = memoryStorage({ [LEGACY_THEME_STORAGE_KEY]: "light" });

    expect(readStoredColorSchemePreference(storage)).toBe("light");
    expect(storage.values.get(COLOR_SCHEME_STORAGE_KEY)).toBe("light");
    expect(storage.values.has(LEGACY_THEME_STORAGE_KEY)).toBe(false);
  });

  it("prefers the current key over a legacy value", () => {
    const storage = memoryStorage({
      [COLOR_SCHEME_STORAGE_KEY]: "system",
      [LEGACY_THEME_STORAGE_KEY]: "dark",
    });

    expect(readStoredColorSchemePreference(storage)).toBe("system");
  });

  it("resolves system against the operating-system scheme", () => {
    expect(resolveColorScheme("system", true)).toBe("dark");
    expect(resolveColorScheme("system", false)).toBe("light");
    expect(resolveColorScheme("light", true)).toBe("light");
    expect(resolveColorScheme("dark", false)).toBe("dark");
  });
});
