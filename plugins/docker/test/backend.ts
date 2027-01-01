// A fake Docker backend (no engine) for the tab's tests: one running container of the compose
// project shop, its files, its log and its connections; `overrides` replaces any handler.

import type { Handler } from "./fakeShell.ts";

export const container = { id: "c1", name: "shop-web-1", image: "web:1", state: "running", status: "Up 2 minutes", ports: "8080->80", composeProject: "shop", service: "web", health: null, inProject: true };

export function backend(overrides: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    settings: () => ({ refreshSeconds: 300, scanSeconds: 20, sharedCallers: 6, logLines: 200 }),
    files: () => ({
      dockerfiles: [{ path: "web/Dockerfile", stages: [{ image: "node:22", name: "build" }, { image: "nginx" }], exposes: ["80"] }],
      composeFiles: [{ path: "compose.yaml", services: [{ name: "web", line: 2, build: "./web" }, { name: "db", line: 6, image: "postgres:16" }] }],
      problems: [],
    }),
    containers: () => ({ state: "available", containers: [container] }),
    upRuns: () => [],
    actions: () => [],
    scanState: () => [],
    logs: () => ({ lines: [{ stream: "stdout", text: "listening" }, { stream: "stderr", text: "ECONNREFUSED db:5432" }] }),
    connections: () => ({
      state: "available",
      projects: ["shop"],
      project: "shop",
      services: [{ name: "web", image: "web:1", state: "running" }, { name: "db", image: "postgres:16", state: "running" }],
      links: [{ from: "web", to: "db", source: "env", port: 5432, keys: ["DB_HOST"] }],
      notes: [],
      scan: null,
    }),
    ...overrides,
  };
}
