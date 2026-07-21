import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import { Check, ChevronDown, Monitor, Moon, Sun } from "lucide-react";
import type { ComponentType } from "react";
import { useTheme, type ThemePreference } from "./theme";

const OPTIONS: Array<{
  value: ThemePreference;
  label: string;
  description: string;
  icon: ComponentType<{ size?: number; strokeWidth?: number }>;
}> = [
  {
    value: "system",
    label: "System",
    description: "Follow your operating system",
    icon: Monitor,
  },
  {
    value: "light",
    label: "Light",
    description: "Use the light color scheme",
    icon: Sun,
  },
  {
    value: "dark",
    label: "Dark",
    description: "Use the dark color scheme",
    icon: Moon,
  },
];

export function ThemeToggle({ showLabel = false }: { showLabel?: boolean }) {
  const { preference, resolved, setPreference } = useTheme();
  const active = OPTIONS.find((option) => option.value === preference)!;
  const ActiveIcon = active.icon;

  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger asChild>
        <button
          type="button"
          className={
            showLabel
              ? "flex h-9 w-full cursor-pointer items-center gap-2 rounded-md border border-border bg-control px-2.5 text-sm text-foreground shadow-low transition-colors hover:bg-surface-hover"
              : "flex h-9 w-full cursor-pointer items-center justify-center rounded-md border border-border bg-control text-muted-foreground shadow-low transition-colors hover:bg-surface-hover hover:text-foreground"
          }
          aria-label={`Appearance: ${active.label}. Resolved ${resolved}.`}
          title={`Appearance: ${active.label}`}
        >
          <ActiveIcon size={16} strokeWidth={1.75} />
          {showLabel ? (
            <>
              <span className="min-w-0 flex-1 truncate text-left">
                {active.label}
              </span>
              <ChevronDown size={14} strokeWidth={1.75} aria-hidden />
            </>
          ) : null}
        </button>
      </DropdownMenu.Trigger>

      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align="start"
          side="right"
          sideOffset={8}
          collisionPadding={8}
          className="z-[var(--z-dropdown)] min-w-56 rounded-lg border border-border bg-popover p-1.5 text-popover-foreground shadow-high"
        >
          <DropdownMenu.Label className="px-2 py-1.5 text-[10px] font-medium uppercase tracking-[0.14em] text-muted-foreground">
            Color scheme
          </DropdownMenu.Label>
          <DropdownMenu.RadioGroup
            value={preference}
            onValueChange={(value) =>
              setPreference(value as ThemePreference)
            }
          >
            {OPTIONS.map((option) => {
              const Icon = option.icon;
              return (
                <DropdownMenu.RadioItem
                  key={option.value}
                  value={option.value}
                  className="relative flex cursor-pointer select-none items-center gap-2 rounded-md px-2 py-2 pr-7 outline-none data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground"
                >
                  <Icon size={16} strokeWidth={1.75} aria-hidden />
                  <span className="flex min-w-0 flex-1 flex-col">
                    <span className="text-sm font-medium">{option.label}</span>
                    <span className="text-[11px] text-muted-foreground">
                      {option.description}
                    </span>
                  </span>
                  <DropdownMenu.ItemIndicator className="absolute right-2">
                    <Check size={14} strokeWidth={2} aria-hidden />
                  </DropdownMenu.ItemIndicator>
                </DropdownMenu.RadioItem>
              );
            })}
          </DropdownMenu.RadioGroup>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
