import { useCallback, useEffect, useState } from "react";

export type AppRoute =
  | { section: "failures"; failureId?: string }
  | { section: "traces"; traceId?: string }
  | { section: "mocks" }
  | { section: "connections" }
  | { section: "settings"; page: "appearance" | "data" };

export type AppView =
  | "observe"
  | "mocks"
  | "ide"
  | "appearance"
  | "memory";

const DEFAULT_ROUTE: AppRoute = { section: "traces" };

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
    return idOrPage
      ? { section: "failures", failureId: idOrPage }
      : { section: "failures" };
  }
  if (section === "traces") {
    return idOrPage
      ? { section: "traces", traceId: idOrPage.toLowerCase() }
      : { section: "traces" };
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
      return route.failureId
        ? `#/failures/${encodeURIComponent(route.failureId)}`
        : "#/failures";
    case "traces":
      return route.traceId
        ? `#/traces/${encodeURIComponent(route.traceId)}`
        : "#/traces";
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
      // Failure routes are reserved for the functional FW-v1 cutover.
      return "observe";
    case "traces":
      return "observe";
  }
}

export function routeForView(view: AppView): AppRoute {
  switch (view) {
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
