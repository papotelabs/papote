// What the tab and the panel draw alike: the reads of the three sources (each on its own, so one
// failing never hides the others), the overall line, a service, the sign-in's badge and advice,
// and the links. Only `ui-*` components; the words come from strings.ts. What every provider
// plugin shares is in `@papote/plugin/provider`.

import type { StatusState } from "@papote/plugin";
import {
  cliEmpty, createReader, field, grantsLink, providerLink, readSource, readStatusAs, serviceRow, small, statusLine,
  type CliAbsence, type FailedPlace, type ProviderReader, type Source,
} from "@papote/plugin/provider";
import { el, type ElementNode } from "@papote/plugin/view";
import { isAuth, isCli, isStatusRead, type GeminiAuth, type GeminiCli, type Service, type StatusRead } from "../shared/types.ts";
import { overallLook, serviceLook, type SignIn } from "./model.ts";
import type { Key, Strings } from "./strings.ts";

export { Region, loading, providersLink, readRefreshMinutes, sentence, small, type Source } from "@papote/plugin/provider";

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

/** The overall line: the status pill every provider draws, in this feed's marks and words. */
export const overall = (status: StatusRead["status"], s: Strings) => statusLine(overallLook(status.indicator), s.word("overall", status.indicator));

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

/** The link to this plugin's page in the settings, at What it may touch, where the recorded `gemini` is. */
export const pluginSettingsLink = (s: Strings) => providerLink(grantsLink("gemini"), s.t("pluginSettings"));

/** Where a failed read is told, in the tab and the panel alike: one toast for both. */
export const cliPlace = (s: Strings): FailedPlace => ({ id: "read:cli", what: s.t("cliNotLoaded"), locale: s.locale });
export const authPlace = (s: Strings): FailedPlace => ({ id: "read:auth", what: s.t("authNotLoaded"), locale: s.locale });

/**
 * No `gemini` is ready for the plugin (`missing`, `notGranted` or `blocked`): not set up, never a
 * failure, with the one remedy of its state in the shared words (`cliEmpty`). `short` is the
 * panel's: the badge and one line.
 */
export function cliAbsent(state: CliAbsence, s: Strings, short = false): ElementNode[] {
  return cliEmpty({
    locale: s.locale, state, plugin: "gemini", program: "gemini", name: s.t("cliName"), title: s.t("noCli"), icon: "brain",
    install: { command: s.t("installCommand"), guide: { href: INSTALL_GUIDE, label: s.t("installGuide") } }, settingsLabel: s.t("pluginSettings"),
  }, short);
}
