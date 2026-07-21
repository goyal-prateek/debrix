import { useEffect, useMemo, useRef, useState } from "react";
import {
  Calendar,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
} from "lucide-react";
import {
  formatTimeRangeLabel,
  RELATIVE_TIME_PRESETS,
} from "../lib/time";
import type { RelativeTimeRange, TraceFilters } from "../lib/types";

type Props = {
  filters: TraceFilters;
  viewFromNs: number;
  viewToNs: number;
  onApply: (next: TraceFilters) => void;
};

type Tab = "relative" | "custom";
type Field = "start" | "end";

const WEEKDAYS = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"] as const;

function startOfDay(d: Date): Date {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate());
}

function sameDay(a: Date, b: Date): boolean {
  return (
    a.getFullYear() === b.getFullYear() &&
    a.getMonth() === b.getMonth() &&
    a.getDate() === b.getDate()
  );
}

function addMonths(d: Date, n: number): Date {
  return new Date(d.getFullYear(), d.getMonth() + n, 1);
}

function withDateKeptTime(base: Date, day: Date): Date {
  return new Date(
    day.getFullYear(),
    day.getMonth(),
    day.getDate(),
    base.getHours(),
    base.getMinutes(),
    base.getSeconds(),
    base.getMilliseconds(),
  );
}

function formatDisplayDateTime(d: Date): string {
  return d.toLocaleString(undefined, {
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

function formatMonthTitle(d: Date): string {
  return d.toLocaleString(undefined, { month: "short", year: "numeric" });
}

function nsToDate(ns: number): Date {
  return new Date(ns / 1_000_000);
}

function dateToNs(d: Date): number {
  return d.getTime() * 1_000_000;
}

function pad2(n: number): string {
  return String(n).padStart(2, "0");
}

function timeParts(d: Date): { h: string; m: string; s: string } {
  return {
    h: pad2(d.getHours()),
    m: pad2(d.getMinutes()),
    s: pad2(d.getSeconds()),
  };
}

function applyTimeParts(
  d: Date,
  h: string,
  m: string,
  s: string,
): Date | null {
  const hh = Number(h);
  const mm = Number(m);
  const ss = Number(s);
  if (
    !Number.isInteger(hh) ||
    !Number.isInteger(mm) ||
    !Number.isInteger(ss) ||
    hh < 0 ||
    hh > 23 ||
    mm < 0 ||
    mm > 59 ||
    ss < 0 ||
    ss > 59
  ) {
    return null;
  }
  const next = new Date(d);
  next.setHours(hh, mm, ss, 0);
  return next;
}

/** Build a 6×7 grid of days for a month view (includes leading/trailing days). */
function monthGrid(month: Date): Date[] {
  const first = new Date(month.getFullYear(), month.getMonth(), 1);
  const start = new Date(first);
  start.setDate(1 - first.getDay());
  const cells: Date[] = [];
  for (let i = 0; i < 42; i++) {
    const d = new Date(start);
    d.setDate(start.getDate() + i);
    cells.push(d);
  }
  return cells;
}

function MonthCalendar({
  month,
  rangeStart,
  rangeEnd,
  onSelectDay,
  showLeftNav,
  showRightNav,
  onPrev,
  onNext,
}: {
  month: Date;
  rangeStart: Date;
  rangeEnd: Date;
  onSelectDay: (day: Date) => void;
  showLeftNav?: boolean;
  showRightNav?: boolean;
  onPrev?: () => void;
  onNext?: () => void;
}) {
  const cells = useMemo(() => monthGrid(month), [month]);
  const monthIndex = month.getMonth();

  return (
    <div className="min-w-0 flex-1">
      <div className="mb-2 flex items-center justify-between gap-2">
        {showLeftNav ? (
          <button
            type="button"
            onClick={onPrev}
            className="cursor-pointer rounded p-1 text-muted-foreground transition-colors duration-150 hover:bg-surface-hover hover:text-fg"
            aria-label="Previous month"
          >
            <ChevronLeft size={14} strokeWidth={1.75} />
          </button>
        ) : (
          <span className="w-6" />
        )}
        <span className="text-xs font-medium text-fg">
          {formatMonthTitle(month)}
        </span>
        {showRightNav ? (
          <button
            type="button"
            onClick={onNext}
            className="cursor-pointer rounded p-1 text-muted-foreground transition-colors duration-150 hover:bg-surface-hover hover:text-fg"
            aria-label="Next month"
          >
            <ChevronRight size={14} strokeWidth={1.75} />
          </button>
        ) : (
          <span className="w-6" />
        )}
      </div>
      <div className="mb-1 grid grid-cols-7 gap-0.5">
        {WEEKDAYS.map((d) => (
          <div
            key={d}
            className="py-0.5 text-center text-[10px] font-medium text-muted-foreground"
          >
            {d}
          </div>
        ))}
      </div>
      <div className="grid grid-cols-7 gap-0.5">
        {cells.map((day) => {
          const inMonth = day.getMonth() === monthIndex;
          const isEndpoint =
            sameDay(day, rangeStart) || sameDay(day, rangeEnd);
          const inRange =
            startOfDay(day).getTime() >= startOfDay(rangeStart).getTime() &&
            startOfDay(day).getTime() <= startOfDay(rangeEnd).getTime();
          return (
            <button
              key={`${day.getFullYear()}-${day.getMonth()}-${day.getDate()}`}
              type="button"
              onClick={() => onSelectDay(day)}
              className={
                isEndpoint
                  ? "aspect-square cursor-pointer rounded-md bg-accent text-xs font-medium text-primary-foreground"
                  : inRange && inMonth
                    ? "aspect-square cursor-pointer rounded-md bg-accent/15 text-xs text-fg transition-colors duration-150 hover:bg-accent/25"
                    : inMonth
                      ? "aspect-square cursor-pointer rounded-md text-xs text-fg transition-colors duration-150 hover:bg-surface-hover"
                      : "aspect-square cursor-pointer rounded-md text-xs text-muted-foreground/40 transition-colors duration-150 hover:bg-surface-hover hover:text-muted-foreground"
              }
            >
              {day.getDate()}
            </button>
          );
        })}
      </div>
    </div>
  );
}

function DateTimeField({
  label,
  value,
  active,
  onFocus,
  onChange,
}: {
  label: string;
  value: Date;
  active: boolean;
  onFocus: () => void;
  onChange: (next: Date) => void;
}) {
  const t = timeParts(value);
  const [h, setH] = useState(t.h);
  const [m, setM] = useState(t.m);
  const [s, setS] = useState(t.s);

  useEffect(() => {
    const next = timeParts(value);
    setH(next.h);
    setM(next.m);
    setS(next.s);
  }, [value]);

  const commitTime = (nh: string, nm: string, ns: string) => {
    const next = applyTimeParts(value, nh, nm, ns);
    if (next) onChange(next);
  };

  return (
    <div className="min-w-0 flex-1">
      <p className="mb-1 text-[10px] uppercase tracking-wider text-muted-foreground">
        {label}
      </p>
      <button
        type="button"
        onClick={onFocus}
        className={
          active
            ? "mb-1.5 w-full cursor-pointer rounded-md border border-ring bg-inset px-2.5 py-2 text-left font-mono text-sm text-fg"
            : "mb-1.5 w-full cursor-pointer rounded-md border border-border-strong bg-inset px-2.5 py-2 text-left font-mono text-sm text-fg transition-colors duration-150 hover:border-border-hover"
        }
      >
        {formatDisplayDateTime(value)}
      </button>
      <div className="flex items-center gap-1 font-mono text-xs text-muted-foreground">
        <span className="mr-1 text-[10px] uppercase tracking-wider">Time</span>
        <input
          type="text"
          inputMode="numeric"
          maxLength={2}
          value={h}
          onFocus={onFocus}
          onChange={(e) => setH(e.target.value.replace(/\D/g, "").slice(0, 2))}
          onBlur={() => commitTime(h.padStart(2, "0"), m, s)}
          className="w-8 rounded border border-border bg-surface px-1 py-0.5 text-center text-fg outline-none focus:border-ring"
          aria-label={`${label} hours`}
        />
        <span>:</span>
        <input
          type="text"
          inputMode="numeric"
          maxLength={2}
          value={m}
          onFocus={onFocus}
          onChange={(e) => setM(e.target.value.replace(/\D/g, "").slice(0, 2))}
          onBlur={() => commitTime(h, m.padStart(2, "0"), s)}
          className="w-8 rounded border border-border bg-surface px-1 py-0.5 text-center text-fg outline-none focus:border-ring"
          aria-label={`${label} minutes`}
        />
        <span>:</span>
        <input
          type="text"
          inputMode="numeric"
          maxLength={2}
          value={s}
          onFocus={onFocus}
          onChange={(e) => setS(e.target.value.replace(/\D/g, "").slice(0, 2))}
          onBlur={() => commitTime(h, m, s.padStart(2, "0"))}
          className="w-8 rounded border border-border bg-surface px-1 py-0.5 text-center text-fg outline-none focus:border-ring"
          aria-label={`${label} seconds`}
        />
      </div>
    </div>
  );
}

export function TimeRangePicker({
  filters,
  viewFromNs,
  viewToNs,
  onApply,
}: Props) {
  const [open, setOpen] = useState(false);
  const [tab, setTab] = useState<Tab>(
    filters.timeRange === "custom" ? "custom" : "relative",
  );
  const [start, setStart] = useState(() => nsToDate(viewFromNs));
  const [end, setEnd] = useState(() => nsToDate(viewToNs));
  const [activeField, setActiveField] = useState<Field>("start");
  const [leftMonth, setLeftMonth] = useState(
    () => new Date(new Date().getFullYear(), new Date().getMonth(), 1),
  );
  const rootRef = useRef<HTMLDivElement>(null);
  const wasOpenRef = useRef(false);

  // Seed draft state only on open (false → true). Live mode updates
  // viewFromNs/viewToNs every few seconds; re-syncing on those would snap the
  // Custom tab back to Relative while the user is editing.
  useEffect(() => {
    const justOpened = open && !wasOpenRef.current;
    wasOpenRef.current = open;
    if (!justOpened) return;
    setTab(filters.timeRange === "custom" ? "custom" : "relative");
    const fromNs =
      filters.timeRange === "custom" && filters.customFromNs != null
        ? filters.customFromNs
        : viewFromNs;
    const toNs =
      filters.timeRange === "custom" && filters.customToNs != null
        ? filters.customToNs
        : viewToNs;
    const from = nsToDate(fromNs);
    const to = nsToDate(toNs > fromNs ? toNs : fromNs + 60_000_000_000);
    setStart(from);
    setEnd(to);
    setActiveField("start");
    setLeftMonth(new Date(from.getFullYear(), from.getMonth(), 1));
  }, [open, filters, viewFromNs, viewToNs]);

  useEffect(() => {
    if (!open) return;
    const onDoc = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onDoc);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDoc);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const label = formatTimeRangeLabel(
    filters.timeRange,
    filters.customFromNs,
    filters.customToNs,
  );

  const applyRelative = (id: RelativeTimeRange | "all") => {
    onApply({
      ...filters,
      timeRange: id,
      customFromNs: null,
      customToNs: null,
    });
    setOpen(false);
  };

  const applyCustom = () => {
    if (end.getTime() <= start.getTime()) return;
    onApply({
      ...filters,
      timeRange: "custom",
      customFromNs: dateToNs(start),
      customToNs: dateToNs(end),
    });
    setOpen(false);
  };

  const onSelectDay = (day: Date) => {
    if (activeField === "start") {
      const next = withDateKeptTime(start, day);
      setStart(next);
      if (next.getTime() >= end.getTime()) {
        setEnd(new Date(next.getTime() + 60_000));
      }
      setActiveField("end");
    } else {
      const next = withDateKeptTime(end, day);
      if (next.getTime() <= start.getTime()) {
        setStart(new Date(next.getTime() - 60_000));
      }
      setEnd(next);
    }
  };

  const isActive = (id: RelativeTimeRange | "all") =>
    filters.timeRange === id;

  const rightMonth = addMonths(leftMonth, 1);
  const customValid = end.getTime() > start.getTime();

  return (
    <div ref={rootRef} className="relative shrink-0">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        aria-haspopup="dialog"
        className="inline-flex max-w-[220px] cursor-pointer items-center gap-1.5 rounded border border-border-strong bg-surface px-2.5 py-1.5 text-sm text-fg transition-colors duration-150 hover:border-border-hover"
      >
        <Calendar size={14} strokeWidth={1.75} className="shrink-0 text-muted-foreground" />
        <span className="min-w-0 truncate">{label}</span>
        <ChevronDown
          size={14}
          strokeWidth={1.75}
          className={`shrink-0 text-muted-foreground transition-transform duration-150 ${open ? "rotate-180" : ""}`}
        />
      </button>

      {open ? (
        <div
          role="dialog"
          aria-label="Time range"
          className={
            tab === "custom"
              ? "absolute top-full right-0 z-40 mt-1 w-[min(100vw-1.5rem,560px)] rounded-lg border border-border-strong bg-bg p-3 shadow-xl"
              : "absolute top-full right-0 z-40 mt-1 w-[min(100vw-2rem,320px)] rounded-lg border border-border-strong bg-bg p-3 shadow-xl"
          }
        >
          <div className="mb-3 grid grid-cols-2 gap-1 rounded-md bg-surface p-0.5">
            <button
              type="button"
              onClick={() => setTab("relative")}
              className={
                tab === "relative"
                  ? "cursor-pointer rounded px-2 py-1.5 text-xs text-fg bg-surface-active"
                  : "cursor-pointer rounded px-2 py-1.5 text-xs text-muted-foreground hover:text-fg"
              }
            >
              Time from now
            </button>
            <button
              type="button"
              onClick={() => setTab("custom")}
              className={
                tab === "custom"
                  ? "cursor-pointer rounded px-2 py-1.5 text-xs text-fg bg-surface-active"
                  : "cursor-pointer rounded px-2 py-1.5 text-xs text-muted-foreground hover:text-fg"
              }
            >
              Custom range
            </button>
          </div>

          {tab === "relative" ? (
            <ul className="max-h-[min(50vh,360px)] overflow-y-auto rounded border border-border">
              {RELATIVE_TIME_PRESETS.map((p) => {
                const active = isActive(p.id);
                return (
                  <li key={p.id}>
                    <button
                      type="button"
                      onClick={() => applyRelative(p.id)}
                      className={
                        active
                          ? "flex w-full cursor-pointer items-center gap-2 bg-accent/15 px-3 py-1.5 text-left text-sm text-fg"
                          : "flex w-full cursor-pointer items-center gap-2 px-3 py-1.5 text-left text-sm text-muted-foreground transition-colors duration-150 hover:bg-surface-hover hover:text-fg"
                      }
                    >
                      <span className="inline-flex h-4 w-4 shrink-0 items-center justify-center">
                        {active ? (
                          <Check size={14} strokeWidth={2} className="text-fg" />
                        ) : null}
                      </span>
                      {p.label}
                    </button>
                  </li>
                );
              })}
            </ul>
          ) : (
            <div className="flex flex-col gap-3">
              <div className="flex flex-col gap-3 sm:flex-row">
                <DateTimeField
                  label="Start date"
                  value={start}
                  active={activeField === "start"}
                  onFocus={() => setActiveField("start")}
                  onChange={setStart}
                />
                <DateTimeField
                  label="End date"
                  value={end}
                  active={activeField === "end"}
                  onFocus={() => setActiveField("end")}
                  onChange={setEnd}
                />
              </div>

              <div className="flex flex-col gap-3 rounded-md border border-border bg-surface/50 p-2.5 sm:flex-row sm:gap-4">
                <MonthCalendar
                  month={leftMonth}
                  rangeStart={start}
                  rangeEnd={end}
                  onSelectDay={onSelectDay}
                  showLeftNav
                  onPrev={() => setLeftMonth((m) => addMonths(m, -1))}
                />
                <MonthCalendar
                  month={rightMonth}
                  rangeStart={start}
                  rangeEnd={end}
                  onSelectDay={onSelectDay}
                  showRightNav
                  onNext={() => setLeftMonth((m) => addMonths(m, 1))}
                />
              </div>

              <p className="text-[10px] text-muted-foreground">
                Click a day to set the highlighted field · local timezone
              </p>

              <button
                type="button"
                onClick={applyCustom}
                disabled={!customValid}
                className="w-full cursor-pointer rounded-md bg-accent px-3 py-2.5 text-sm font-medium text-primary-foreground transition-opacity duration-150 hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-40"
              >
                Select
              </button>
            </div>
          )}
        </div>
      ) : null}
    </div>
  );
}
