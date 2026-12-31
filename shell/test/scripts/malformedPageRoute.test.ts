// The dev server's malformed-escape page routes (scripts/malformed-page-route.mjs).
import { describe, expect, it } from "vitest";
import { isMalformedPageRoute, malformedPageRoute } from "../../scripts/malformed-page-route.mjs";

describe("isMalformedPageRoute", () => {
  it.each(["/w/%E0%A4%A", "/w/dev/%ZZ", "/%A"])("%s is a page with a bad escape", (url) => {
    expect(isMalformedPageRoute(url)).toBe(true);
  });

  it.each([
    ["decodes fine", "/w/dev"],
    ["not UTF-8, as the server refuses it", "/%ff"],
    ["overlong slash", "/%c0%af"],
    ["asset", "/assets/a%ZZ.js"],
    ["vite client", "/@vite/client%ZZ"],
    ["internal", "/__papote/boot%ZZ"],
    ["bad escape in the query only", "/w/dev?x=%ZZ"],
  ])("%s is left alone", (_name, url) => {
    expect(isMalformedPageRoute(url)).toBe(false);
  });
});

describe("malformedPageRoute plugin", () => {
  function run(method: string, url: string): string | undefined {
    let middleware: (req: { method: string; url?: string }, res: unknown, next: () => void) => void = () => {};
    const plugin = malformedPageRoute();
    const configure = plugin.configureServer as (server: unknown) => void;
    configure({ middlewares: { use: (fn: typeof middleware) => (middleware = fn) } });
    const req = { method, url };
    middleware(req, {}, () => {});
    return req.url;
  }

  it("rewrites to / and keeps the query", () => {
    expect(run("GET", "/w/%ZZ")).toBe("/");
    expect(run("HEAD", "/w/%ZZ?a=1")).toBe("/?a=1");
  });

  it("passes the rest through", () => {
    expect(run("POST", "/w/%ZZ")).toBe("/w/%ZZ");
    expect(run("GET", "/w/dev")).toBe("/w/dev");
  });
});
