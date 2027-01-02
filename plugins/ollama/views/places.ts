// The tab's places around the models (mockups 1, 1b and 2 in .papote/mockups/ollama): the page
// when Ollama is not running, with Start and the program it starts; the notice of an Ollama not
// started from this workspace, which is not stopped from here; and the download under way, updated in
// place as the backend's `download` events come, so its Cancel keeps the focus.

import { providerLink, providersLink } from "@papote/plugin/provider";
import { LiveProp, LiveText, el, type Child, type Drawn, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { Download, OllamaState } from "../shared/types.ts";
import type { Actions } from "./actions.ts";
import { DOWNLOAD } from "./draw.ts";
import { downloadLine, downloadPercent } from "./model.ts";
import type { Strings } from "./strings.ts";

const small = (children: readonly Child[], low = true) => el("ui-text", { size: "small", ...(low ? { emphasis: "low" as const } : {}) }, children);
const code = (text: string) => () => el("ui-code", {}, [text]);

/**
 * Ollama is not running: Start, or Starting… while Papote waits for it to answer; the program it
 * starts and where to get it. With no program found, where to get it, and Start stays for once
 * it is installed.
 */
export function notRunning(st: OllamaState, s: Strings, acts: Actions): ElementNode {
  const get = providerLink(DOWNLOAD, s.t("download"));
  const starting = st.starting || acts.isBusy("start");
  const action = [el("ui-button", { tone: "primary", icon: "play", disabled: starting }, [s.t(starting ? "startingButton" : "startButton")], { press: () => void acts.start() })];
  const program = st.programMissing
    ? [small(s.rich("programMissing", { download: get }), false)]
    : [
        small([s.t("programStarts")]),
        el("ui-code", {}, [s.t("serveCommand")]),
        small(s.rich("programFrom", { command: code("ollama") })),
        small(s.rich("programGet", { download: get })),
      ];
  return el("ui-stack", { gap: 3, align: "center" }, [
    el("ui-empty", { title: s.t("downTitle"), text: s.t("downText"), icon: "cpu" }, action),
    el("ui-panel", { label: s.t("program") }, [el("ui-stack", { gap: 1, pad: 3 }, program)]),
  ]);
}

/** The notice of an Ollama not started from this workspace (mockup 1b): no Stop, and how to stop it. */
export function outsideNotice(s: Strings): ElementNode {
  return el("ui-panel", { label: s.t("outsideTitle") }, [
    el("ui-stack", { gap: 1, pad: 3 }, [
      el("ui-row", { gap: 2 }, [el("ui-badge", { icon: "info" }, [s.t("outsideTitle")])]),
      small(s.rich("outsideText", { command: code(s.t("serveCommand")) }), false),
    ]),
  ]);
}

/** The words of the download's title: under way, ended well, or cancelled. */
function titleOf(d: Download, s: Strings): string {
  if (d.state === "done") return s.t(d.update ? "updateDone" : "downloadDone", { model: d.model });
  if (d.state === "cancelled") return s.t("downloadCancelled", { model: d.model });
  return s.t(d.update ? "updating" : "downloading", { model: d.model });
}

/** How much, and while it runs how fast and how long is left. */
const lineOf = (d: Download, s: Strings) => downloadLine(d.state === "running" ? d : { ...d, rate: null, remainingMs: null }, s);

/**
 * The download (mockup 1): its title, how much and how fast, Cancel and the bar while it runs;
 * once done, where conversations offer it, and Dismiss; once cancelled, what Ollama keeps of it
 * (the files downloaded so far, which a new pull resumes from and Ollama deletes when it starts:
 * server/download.go and PruneLayers in Ollama's server/images.go), Download again and Dismiss.
 * Built once per download and state, updated in place.
 */
export function downloadPanel(s: Strings, acts: Actions, dismiss: () => void): (d: Download) => Drawn<Download> {
  return (first) => {
    const title = new LiveText("");
    const line = new LiveText("");
    const running = first.state === "running";
    const bar = el("ui-progress", { label: titleOf(first, s), max: 100 });
    const value = new LiveProp(bar, "value");
    const words = new LiveProp(bar, "valueText");
    const cancel = el("ui-button", { icon: "x", emphasis: "low" }, [s.t("cancel")], { press: () => void acts.cancel() });
    const held = new LiveProp(cancel, "disabled");
    const close = el("ui-button", { icon: "check", emphasis: "low" }, [s.t("dismiss")], { press: dismiss });
    let actions: ElementNode[] = [close];
    let note: ElementNode[] = [small(s.rich("detectNote", { providers: providersLink(s.locale) }))];
    if (running) {
      actions = [cancel];
      note = [bar];
    } else if (first.state === "cancelled") {
      const again = el("ui-button", { icon: "download", emphasis: "low" }, [s.t("resume")], { press: () => void acts.download(first.model, first.update) });
      actions = [again, close];
      note = [small([s.t("cancelledKept", { model: first.model })])];
    }
    const head = el("ui-row", { gap: 2, justify: "between" }, [
      el("ui-stack", { gap: 0 }, [el("ui-text", { emphasis: "high" }, [title.node]), el("ui-text", { size: "small", emphasis: "low" }, [line.node])]),
      el("ui-row", { gap: 1 }, actions),
    ]);
    const node = el("ui-panel", { label: s.t("downloadHeading") }, [el("ui-stack", { gap: 2, pad: 3 }, [head, ...note])]);
    const update = (d: Download): MutationRecord[] => {
      const out = [...title.set(titleOf(d, s)), ...line.set(lineOf(d, s))];
      if (!running) return out;
      return [...out, ...value.set(downloadPercent(d)), ...words.set(lineOf(d, s)), ...held.set(acts.isBusy("cancel") ? true : null)];
    };
    return { node, update };
  };
}
