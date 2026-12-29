// The views' model (views/model.ts): the CLI's state, the sign-in's method and state in the CLI's
// own order, the status marks, and the answers' checks (shared/types.ts).

import { describe, expect, it } from "vitest";
import { isAuth, isCli, isStatusRead, refreshMinutesOf, type GeminiAuth } from "../shared/types.ts";
import { cliState, isAbsence, columnsOf, httpsOnly, isoMs, overallLook, serviceLook, signIn, troubled } from "../views/model.ts";
import { strings } from "../views/strings.ts";

const AUTH: GeminiAuth = { settingsFile: true, selected: null, settingsProblem: null, googleSignIn: false, account: null, envFile: null };
const auth = (over: Partial<GeminiAuth>): GeminiAuth => ({ ...AUTH, ...over });

describe("the CLI's state", () => {
  it("is missing, not granted (as an older backend's not found is taken for), a problem, or ready", () => {
    const absent = { found: false, version: null, problem: null, detectedAt: 1 };
    expect(cliState({ ...absent, state: "missing" })).toBe("missing");
    expect(cliState({ ...absent, state: "notGranted" })).toBe("notGranted");
    expect(cliState(absent)).toBe("notGranted");
    expect(cliState({ ...absent, state: "blocked" })).toBe("blocked");
    expect(cliState({ ...absent, state: "ready" })).toBe("notGranted");
    expect(isCli({ ...absent, state: "blocked" })).toBe(true);
    expect(isCli({ ...absent, state: "elsewhere" })).toBe(false);
    expect([isAbsence("blocked"), isAbsence("missing"), isAbsence("notGranted"), isAbsence("problem"), isAbsence("ready")]).toEqual([true, true, true, false, false]);
    expect(cliState({ found: true, version: null, problem: "exit code 1", detectedAt: 1 })).toBe("problem");
    expect(cliState({ found: true, version: "0.21.0", problem: null, detectedAt: 1 })).toBe("ready");
  });
});

describe("the sign-in", () => {
  it("a Google account is signed in only with its sign-in cached", () => {
    expect(signIn(auth({ selected: "oauth-personal", googleSignIn: true }))).toEqual({ method: "oauth-personal", from: "settings", state: "ready" });
    expect(signIn(auth({ selected: "oauth-personal" })).state).toBe("signedOut");
  });

  it("a key or Vertex AI is ready when ~/.gemini/.env holds what they need, else not checked", () => {
    expect(signIn(auth({ selected: "gemini-api-key", envFile: ["GEMINI_API_KEY"] })).state).toBe("ready");
    expect(signIn(auth({ selected: "gemini-api-key" })).state).toBe("unchecked");
    expect(signIn(auth({ selected: "vertex-ai", envFile: ["GOOGLE_CLOUD_PROJECT", "GOOGLE_CLOUD_LOCATION"] })).state).toBe("ready");
    expect(signIn(auth({ selected: "vertex-ai", envFile: ["GOOGLE_API_KEY"] })).state).toBe("ready");
    expect(signIn(auth({ selected: "vertex-ai", envFile: ["GOOGLE_CLOUD_PROJECT"] })).state).toBe("unchecked");
    expect(signIn(auth({ selected: "cloud-shell" })).state).toBe("unchecked");
  });

  it("with no method chosen, takes .env's in the CLI's order: Code Assist, then Vertex AI, then a key", () => {
    expect(signIn(auth({ envFile: ["GEMINI_API_KEY", "GOOGLE_GENAI_USE_VERTEXAI", "GOOGLE_GENAI_USE_GCA"] })).method).toBe("oauth-personal");
    expect(signIn(auth({ envFile: ["GEMINI_API_KEY", "GOOGLE_GENAI_USE_VERTEXAI"] })).method).toBe("vertex-ai");
    expect(signIn(auth({ envFile: ["GEMINI_API_KEY"] }))).toEqual({ method: "gemini-api-key", from: "envFile", state: "ready" });
    expect(signIn(auth({ envFile: [] }))).toEqual({ method: null, from: null, state: "none" });
  });

  it("a broken settings.json is unreadable, whatever else is there", () => {
    expect(signIn(auth({ settingsProblem: "settings.json is not valid JSON", googleSignIn: true })).state).toBe("unreadable");
  });
});

describe("the status's marks", () => {
  it("maps the services and the overall indicator onto the shared vocabulary", () => {
    expect(serviceLook("operational")).toEqual({ state: "succeeded" });
    expect(serviceLook("information")).toEqual({ state: "idle", icon: "info" });
    expect(serviceLook("disruption")).toEqual({ state: "warning" });
    expect(serviceLook("outage")).toEqual({ state: "error" });
    expect(overallLook("none").state).toBe("succeeded");
    expect(overallLook("notice").state).toBe("idle");
    expect(overallLook("minor").state).toBe("warning");
    expect(overallLook("major").state).toBe("error");
    expect(troubled([{ name: "a", status: "operational" }, { name: "b", status: "outage" }])).toEqual([{ name: "b", status: "outage" }]);
  });

  it("links only https addresses, reads ISO times, and takes the panel's columns", () => {
    expect(httpsOnly("https://x")).toBe("https://x");
    expect(httpsOnly("javascript:x")).toBeNull();
    expect(isoMs("2026-12-17T09:00:00+00:00")).toBe(Date.UTC(2026, 11, 17, 9));
    expect(isoMs("nope")).toBeNull();
    expect(columnsOf({ columns: 3 })).toBe(3);
    expect(columnsOf({ columns: 9 })).toBe(2);
  });
});

describe("the answers' checks", () => {
  it("accept what the backend answers and refuse the rest", () => {
    expect(isCli({ found: true, version: "1.0.0", problem: null, detectedAt: 1 })).toBe(true);
    expect(isCli({ found: "yes" })).toBe(false);
    expect(isAuth(AUTH)).toBe(true);
    expect(isAuth({ ...AUTH, envFile: [1] })).toBe(false);
    expect(isStatusRead({ readAt: 1, status: { indicator: "none", url: "https://x", components: [], incidents: [] } })).toBe(true);
    expect(isStatusRead({ readAt: 1, status: { indicator: "none", url: "https://x", components: [{ name: 1 }], incidents: [] } })).toBe(false);
    expect(refreshMinutesOf({ refreshMinutes: 10 })).toBe(10);
    expect(refreshMinutesOf({ refreshMinutes: 0 })).toBeNull();
  });
});

describe("the words", () => {
  it("names each method and state, and falls back to the value", () => {
    const s = strings("en");
    expect(s.word("method", "oauth-personal")).toBe("Google account");
    expect(s.word("method", "some-new-way")).toBe("some new way");
    expect(s.word("state", "unchecked")).toBe("Not checked");
    expect(s.list(["A", "B"])).toBe("A and B");
  });
});
