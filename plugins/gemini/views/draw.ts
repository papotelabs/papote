// What the tab and the panel draw alike: the reads of the three sources (each on its own, so one
// failing never hides the others), the overall line, a service, the sign-in's badge and advice,
// and the links. Only `ui-*` components; the words come from strings.ts. What every provider
// plugin shares is in `@papote/plugin/provider`.

import type { StatusState } from "@papote/plugin";
import {
  createReader, field, notSetUp, notSetUpBadge, overallRow, readSource, readStatusAs, serviceRow, small, type ProviderReader, type Source,
} from "@papote/plugin/provider";
import { el, workspaceLink, type ElementNode } from "@papote/plugin/view";
import { isAuth, isCli, isStatusRead, type GeminiAuth, type GeminiCli, type Service, type StatusRead } from "../shared/types.ts";
import { overallLook, serviceLook, type SignIn } from "./model.ts";
import type { Key, Strings } from "./strings.ts";

export { Region, failure, loading, providersLink, readRefreshMinutes, sentence, small, type Source } from "@papote/plugin/provider";

/** This plugin's page in the settings: its permissions with the recorded `gemini`, Grant again and Detect again, Show the tab. */
export const PLUGIN_SETTINGS = workspaceLink(["settings", "plugins", "gemini"]);
/** Where Google says how to install the Gemini CLI. */
export const INSTALL_GUIDE = "https://github.com/google-gemini/gemini-cli";
/** The status page's address, until a read says its own. */
export const STATUS_PAGE = "https://status.cloud.google.com";

/** `s` whose "Reading…" names what is read: the words of `key`. */
export const naming = (s: Strings, key: Key): Strings => ({ ...s, t: (k, vars) => s.t(k === "reading" ? key : k, vars) });

/** The Gemini CLI's state; `refresh` runs `gemini --version` again. */
export const readCli = (refresh = false): Promise<Source<GeminiCli>> =>
  readSource("cli.inspect", refresh ? { refresh: true } : {}, (v) => { const c = field(v, "cli"); return isCli(c) ? c : undefined; });

/** The sign-in, from `~/.gemini`. */
export const readAuth = (): Promise<Source<GeminiAuth>> =>
  readSource("auth.read", {}, (v) => { const a = field(v, "auth"); return isAuth(a) ? a : undefined; });

/** The status feed; `fresh` skips the answer the backend shares for a minute. */
export const readStatus = (fresh = false): Promise<Source<StatusRead>> => readStatusAs(isStatusRead, fresh);

/** What a view does with each source's answer. */
export interface Sinks {
  cli(value: Source<GeminiCli>): void;
  auth(value: Source<GeminiAuth>): void;
  status(value: Source<StatusRead>): void;
}

export interface Reader extends Omit<ProviderReader, "extra"> {
  auth(): Promise<void>;
}

export function reader(sinks: Sinks): Reader {
  const reads = createReader(
    { cli: readCli, extra: readAuth, status: readStatus },
    { cli: sinks.cli, extra: sinks.auth, status: sinks.status },
  );
  return { all: reads.all, cli: reads.cli, auth: reads.extra };
}

/** The overall line: a mark and words. */
export const overall = (status: StatusRead["status"], s: Strings) => overallRow(overallLook(status.indicator), s.word("overall", status.indicator));

/** One service and its state, in a mark and words. */
export const service = (x: Service, s: Strings) => serviceRow(x, s, serviceLook);

/** The sign-in's badge. */
export function signInBadge(sign: SignIn, s: Strings): ElementNode {
  const looks: Record<SignIn["state"], { state: StatusState; icon?: string }> = {
    ready: { state: "succeeded" },
    signedOut: { state: "failed", icon: "lock" },
    unchecked: { state: "idle", icon: "circle-help" },
    none: { state: "warning" },
    unreadable: { state: "failed" },
  };
  return el("ui-status", looks[sign.state], [s.word("state", sign.state)]);
}

/** What the person should read about the sign-in, by its state. */
export function signInAdvice(sign: SignIn, problem: string | null, s: Strings): ElementNode {
  const command = () => el("ui-code", {}, [s.t("signInCommand")]);
  switch (sign.state) {
    case "ready": return small(s.t("readyText"));
    case "signedOut": return el("ui-text", { tone: "danger", size: "small" }, s.rich("signedOutText", { command }));
    case "unchecked": return el("ui-text", { size: "small" }, [s.t("uncheckedText")]);
    case "none": return el("ui-text", { tone: "warning", size: "small" }, s.rich("noneText", { command }));
    case "unreadable": return el("ui-text", { tone: "danger", size: "small" }, [s.t("unreadableText", { problem: problem ?? "" })]);
  }
}

/** The link to this plugin's page in the settings. */
export const pluginSettingsLink = (s: Strings) => el("ui-link", { href: PLUGIN_SETTINGS }, [s.t("pluginSettings")]);

/**
 * No `gemini` is ready for the plugin: not set up, never a failure, with the one remedy of its
 * state (`missing`: Detect again finds it; `notGranted`: Grant again beside `program:gemini`, or
 * Detect again when it is granted with no path). `short` is the panel's: the badge and one line.
 */
export function cliAbsent(state: "missing" | "notGranted", s: Strings, short = false): ElementNode[] {
  const parts = {
    command: () => el("ui-code", {}, [s.t("installCommand")]),
    guide: () => el("ui-link", { href: INSTALL_GUIDE }, [s.t("installGuide")]),
    settings: pluginSettingsLink(s),
  };
  if (short) return [notSetUpBadge(s.locale), el("ui-text", { size: "small" }, s.rich(`${state}Short`, parts))];
  return [notSetUp({ title: s.t("noCli"), icon: "brain" }, s.rich(`${state}Text`, parts))];
}
