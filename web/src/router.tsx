import { createRootRoute, createRoute, createRouter } from "@tanstack/react-router";
import { Shell } from "./components/Shell";
import { Deduplicate } from "./views/Deduplicate";
import { Export } from "./views/Export";
import { History } from "./views/History";
import { ImportSync } from "./views/ImportSync";
import { Insights } from "./views/Insights";
import { Overview } from "./views/Overview";

const rootRoute = createRootRoute({ component: Shell });

const indexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/",
  component: Overview,
});
const historyRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/history",
  component: History,
});
const insightsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/insights",
  component: Insights,
});
const importRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/import",
  component: ImportSync,
});
const deduplicateRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/deduplicate",
  component: Deduplicate,
});
const exportRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/export",
  component: Export,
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
const legacyDedupeRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/dedupe",
  component: Deduplicate,
});

const routeTree = rootRoute.addChildren([
  indexRoute,
  historyRoute,
  insightsRoute,
  importRoute,
  deduplicateRoute,
  exportRoute,
  legacyLogRoute,
  legacyIngestRoute,
  legacyDedupeRoute,
]);

export const router = createRouter({ routeTree });

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
