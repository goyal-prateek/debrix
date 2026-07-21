import { Check, Monitor, Moon, Sun, type LucideIcon } from "lucide-react";
import { useTheme, type ThemePreference } from "../theme/theme";
import { AppIconPicker } from "./AppIconPicker";
import { cn } from "./ui/cn";

const choices: Array<{
  value: ThemePreference;
  title: string;
  description: string;
  icon: LucideIcon;
}> = [
  {
    value: "system",
    title: "System",
    description: "Match this device and follow live operating-system changes.",
    icon: Monitor,
  },
  {
    value: "light",
    title: "Light",
    description: "Use the cool off-white Debrix workspace.",
    icon: Sun,
  },
  {
    value: "dark",
    title: "Dark",
    description: "Use the low-glare ink Debrix workspace.",
    icon: Moon,
  },
];

export function AppearancePanel() {
  const { preference, resolved, setPreference } = useTheme();

  return (
    <div className="h-full overflow-auto">
      <div className="mx-auto max-w-4xl px-6 py-6">
        <div className="mb-6 max-w-2xl">
          <p className="text-[10px] font-medium uppercase tracking-[0.16em] text-muted-foreground">
            Settings
          </p>
          <h2 className="mt-1 font-display text-2xl font-semibold tracking-tight text-foreground">
            Appearance
          </h2>
          <p className="mt-2 text-sm leading-relaxed text-muted-foreground">
            Debrix keeps its visual identity separate from the color scheme, so
            future themes can add their own light and dark modes without
            changing product components.
          </p>
        </div>

        <fieldset>
          <legend className="mb-3 text-sm font-medium text-foreground">
            Color scheme
          </legend>
          <div className="grid gap-3 md:grid-cols-3">
            {choices.map((choice) => {
              const Icon = choice.icon;
              const active = preference === choice.value;
              return (
                <label
                  key={choice.value}
                  className={cn(
                    "relative cursor-pointer rounded-lg border bg-card p-4 shadow-low transition-colors has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-ring",
                    active
                      ? "border-ring ring-1 ring-ring/30"
                      : "border-border hover:border-border-hover",
                  )}
                >
                  <input
                    type="radio"
                    name="color-scheme"
                    value={choice.value}
                    checked={active}
                    onChange={() => setPreference(choice.value)}
                    className="sr-only"
                  />
                  <span className="flex items-start gap-3">
                    <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-md bg-muted text-foreground">
                      <Icon size={18} strokeWidth={1.75} aria-hidden />
                    </span>
                    <span className="min-w-0 flex-1">
                      <span className="flex items-center gap-2 text-sm font-medium text-foreground">
                        {choice.title}
                        {active ? (
                          <Check
                            size={14}
                            strokeWidth={2}
                            className="text-verify"
                            aria-hidden
                          />
                        ) : null}
                      </span>
                      <span className="mt-1 block text-xs leading-relaxed text-muted-foreground">
                        {choice.description}
                      </span>
                    </span>
                  </span>
                </label>
              );
            })}
          </div>
        </fieldset>

        <div className="mt-6 rounded-lg border border-border bg-card p-4 shadow-low">
          <p className="text-sm font-medium text-foreground">Resolved scheme</p>
          <p className="mt-1 text-xs text-muted-foreground">
            The workspace is currently rendering in <strong>{resolved}</strong>
            {preference === "system" ? " based on your system preference" : ""}.
          </p>
        </div>

        <AppIconPicker />
      </div>
    </div>
  );
}
