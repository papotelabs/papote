// The body of an automated note (wiki: Automated notes › The panel, › Panel states): one status
// line (a mark with the state's name, the sentence, what can be done), then this computer's last
// output drawn as a note's text is, and Run now for the frame's head. The state and the output are
// this computer's (views/local.ts); each part is drawn again only when what it shows changed.
//
// Run now and Run here are the person's press: `runAutomation` and `approveAutomation` are called
// at once in the press's handler, one act per press, with the hash the panel showed. What an act
// came to is a toast of the note's (views/failures.ts, views/runTell.ts): a refusal, the run's
// start then its end. A state or an output that could not be asked is "not loaded", with Retry.

import { CallError, approveAutomation, call, el, insert, remove, runAutomation, send, setProp, setText, text, toast, workspaceLink, type ElementNode, type MutationRecord, type WireText } from "@papote/plugin/view";
import type { PanelData } from "../shared/types.ts";
import { agentLine, asState, statusOf, type Automation, type Status } from "./automation.ts";
import { automationToast, notLoaded, tell } from "./failures.ts";
import type { PanelHost } from "./frame.ts";
import { runStopped, tellRun } from "./runTell.ts";

export class AutomatedBody {
  /** The status part, then the output part. */
  readonly node: ElementNode<"ui-stack">;
  /** Run now, for the frame's head: disabled and reading "Running since 07:30" during a run. */
  readonly run: ElementNode<"ui-button">;
  private readonly runText: WireText;
  /** What each part was last drawn from. */
  private readonly drawn: { status: string; output: string; run: string };
  private readonly host: PanelHost;
  private readonly unwatch: () => void;
  private panel: PanelData;
  private automation: Automation;
  /** The approval hash of `automation`, as read with it: what an act approves, never a newer hash of the core's. */
  private hash: string | undefined;
  private gone = false;

  constructor(host: PanelHost, panel: PanelData, automation: Automation) {
    this.host = host;
    this.panel = panel;
    this.automation = automation;
    this.hash = host.data.hashOf(panel.id);
    const status = this.status();
    const look = this.runLook(status);
    this.runText = text(look.text);
    this.run = el("ui-button", { emphasis: "low", size: "small", icon: "play", disabled: look.disabled, ...(look.label === null ? {} : { label: look.label }) }, [this.runText], {
      press: () => void this.act("run"),
    });
    this.drawn = { status: this.statusKey(status), output: this.outputKey(), run: JSON.stringify(look) };
    this.node = el("ui-stack", { gap: 3 }, [this.statusPart(status), this.outputPart()]);
    this.unwatch = host.local.watch(panel.id, () => {
      if (!this.gone) send(...this.refresh());
    });
  }

  dispose(): void {
    this.gone = true;
    this.unwatch();
  }

  /** The records that show `panel` with its automation as now saved (and read with its hash). */
  update(panel: PanelData, automation: Automation): MutationRecord[] {
    this.panel = panel;
    this.automation = automation;
    this.hash = this.host.data.hashOf(panel.id);
    return this.refresh();
  }

  private status(): Status {
    return statusOf(this.host.w, this.automation, this.host.local.known(this.panel.id), Date.now());
  }

  private statusKey(status: Status): string {
    return JSON.stringify([status, status.approvable ? [this.automation.prompt, agentLine(this.automation)] : null]);
  }

  private outputKey(): string {
    const output = this.host.local.output(this.panel.id);
    return output === undefined ? "asked" : JSON.stringify(output);
  }

  private runLook(status: Status): { text: string; disabled: boolean; label: string | null } {
    const w = this.host.w;
    if (status.since !== undefined) return { text: w.t("runningSince", { time: status.since }), disabled: true, label: null };
    return { text: w.t("runNow"), disabled: !status.runnable, label: w.t("runNowOf", { title: this.panel.title }) };
  }

  /** The records that draw again the parts whose content changed. */
  private refresh(): MutationRecord[] {
    const status = this.status();
    const out: MutationRecord[] = [];
    const statusKey = this.statusKey(status);
    if (statusKey !== this.drawn.status) {
      this.drawn.status = statusKey;
      out.push(remove(this.node, 0), insert(this.node, 0, this.statusPart(status)));
    }
    const outputKey = this.outputKey();
    if (outputKey !== this.drawn.output) {
      this.drawn.output = outputKey;
      out.push(remove(this.node, 1), insert(this.node, 1, this.outputPart()));
    }
    const look = this.runLook(status);
    if (JSON.stringify(look) !== this.drawn.run) {
      this.drawn.run = JSON.stringify(look);
      out.push(setText(this.runText, look.text), setProp(this.run, "disabled", look.disabled), setProp(this.run, "label", look.label));
    }
    return out;
  }

  /** The status line: the state in a mark (an icon and its name) and a sentence, then what can be done. */
  private statusPart(status: Status): ElementNode {
    const w = this.host.w;
    const rows: ElementNode[] = [
      el("ui-row", { gap: 2, align: "center", wrap: true }, [el("ui-status", { state: status.state }, [w.t(status.word)]), el("ui-text", { size: "small" }, [status.text])]),
    ];
    const actions: ElementNode[] = [];
    if (status.link) actions.push(el("ui-link", { href: status.link.href }, [status.link.label]));
    if (status.approvable) actions.push(el("ui-button", { size: "small" }, [w.t("runHere")], { press: () => void this.act("approve") }));
    if (status.conversation !== undefined) {
      actions.push(el("ui-link", { href: workspaceLink([], { c: status.conversation }) }, [w.t(status.running ? "openRun" : "openLastRun")]));
    }
    if (status.running) actions.push(el("ui-button", { size: "small" }, [w.t("stop")], { press: () => void this.stop() }));
    // Why the states were not read is a toast: here, that this one is missing, and Retry.
    if (status.kind === "unread") actions.push(el("ui-button", { size: "small", emphasis: "low", icon: "refresh-cw" }, [w.t("retry")], { press: () => this.host.local.again(true) }));
    if (actions.length > 0) rows.push(el("ui-row", { gap: 3, align: "center", wrap: true }, actions));
    if (status.approvable) {
      // Not approved here: what a press on Run here or Run now approves, read only.
      rows.push(
        el("ui-stack", { gap: 1 }, [
          el("ui-text", { size: "small", emphasis: "low" }, [w.t("promptField")]),
          el("ui-text", {}, [this.automation.prompt]),
          el("ui-text", { size: "small", emphasis: "low" }, [w.t("agentField")]),
          el("ui-text", {}, [agentLine(this.automation)]),
        ]),
      );
    }
    return el("ui-stack", { gap: 2 }, rows);
  }

  /**
   * This computer's last output, drawn as a note's text; else that there is none, that its file
   * cannot be read (a state of the file), or that it was not loaded (asking failed: a toast says why).
   */
  private outputPart(): ElementNode {
    const w = this.host.w;
    const output = this.host.local.output(this.panel.id);
    if (output === undefined) return el("ui-stack", {});
    if (output !== null && "unread" in output) return notLoaded(w, "missingOutput", () => this.host.local.again(true));
    if (output !== null && "unreadable" in output) return el("ui-text", { tone: "warning" }, [w.t("outputUnreadable")]);
    if (output === null || output.text.trim() === "") return el("ui-text", { emphasis: "low" }, [w.t("noOutput")]);
    return el("ui-markdown", { text: output.text, wikiLinks: true, httpLinks: true });
  }

  /** Tells an act that was refused, in the note's own toast. */
  private refused(text: string): void {
    tell(this.host.w, automationToast(this.panel.id), text);
  }

  /** The automation changed since it was shown: its state and the file are read again, and the person presses again on what is then shown. */
  private async changed(key: string): Promise<void> {
    await this.host.local.readOne(key);
    this.host.reload();
    this.refused(this.host.w.t("actChanged"));
  }

  /**
   * Run now (approves what is shown and runs it once) or Run here (approves it): sent at once, in
   * the press, with the hash of the automation shown, never the core's state's, which may be of a
   * change not drawn yet. A hash that is no longer the core's approves nothing ([`changed`]).
   */
  private async act(what: "run" | "approve"): Promise<void> {
    const w = this.host.w;
    const key = this.panel.id;
    if (!this.host.local.known(key).state) return;
    const hash = this.hash;
    if (hash === undefined) {
      await this.changed(key);
      return;
    }
    const since = this.host.local.mark();
    try {
      const done = what === "run" ? await runAutomation(key, hash) : await approveAutomation(key, hash);
      this.host.local.put(done.state, since);
      if (!("started" in done)) return;
      // A run launched here says so at once, then how it ended; one going already is not this press's.
      const from = asState(done.state)?.running?.startedAt;
      if (!done.started) toast(w.t("alreadyRunning"), { id: automationToast(key) });
      else if (from !== undefined) tellRun(w, this.host.local, key, this.panel.title, from);
    } catch (e) {
      const code = e instanceof CallError ? e.code : "";
      if (code === "changed-since-shown") {
        await this.changed(key);
      } else {
        this.refused(code === "no-gesture" ? w.t("actNoGesture") : w.t("actFailed", { reason: e instanceof Error ? e.message : String(e) }));
      }
    }
  }

  /** Stop: needs no press; the run ends failed, "Stopped", and the note keeps its text. */
  private async stop(): Promise<void> {
    const key = this.panel.id;
    runStopped(key);
    try {
      await call("automation.stop", { key });
    } catch (e) {
      runStopped(key, false);
      this.refused(this.host.w.t("actFailed", { reason: e instanceof Error ? e.message : String(e) }));
    }
  }
}
