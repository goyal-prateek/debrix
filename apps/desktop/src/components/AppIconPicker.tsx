import debrixLogoDark from "@debrix/design-system/assets/debrix-logo-dark.svg";
import debrixLogoLight from "@debrix/design-system/assets/debrix-logo-light.svg";
import { invoke } from "@tauri-apps/api/core";
import { Check } from "lucide-react";
import { useEffect, useState } from "react";
import type { AppIconPreference, AppSettings } from "../lib/types";
import { cn } from "./ui/cn";

const APP_ICONS: Array<{
  value: AppIconPreference;
  title: string;
  description: string;
  src: string;
}> = [
  {
    value: "light",
    title: "Light",
    description: "Cool off-white surface",
    src: debrixLogoLight,
  },
  {
    value: "dark",
    title: "Dark",
    description: "Low-glare ink surface",
    src: debrixLogoDark,
  },
];

export function AppIconPicker() {
  const [selected, setSelected] = useState<AppIconPreference>("dark");
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState<AppIconPreference | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void invoke<AppSettings>("get_app_settings")
      .then((settings) => {
        if (active) setSelected(settings.appIcon ?? "dark");
      })
      .catch((cause) => {
        if (active) setError(String(cause));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, []);

  const selectIcon = async (next: AppIconPreference) => {
    if (next === selected || loading || busy) return;
    const previous = selected;
    setSelected(next);
    setBusy(next);
    setError(null);
    try {
      const settings = await invoke<AppSettings>("set_app_icon", {
        appIcon: next,
      });
      setSelected(settings.appIcon ?? next);
    } catch (cause) {
      setSelected(previous);
      setError(String(cause));
    } finally {
      setBusy(null);
    }
  };

  return (
    <fieldset className="mt-6" aria-describedby="app-icon-description">
      <legend className="text-sm font-medium text-foreground">App icon</legend>
      <p
        id="app-icon-description"
        className="mt-1 text-xs leading-relaxed text-muted-foreground"
      >
        Choose the icon shown for Debrix in the macOS Dock. The change applies
        immediately and remains after relaunching.
      </p>
      <div className="mt-3 grid max-w-md grid-cols-2 gap-3">
        {APP_ICONS.map((option) => {
          const active = selected === option.value;
          const applying = busy === option.value;
          const disabled = loading || busy !== null;
          return (
            <label
              key={option.value}
              className={cn(
                "relative rounded-lg border bg-card p-4 shadow-low transition-colors has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-ring",
                disabled ? "cursor-wait" : "cursor-pointer",
                active
                  ? "border-ring ring-1 ring-ring/30"
                  : "border-border hover:border-border-hover",
              )}
            >
              <input
                type="radio"
                name="app-icon"
                value={option.value}
                checked={active}
                disabled={disabled}
                onChange={() => void selectIcon(option.value)}
                className="sr-only"
              />
              <span className="flex min-h-24 items-center justify-center rounded-md border border-border bg-background">
                <img
                  src={option.src}
                  alt=""
                  width={72}
                  height={72}
                  className="h-18 w-18"
                  decoding="async"
                />
              </span>
              <span className="mt-3 flex items-start gap-2">
                <span className="min-w-0 flex-1">
                  <span className="block text-sm font-medium text-foreground">
                    {option.title}
                  </span>
                  <span className="mt-0.5 block text-xs text-muted-foreground">
                    {applying ? "Applying…" : option.description}
                  </span>
                </span>
                {active ? (
                  <Check
                    size={15}
                    strokeWidth={2}
                    className="mt-0.5 shrink-0 text-verify"
                    aria-hidden
                  />
                ) : null}
              </span>
            </label>
          );
        })}
      </div>
      <p
        className={cn(
          "mt-2 min-h-4 text-xs",
          error ? "text-destructive" : "text-muted-foreground",
        )}
        role={error ? "alert" : "status"}
        aria-live="polite"
      >
        {error ? `Could not change the app icon: ${error}` : ""}
      </p>
    </fieldset>
  );
}
