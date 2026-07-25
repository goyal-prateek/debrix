import { useCallback, useEffect, useState } from "react";
import { parseTraceTimeWindow } from "../lib/traceFocus";

export type FailureWorkspaceView = "evidence" | "notebook" | "reproductions";

export type AppRoute =
  | {
      section: "failures";
      failureId?: string;
      failureView?: FailureWorkspaceView;
    }
  | {
      section: "traces";
      traceId?: string;
      since?: string;
      until?: string;
    }
  | { section: "mocks" }
  | { section: "connections" }
  | { section: "settings"; page: "appearance" | "data" };

export type AppView =
  | "failures"
  | "observe"
  | "mocks"
  | "ide"
  | "appearance"
  | "memory";

const DEFAULT_ROUTE: AppRoute = { section: "failures" };

function cleanSegments(hash: string): string[] {
  return hash
    .replace(/^#/, "")
    .split("?")[0]
    .split("/")
    .filter(Boolean)
    .map((segment) => {
      try {
        return decodeURIComponent(segment);
      } catch {
        return segment;
      }
    });
}

export function parseHashRoute(hash: string): AppRoute {
  const [section, idOrPage] = cleanSegments(hash);

  if (section === "failures") {
    if (!idOrPage) return { section: "failures" };
    const query = hash.includes("?") ? hash.slice(hash.indexOf("?") + 1) : "";
    const requestedView = new URLSearchParams(query).get("view");
    const view =
      requestedView === "notebook" || requestedView === "reproductions"
        ? requestedView
        : "evidence";
    return { section: "failures", failureId: idOrPage, failureView: view };
  }
  if (section === "traces") {
    if (!idOrPage) return { section: "traces" };
    const query = hash.includes("?") ? hash.slice(hash.indexOf("?") + 1) : "";
    const params = new URLSearchParams(query);
    const window = parseTraceTimeWindow(
      params.get("since"),
      params.get("until"),
    );
    return {
      section: "traces",
      traceId: idOrPage.toLowerCase(),
      ...(window ?? {}),
    };
  }
  if (section === "tools" && idOrPage === "mocks") {
    return { section: "mocks" };
  }
  if (section === "connections") return { section: "connections" };
  if (section === "settings" && idOrPage === "appearance") {
    return { section: "settings", page: "appearance" };
  }
  if (section === "settings" && idOrPage === "data") {
    return { section: "settings", page: "data" };
  }

  return DEFAULT_ROUTE;
}

export function routeToHash(route: AppRoute): string {
  switch (route.section) {
    case "failures":
      if (!route.failureId) return "#/failures";
      return route.failureView === "notebook" ||
        route.failureView === "reproductions"
        ? `#/failures/${encodeURIComponent(route.failureId)}?view=${route.failureView}`
        : `#/failures/${encodeURIComponent(route.failureId)}`;
    case "traces":
      if (!route.traceId) return "#/traces";
      if (route.since && route.until) {
        const params = new URLSearchParams({
          since: route.since,
          until: route.until,
        });
        return `#/traces/${encodeURIComponent(route.traceId)}?${params}`;
      }
      return `#/traces/${encodeURIComponent(route.traceId)}`;
    case "mocks":
      return "#/tools/mocks";
    case "connections":
      return "#/connections";
    case "settings":
      return `#/settings/${route.page}`;
  }
}

export function routeToView(route: AppRoute): AppView {
  switch (route.section) {
    case "mocks":
      return "mocks";
    case "connections":
      return "ide";
    case "settings":
      return route.page === "appearance" ? "appearance" : "memory";
    case "failures":
      return "failures";
    case "traces":
      return "observe";
  }
}

export function routeForView(view: AppView): AppRoute {
  switch (view) {
    case "failures":
      return { section: "failures" };
    case "mocks":
      return { section: "mocks" };
    case "ide":
      return { section: "connections" };
    case "appearance":
      return { section: "settings", page: "appearance" };
    case "memory":
      return { section: "settings", page: "data" };
    case "observe":
      return { section: "traces" };
  }
}

export function useHashRoute() {
  const [route, setRoute] = useState<AppRoute>(() =>
    parseHashRoute(window.location.hash),
  );

  useEffect(() => {
    if (!window.location.hash) {
      window.history.replaceState(null, "", routeToHash(DEFAULT_ROUTE));
    }
    const onHashChange = () => setRoute(parseHashRoute(window.location.hash));
    window.addEventListener("hashchange", onHashChange);
    return () => window.removeEventListener("hashchange", onHashChange);
  }, []);

  const navigate = useCallback((next: AppRoute, replace = false) => {
    const hash = routeToHash(next);
    if (window.location.hash === hash) {
      setRoute(next);
      return;
    }
    if (replace) {
      window.history.replaceState(null, "", hash);
      setRoute(next);
    } else {
      window.location.hash = hash;
    }
  }, []);

  return { route, navigate };
}
