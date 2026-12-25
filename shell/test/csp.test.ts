// @vitest-environment jsdom
// The window has two content security policies: index.html's meta, the only one under Vite's dev
// server, and tauri.conf.json's `app.security.csp`, which a release enforces with the meta. Every
// directive must name the same sources in both, or what one lets through the other blocks: a
// `ui-frame` (frame-src), a page-runtime view's Blob URL module (script-src), a worker (worker-src).
// The exception is the directives a browser ignores in a meta tag (and warns about): those are only
// in tauri.conf.json.

import { describe, expect, it } from "vitest";
import tauriConf from "../../crates/papote-app/tauri.conf.json?raw";
import indexHtml from "../index.html?raw";

/** Directives a `<meta http-equiv="Content-Security-Policy">` cannot carry (CSP3 §3.3). */
const META_IGNORED = ["frame-ancestors", "report-uri", "sandbox"];

/**
 * Sources the meta names beyond tauri.conf.json's, by directive: the meta also serves a browser tab
 * (`wss:` to its own server); the desktop app narrows the policy by its own runtime header.
 */
const META_EXTRA: Record<string, string[]> = { "connect-src": ["wss:"] };

/** A policy's directives, each with its sources sorted, by lower-case name. */
function directivesOf(policy: string): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const part of policy.split(";")) {
    const [name, ...sources] = part.trim().split(/\s+/);
    if (!name) continue;
    const key = name.toLowerCase();
    if (!out.has(key)) out.set(key, [...new Set(sources)].sort());
  }
  return out;
}

/** The sources of a policy's `directive`, sorted; null when the policy has no such directive. */
function sourcesOf(policy: string, directive: string): string[] | null {
  return directivesOf(policy).get(directive) ?? null;
}

function metaPolicy(): string {
  const meta = new DOMParser().parseFromString(indexHtml, "text/html").querySelector('meta[http-equiv="Content-Security-Policy"]');
  return meta?.getAttribute("content") ?? "";
}

function appPolicy(): string {
  const conf = JSON.parse(tauriConf) as { app?: { security?: { csp?: unknown } } };
  const csp = conf.app?.security?.csp;
  return typeof csp === "string" ? csp : "";
}

describe("the window's content security policies", () => {
  it("name the same sources for every directive in index.html's meta and in tauri.conf.json", () => {
    const meta = directivesOf(metaPolicy());
    const app = directivesOf(appPolicy());
    expect(meta.size, "index.html has a CSP meta").toBeGreaterThan(0);
    expect(app.size, "tauri.conf.json has a csp").toBeGreaterThan(0);
    const names = [...new Set([...meta.keys(), ...app.keys()])].filter((n) => !META_IGNORED.includes(n)).sort();
    for (const name of names) {
      const extra = META_EXTRA[name] ?? [];
      const expected = app.get(name) === undefined ? null : [...new Set([...(app.get(name) ?? []), ...extra])].sort();
      expect(meta.get(name) ?? null, `${name} in index.html's meta`).toEqual(expected);
    }
  });

  it("let the meta's connect-src name `wss:` for a page served by a remote backend, which the app's runtime header narrows", () => {
    // A browser tab opens `wss://<its own host>` (api/launch.ts); the desktop app's own header
    // (crates/papote-app/src/remote_csp.rs) allows only the configured remote origin.
    expect(sourcesOf(metaPolicy(), "connect-src")).toContain("wss:");
    expect(sourcesOf(appPolicy(), "connect-src")).not.toContain("wss:");
  });

  it("keep out of the meta the directives a browser ignores there", () => {
    const meta = directivesOf(metaPolicy());
    for (const name of META_IGNORED) expect(meta.has(name), `${name} in index.html's meta`).toBe(false);
  });

  it("let a page-runtime view import its module from a Blob URL", () => {
    for (const policy of [metaPolicy(), appPolicy()]) expect(sourcesOf(policy, "script-src")).toContain("blob:");
  });

  it("let an image come from the app, a `data:` URL or an `https:` address a click asked for, and nowhere else", () => {
    // `https:` is for a Markdown text's web images (ui/lib/MarkdownImages.tsx), loaded on a click only.
    for (const policy of [metaPolicy(), appPolicy()]) expect(sourcesOf(policy, "img-src")).toEqual(["'self'", "data:", "https:"]);
  });

  it("let ui-video's clip come from the app or a `data:` URL, and nowhere else", () => {
    for (const policy of [metaPolicy(), appPolicy()]) expect(sourcesOf(policy, "media-src")).toEqual(["'self'", "data:"]);
  });

  it("let ui-pdf's pdf.js worker come from the app, with no eval nor WebAssembly", () => {
    // The worker is a module Vite emits beside the shell (ui/plugins/pdfEngine.ts, `?url`).
    for (const policy of [metaPolicy(), appPolicy()]) {
      expect(sourcesOf(policy, "worker-src")).toContain("'self'");
      expect(sourcesOf(policy, "script-src")).not.toContain("'unsafe-eval'");
      expect(sourcesOf(policy, "script-src")).not.toContain("'wasm-unsafe-eval'");
    }
  });

  it("reads a directive's sources whatever their order or spacing", () => {
    expect(sourcesOf("default-src 'self';  FRAME-SRC  https:   http: ; img-src data:", "frame-src")).toEqual(["http:", "https:"]);
    expect(sourcesOf("default-src 'self'", "frame-src")).toBeNull();
  });
});
