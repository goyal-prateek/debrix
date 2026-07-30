import { useCallback, useEffect, useState } from "react";
import { isBranchId, isOccurrenceId } from "../lib/branchIds";
import { parseTraceTimeWindow } from "../lib/traceFocus";

export type FailureWorkspaceView =
  | "evidence"
  | "experiments"
  | "verification"
  | "audit";
export type FailureExperimentSection = "baseline" | "branches";

export type AppRoute =
  | {
      section: "failures";
      failureId?: string;
      failureView?: FailureWorkspaceView;
      investigationOpen?: boolean;
      experimentSection?: FailureExperimentSection;
      branchId?: string;
      occurrenceId?: string;
    }
  | {
      section: "traces";
      traceId?: string;
      since?: string;
      until?: string;
    }
  | { section: "mocks" }
  | { section: "connections" }
  | {
      section: "settings";
      page: "appearance" | "data" | "privacy" | "support";
    };

export type AppView =
  | "failures"
  | "observe"
  | "mocks"
  | "ide"
  | "appearance"
  | "memory"
  | "privacy"
  | "support";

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
    const params = new URLSearchParams(query);
    const requestedView = params.get("view");
    const legacyNotebook = requestedView === "notebook";
    const legacyReproductions = requestedView === "reproductions";
    const legacyBranches = requestedView === "branches";
    const view =
      requestedView === "experiments" ||
      requestedView === "verification" ||
      requestedView === "audit"
        ? requestedView
        : legacyReproductions || legacyBranches
          ? "experiments"
          : "evidence";
    const investigationOpen =
      legacyNotebook || params.get("investigation") === "open";
    const requestedSection = params.get("section");
    const experimentSection =
      legacyReproductions || requestedSection === "baseline"
        ? "baseline"
        : legacyBranches || requestedSection === "branches"
          ? "branches"
          : undefined;
    const branchId = params.get("branch_id");
    const occurrenceId = params.get("occurrence_id");
    return {
      section: "failures",
      failureId: idOrPage,
      failureView: view,
      ...(investigationOpen ? { investigationOpen: true } : {}),
      ...(experimentSection ? { experimentSection } : {}),
      ...(view === "experiments" && branchId && isBranchId(branchId)
        ? {
            branchId,
            ...(occurrenceId && isOccurrenceId(occurrenceId)
              ? { occurrenceId }
              : {}),
          }
        : {}),
    };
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
  if (section === "settings" && idOrPage === "privacy") {
    return { section: "settings", page: "privacy" };
  }
  if (section === "settings" && idOrPage === "support") {
    return { section: "settings", page: "support" };
  }

  return DEFAULT_ROUTE;
}

export function routeToHash(route: AppRoute): string {
  switch (route.section) {
    case "failures":
      if (!route.failureId) return "#/failures";
      if (route.failureView === "verification") {
        return `#/failures/${encodeURIComponent(route.failureId)}?view=verification`;
      }
      if (route.failureView === "audit") {
        return `#/failures/${encodeURIComponent(route.failureId)}?view=audit`;
      }
      if (route.failureView === "experiments") {
        const params = new URLSearchParams({ view: "experiments" });
        if (route.experimentSection) {
          params.set("section", route.experimentSection);
        }
        if (
          route.branchId &&
          isBranchId(route.branchId)
        ) {
          params.set("branch_id", route.branchId);
          if (route.occurrenceId && isOccurrenceId(route.occurrenceId)) {
            params.set("occurrence_id", route.occurrenceId);
          }
        }
        return `#/failures/${encodeURIComponent(route.failureId)}?${params}`;
      }
      if (route.investigationOpen) {
        return `#/failures/${encodeURIComponent(route.failureId)}?view=evidence&investigation=open`;
      }
      return `#/failures/${encodeURIComponent(route.failureId)}`;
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
      return route.page === "appearance"
        ? "appearance"
        : route.page === "privacy"
          ? "privacy"
          : route.page === "support"
            ? "support"
            : "memory";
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
    case "privacy":
      return { section: "settings", page: "privacy" };
    case "support":
      return { section: "settings", page: "support" };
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
