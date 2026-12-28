// What the tab and the panel draw alike: the reads of the two sources (each on its own, so one
// failing never hides the other), the overall line, a service, the CLI that is not set up, the
// sign-in help and the usage limits' note. Only `ui-*` components; the words come from strings.ts.
// What every provider plugin shares is in `@papote/plugin/provider`.

import {
  createReader, field, notSetUp, notSetUpBadge, overallRow, providersLink, readSource, readStatusAs, serviceRow, small, type ProviderReader, type Source,
} from "@papote/plugin/provider";
import { el, workspaceLink, type ElementNode } from "@papote/plugin/view";
import { cliOf, isStatusRead, type CodexCli, type Service, type StatusRead } from "../shared/types.ts";
import { overallLook, overallText, serviceLook } from "./model.ts";
import type { Key, Strings } from "./strings.ts";

export { Region, failure, loading, providersLink, sentence, small, type Source } from "@papote/plugin/provider";

/** This plugin's page in the settings: Remove and Add, its permissions with Detect again, Show the tab. */
export const PLUGIN_SETTINGS = workspaceLink(["settings", "plugins", "codex"]);
/** Where OpenAI says how to install the Codex CLI. */
export const INSTALL_GUIDE = "https://github.com/openai/codex";
/** The status page's address, until a read says its own. */
export const STATUS_PAGE = "https://status.openai.com";

/** `s` whose "Reading…" names what is read: the words of `key`. */
export const naming = (s: Strings, key: Key): Strings => ({ ...s, t: (k, vars) => s.t(k === "reading" ? key : k, vars) });

/** The Codex CLI's state; `refresh` detects it again (`codex --version`). */
export const readCli = (refresh = false): Promise<Source<CodexCli>> =>
  readSource("cli.inspect", refresh ? { refresh: true } : {}, (v) => cliOf(field(v, "cli")));

/** The status page; `fresh` skips the answer the backend shares for a minute. */
export const readStatus = (fresh = false): Promise<Source<StatusRead>> => readStatusAs(isStatusRead, fresh);

/** What a view does with each source's answer. */
export interface Sinks {
  cli(value: Source<CodexCli>): void;
  status(value: Source<StatusRead>): void;
}

/** The reads of the two sources, each in its order: the shared reader, whose one more source Codex has none of. */
export function reader(sinks: Sinks): ProviderReader {
  return createReader({ cli: readCli, extra: () => Promise.resolve<Source<null>>({ state: "ok", value: null }), status: readStatus }, { ...sinks, extra: () => undefined });
}

/** The overall line: a mark and words. */
export const overall = (status: StatusRead["status"], s: Strings) => overallRow(overallLook(status.indicator), overallText(status.indicator, status.description, s));

/** One service and its state, in a mark and words. */
export const service = (x: Service, s: Strings) => serviceRow(x, s, serviceLook);

/**
 * No `codex` is ready for the plugin: not set up, never a failure, with the one remedy of its
 * state (`missing`: Detect again finds it; `notGranted`: the plugin is added again with `codex`
 * ticked). `short` is the panel's: the badge and one line.
 */
export function cliAbsent(state: "missing" | "notGranted", s: Strings, short = false): ElementNode[] {
  const parts = {
    command: () => el("ui-code", {}, [s.t("installCommand")]),
    guide: () => el("ui-link", { href: INSTALL_GUIDE }, [s.t("installGuide")]),
    settings: el("ui-link", { href: PLUGIN_SETTINGS }, [s.t("pluginSettings")]),
  };
  if (short) return [notSetUpBadge(s.locale), el("ui-text", { size: "small" }, s.rich(`${state}Short`, parts))];
  return [notSetUp({ title: s.t("noCli"), icon: "square-terminal" }, s.rich(`${state}Text`, parts))];
}

/** A sentence of the sign-in (`signIn`, `signInNote`): `codex login` as code, and the link to the providers. */
export function signInHelp(s: Strings, key: "signIn" | "signInNote" = "signIn", quiet = false) {
  return el("ui-text", { size: "small", ...(quiet ? { emphasis: "low" as const } : {}) }, s.rich(key, {
    command: el("ui-code", {}, [s.t("signInCommand")]),
    providers: providersLink(s.locale),
  }));
}

/** That the CLI reports no plan and no usage limits, and where Codex shows them. */
export function limitsNote(s: Strings) {
  return el("ui-stack", { gap: 1 }, [
    el("ui-text", {}, s.rich("limitsNone", { command: el("ui-code", {}, [s.t("limitsCommand")]) })),
    small(s.t("limitsWhere")),
  ]);
}
