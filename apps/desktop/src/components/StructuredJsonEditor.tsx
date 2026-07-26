import { LockKeyhole } from "lucide-react";
import { useId } from "react";

type Props = {
  value: unknown;
  onChange: (value: unknown) => void;
  label?: string;
  depth?: number;
};

function valueType(value: unknown): string {
  if (value === null) return "null";
  if (Array.isArray(value)) return "array";
  return typeof value;
}

const controlClass =
  "w-full rounded-md border border-input bg-control px-3 py-2 text-xs text-fg outline-none transition-colors duration-150 focus:border-ring focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring motion-reduce:transition-none";

export function StructuredJsonEditor({
  value,
  onChange,
  label = "Value",
  depth = 0,
}: Props) {
  const id = useId();
  const kind = valueType(value);
  const nestedClass =
    depth === 0
      ? "space-y-2"
      : "space-y-2 rounded-md border border-border bg-bg/50 p-2.5";

  if (typeof value === "string") {
    return (
      <label className="block" htmlFor={id}>
        <span className="mb-1 flex items-center gap-1.5 text-[10px] font-medium text-muted-foreground">
          {label}
          <span className="font-mono uppercase">{kind}</span>
        </span>
        <textarea
          id={id}
          rows={value.length > 120 || value.includes("\n") ? 4 : 2}
          value={value}
          onChange={(event) => onChange(event.currentTarget.value)}
          className={`${controlClass} resize-y`}
        />
      </label>
    );
  }

  if (typeof value === "number") {
    return (
      <label className="block" htmlFor={id}>
        <span className="mb-1 flex items-center gap-1.5 text-[10px] font-medium text-muted-foreground">
          {label}
          <span className="font-mono uppercase">{kind}</span>
        </span>
        <input
          id={id}
          type="number"
          step="any"
          value={value}
          onChange={(event) => {
            const next = Number(event.currentTarget.value);
            if (Number.isFinite(next)) onChange(next);
          }}
          className={controlClass}
        />
      </label>
    );
  }

  if (typeof value === "boolean") {
    return (
      <label className="block" htmlFor={id}>
        <span className="mb-1 flex items-center gap-1.5 text-[10px] font-medium text-muted-foreground">
          {label}
          <span className="font-mono uppercase">{kind}</span>
        </span>
        <select
          id={id}
          value={String(value)}
          onChange={(event) => onChange(event.currentTarget.value === "true")}
          className={controlClass}
        >
          <option value="true">true</option>
          <option value="false">false</option>
        </select>
      </label>
    );
  }

  if (value === null) {
    return (
      <div className="rounded-md border border-border bg-control px-3 py-2">
        <span className="flex items-center gap-1.5 text-[10px] font-medium text-muted-foreground">
          {label}
          <LockKeyhole size={11} aria-hidden />
          <span className="font-mono uppercase">null · type locked</span>
        </span>
      </div>
    );
  }

  if (Array.isArray(value)) {
    return (
      <fieldset className={nestedClass}>
        <legend className="px-1 text-[10px] font-medium text-muted-foreground">
          {label} · <span className="font-mono uppercase">array</span> ·{" "}
          {value.length} items
        </legend>
        {value.length ? (
          value.map((item, index) => (
            <StructuredJsonEditor
              key={index}
              value={item}
              label={`Item ${index + 1} · position locked`}
              depth={depth + 1}
              onChange={(nextItem) => {
                const next = [...value];
                next[index] = nextItem;
                onChange(next);
              }}
            />
          ))
        ) : (
          <p className="text-[10px] text-muted-foreground">
            Empty recorded array. Its shape is locked.
          </p>
        )}
      </fieldset>
    );
  }

  if (typeof value === "object") {
    const entries = Object.entries(value as Record<string, unknown>);
    return (
      <fieldset className={nestedClass}>
        <legend className="px-1 text-[10px] font-medium text-muted-foreground">
          {label} · <span className="font-mono uppercase">object</span>
        </legend>
        {entries.length ? (
          entries.map(([key, item]) => (
            <div key={key}>
              <div className="mb-1 flex items-center gap-1 text-[9px] uppercase tracking-wider text-muted-foreground">
                <LockKeyhole size={10} aria-hidden />
                key locked
              </div>
              <StructuredJsonEditor
                value={item}
                label={key}
                depth={depth + 1}
                onChange={(nextItem) =>
                  onChange({
                    ...(value as Record<string, unknown>),
                    [key]: nextItem,
                  })
                }
              />
            </div>
          ))
        ) : (
          <p className="text-[10px] text-muted-foreground">
            Empty recorded object. Its shape is locked.
          </p>
        )}
      </fieldset>
    );
  }

  return null;
}
