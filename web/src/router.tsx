import { createRootRoute, createRoute, createRouter } from "@tanstack/react-router";
import { Shell } from "./components/Shell";
import { Export } from "./views/Export";
import { History } from "./views/History";
import { ImportSync } from "./views/ImportSync";
import { Insights } from "./views/Insights";
import { Overview } from "./views/Overview";
import { Settings } from "./views/Settings";

const rootRoute = createRootRoute({ component: Shell });

const indexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/",
  component: Overview,
});
const insightsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/insights",
  component: Insights,
});
const historyRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/history",
  component: History,
});
const importRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/import",
  component: ImportSync,
});
const exportRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/export",
  component: Export,
});
const settingsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/settings",
  component: () => <Settings defaultSection="general" />,
});

// Legacy path aliases so bookmarks continue to work cleanly.
const legacyLogRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/log",
  component: History,
});
const legacyIngestRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/ingest",
  component: ImportSync,
});
const legacyDeduplicateRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/deduplicate",
  component: () => <Settings defaultSection="deduplication" />,
});
const legacyDedupeRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/dedupe",
  component: () => <Settings defaultSection="deduplication" />,
});

const routeTree = rootRoute.addChildren([
  indexRoute,
  insightsRoute,
  historyRoute,
  importRoute,
  exportRoute,
  settingsRoute,
  legacyLogRoute,
  legacyIngestRoute,
  legacyDeduplicateRoute,
  legacyDedupeRoute,
]);

export const router = createRouter({ routeTree });

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
