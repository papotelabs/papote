// The Agent workflows screen (the tab's `workflows` address): what agents may run with
// comfyui__generate, each workflow with its switch, its inputs, what it keeps as saved, what
// ComfyUI lacks for it, its last test and what the model reads; Add workflow, Test, Replace file,
// Edit, Add input and Remove. The built-in workflow is switched and tested only. A dialog with what
// was typed comes back once the list is read (kept.ts); one whose workflow is gone does not.

import { Region, call, el, isObject, onViewEvent, reason, send, type ElementNode } from "@papote/plugin/view";
import { jobOf, jobsEventOf, literalsOf, workflowListOf, type WorkflowItem, type WorkflowList } from "../shared/types.ts";
import { act, tell } from "./act.ts";
import { dialogDraft, keepDialog, type KeptDialog } from "./kept.ts";
import { defaultProblem, idFromName, parseDefault } from "./model.ts";
import type { Strings } from "./strings.ts";
import { dialogNode, type Dialog } from "./workflowDialogs.ts";

export interface Screen {
  node: ElementNode;
  load(): Promise<void>;
  redraw(): void;
  /** Whether ComfyUI answers now, from the tab's state: the list is read again when that changed. */
  comfyUp(up: boolean): void;
  /** The screen left the page: it draws nothing more, and its event handler does nothing. */
  close(): void;
}

const small = (text: string) => el("ui-text", { size: "small", emphasis: "low" }, [text]);

export function workflowsScreen(strings: () => Strings, back: () => void): Screen {
  const body = new Region({ gap: 0 });
  const dialogRegion = new Region({ gap: 0 });
  const node = el("ui-stack", { gap: 0 }, [body.node, dialogRegion.node]);
  let list: WorkflowList | null = null;
  let failed = false;
  let dialog: Dialog | null = null;
  let error: string | null = null;
  let busy = false;
  const testing = new Set<string>();

  let loading = false;
  let closed = false;

  // Each request that answers the list gets a number when sent; an answer is drawn only when no
  // later request's was. The backend answers in turn, but the answers may come back out of it: a
  // list read before a change would otherwise put the change back on screen.
  let sent = 0;
  let shown = 0;

  /** Whether `v` is a list; drawn unless an answer to a request sent after `at` already was. */
  const take = (v: unknown, at: number) => {
    const next = workflowListOf(v);
    if (next && at > shown) {
      list = next;
      shown = at;
    }
    return next !== null;
  };

  /** The inputs a new file no longer holds, told once the backend answered. */
  function tellDropped(answer: unknown): void {
    const dropped = isObject(answer) && Array.isArray(answer.dropped) ? answer.dropped.filter((d): d is string => typeof d === "string") : [];
    if (dropped.length) tell(strings().t("wfDropped", { names: dropped.join(", ") }));
  }

  async function load(): Promise<void> {
    if (closed) return;
    const s = strings();
    loading = true;
    const at = ++sent;
    try {
      failed = !take(await call("workflows.list", {}), at);
    } catch (e) {
      failed = true;
      tell(s.t("failed", { reason: reason(e) }), { id: "workflows-load", action: { label: s.t("retry"), run: () => void load() } });
    }
    loading = false;
    redraw();
    if (!failed) await restore();
  }

  /** Whether the kept dialog was looked at: once per screen, after its first list. */
  let restored = false;

  /** Opens the dialog kept from before with what was typed; one whose workflow is gone is dropped, silently. */
  async function restore(): Promise<void> {
    if (restored || list === null) return;
    restored = true;
    const was = dialogDraft.get();
    if (was === null || dialog !== null) return;
    if (was.kind === "add") return open({ ...was });
    const wf = list.workflows.find((w) => w.id === was.wf && !w.builtin);
    if (wf === undefined) return keepDialog(null);
    if (was.kind === "replace") open({ kind: "replace", wf, text: was.text, source: was.source });
    else if (was.kind === "edit") open({ kind: "edit", wf, name: was.name, description: was.description, defaults: was.defaults });
    else await openInput(wf, was);
  }

  async function change(method: string, args: Record<string, unknown>): Promise<boolean> {
    const s = strings();
    const at = ++sent;
    const answer = await act<Record<string, unknown>>(method, args, (r) => s.t("wfFailed", { reason: r }));
    if (answer === null || !take(answer, at)) {
      // A switch moves on screen before it is asked: the list as the backend holds it puts it
      // back, with any change made before the error.
      await load();
      return false;
    }
    tellDropped(answer);
    redraw();
    return true;
  }

  /** The tests going: their run's id, and the workflow tested. */
  const tests = new Map<string, string>();
  /** Tests asked and not answered yet, and the test runs a `jobs` event told ended meanwhile. */
  let asking = 0;
  const endedEarly = new Set<string>();

  async function test(wf: WorkflowItem): Promise<void> {
    testing.add(wf.id);
    redraw();
    const s = strings();
    asking += 1;
    const job = jobOf(await act("workflows.test", { id: wf.id }, (r) => s.t("wfFailed", { reason: r })));
    asking -= 1;
    // The outcome lands on the workflow when the image ends, which the `jobs` event tells; it
    // may tell it before this answer comes.
    const ended = job === null || job.final || endedEarly.has(job.id);
    if (asking === 0) endedEarly.clear();
    if (job && !ended) tests.set(job.id, wf.id);
    else {
      testing.delete(wf.id);
      await load();
    }
  }

  // A view keeps its event handlers: a screen closed ignores them.
  onViewEvent("jobs", (data) => {
    if (closed) return;
    const finals = jobsEventOf(data).filter((j) => j.final);
    if (asking > 0) for (const j of finals) if (j.test) endedEarly.add(j.id);
    const ended = finals.filter((j) => tests.has(j.id));
    for (const j of ended) {
      testing.delete(tests.get(j.id) ?? "");
      tests.delete(j.id);
    }
    // A Test started elsewhere, or from this screen before it was opened again, leaves its outcome
    // on a workflow shown here all the same (or soon shown: a first read may predate it).
    const shownTest = finals.some((j) => j.test && (list === null || list.workflows.some((w) => w.id === j.workflow)));
    if (ended.length || shownTest) void load();
  });

  function comfyUp(up: boolean): void {
    if (list !== null && list.comfyUp !== up && !loading) void load();
  }

  function open(d: Dialog): void {
    dialog = d;
    error = null;
    keepDialog(d);
    drawDialog();
  }

  /** Add input, with its fields as kept (`was`) when it comes back: a field the file no longer holds is not picked. */
  async function openInput(wf: WorkflowItem, was?: Extract<KeptDialog, { kind: "input" }>): Promise<void> {
    const s = strings();
    const literals = literalsOf(await act("workflows.literals", { id: wf.id }, (r) => s.t("wfFailed", { reason: r })));
    const pick = was !== undefined && literals?.some((l) => `${l.node}\u0000${l.field}` === was.pick) ? was.pick : "";
    if (literals) open({ kind: "input", wf, literals, pick, name: was?.name ?? "" });
  }

  async function submit(): Promise<void> {
    const d = dialog;
    if (!d || busy) return;
    const s = strings();
    let method = "";
    let args: Record<string, unknown> = {};
    switch (d.kind) {
      case "add":
        if (!d.name.trim() || !d.id.trim() || !d.text.trim()) { error = s.t("wfMissing"); drawDialog(); return; }
        method = "workflows.add";
        args = { text: d.text, id: d.id.trim(), name: d.name.trim(), description: d.description, ...(d.source.trim() ? { source: d.source.trim() } : {}) };
        break;
      case "replace":
        if (!d.text.trim()) { error = s.t("wfMissing"); drawDialog(); return; }
        method = "workflows.replace";
        args = { id: d.wf.id, text: d.text, ...(d.source.trim() ? { source: d.source.trim() } : {}) };
        break;
      case "edit": {
        const defaults: Record<string, unknown> = {};
        for (const i of d.wf.inputs.filter((x) => x.name !== "prompt")) {
          const typed = d.defaults[i.name] ?? "";
          // Typed and not of its kind: said here, never saved as empty (a seed would turn random).
          const problem = defaultProblem(i.kind, typed);
          if (problem) {
            const text = typed.trim().slice(0, 40);
            error = problem === "notWhole" && i.name === "seed" ? s.t("wfSeedNotWhole", { text })
              : s.t(problem === "notWhole" ? "wfNotWhole" : problem === "notBoolean" ? "wfNotBoolean" : "wfNotNumber", { name: i.name, text });
            drawDialog();
            return;
          }
          defaults[i.name] = parseDefault(i.kind, typed);
        }
        method = "workflows.update";
        args = { id: d.wf.id, name: d.name, description: d.description, defaults };
        break;
      }
      case "input": {
        const [nodeId, fieldName] = d.pick.split("\u0000");
        if (!nodeId || !fieldName || !d.name.trim()) { error = s.t("wfMissing"); drawDialog(); return; }
        method = "workflows.addInput";
        args = { id: d.wf.id, name: d.name.trim(), node: nodeId, field: fieldName };
        break;
      }
      case "remove":
        method = "workflows.remove";
        args = { id: d.wf.id };
    }
    busy = true;
    drawDialog();
    const at = ++sent;
    try {
      const answer = await call(method, args);
      if (take(answer, at)) {
        dialog = null;
        keepDialog(null);
        tellDropped(answer);
      }
    } catch (e) {
      // In the dialog, where the person can fix what they typed.
      error = reason(e);
    }
    busy = false;
    drawDialog();
    redraw();
  }

  function drawDialog(): void {
    if (closed) return;
    const s = strings();
    send(...dialogRegion.fill(dialog ? dialogNode(dialog, s, error, busy, {
      change: (patch) => {
        if (!dialog) return;
        const next = { ...dialog, ...patch } as Dialog;
        // The id follows the name until the person types one; the dialog sets it in its field.
        const filled = next.kind === "add" && !next.idTouched && "name" in patch ? { id: idFromName(next.name) } : undefined;
        dialog = { ...next, ...filled } as Dialog;
        keepDialog(dialog);
        return filled;
      },
      submit: () => void submit(),
      close: () => { dialog = null; keepDialog(null); drawDialog(); },
    }) : null));
  }

  function card(wf: WorkflowItem, s: Strings): ElementNode {
    const items = [
      { key: "test", label: testing.has(wf.id) ? s.t("wfTesting") : s.t("wfTest"), icon: "flask-conical", disabled: testing.has(wf.id) || !list?.comfyUp },
      ...(wf.builtin ? [] : [
        { key: "edit", label: s.t("wfEdit"), icon: "pencil", show: "menu" as const },
        { key: "input", label: s.t("wfAddInput"), icon: "plus", show: "menu" as const },
        { key: "replace", label: s.t("wfReplace"), icon: "upload", show: "menu" as const },
        { key: "remove", label: s.t("wfRemove"), icon: "trash-2", show: "menu" as const, danger: true },
      ]),
    ];
    const press = ({ key }: { key: string }) => {
      if (key === "test") void test(wf);
      else if (key === "edit") open({ kind: "edit", wf, name: wf.name, description: wf.description, defaults: Object.fromEntries(wf.inputs.map((i) => [i.name, i.default === null ? "" : String(i.default)])) });
      else if (key === "input") void openInput(wf);
      else if (key === "replace") open({ kind: "replace", wf, text: "", source: wf.source ?? "" });
      else if (key === "remove") open({ kind: "remove", wf });
    };
    const inputs = el("ui-table", { label: s.t("wfInputs"), keep: `inputs:${wf.id}`, columns: [{ label: s.t("wfNameInput") }, { label: s.t("wfField"), hideBelow: "regular" }, { label: s.t("wfDefault") }, { label: "", align: "end" }] },
      wf.inputs.map((i) => el("ui-table-row", { key: i.name }, [
        el("ui-code", {}, [i.name]),
        small(`${i.nodeClass} › ${i.field}`),
        el("ui-text", {}, [i.default === null ? s.t("wfRandom") : i.default === "" ? s.t("wfNone") : String(i.default).slice(0, 80)]),
        wf.builtin || i.name === "prompt" ? el("ui-text", {}, [""]) : el("ui-icon-button", { icon: "x", label: s.t("wfRemoveInput", { name: i.name }), size: "small" }, [], {
          press: () => void change("workflows.removeInput", { id: wf.id, name: i.name }),
        }),
      ])));
    const last = wf.lastTest;
    const testLine = !last ? s.t("wfNever") : last.ok ? (last.seconds !== null ? s.t("wfTestOk", { seconds: s.seconds(last.seconds) }) : s.t("wfTestOkNoTime")) : s.t("wfTestFailed", { message: last.message ?? "" });
    const problems = wf.problems === null ? small(s.t("wfUnknown"))
      : wf.problems.length ? el("ui-callout", { tone: "warning", title: s.t("wfProblems") }, wf.problems.map((p) => el("ui-text", { size: "small" }, [p]))) : null;
    const subtitle = [wf.id, wf.builtin ? s.t("wfBuiltin") : wf.source].filter(Boolean).join(" · ");
    return el("ui-card", { title: wf.name, subtitle, level: 3 }, [
      el("ui-card-actions", {}, [
        el("ui-switch", { label: s.t("wfOn"), checked: wf.enabled }, [], { change: ({ checked }) => void change("workflows.update", { id: wf.id, enabled: checked }) }),
        el("ui-toolbar", { label: wf.name, overflowLabel: s.t("moreActions"), items }, [], { press }),
      ]),
      el("ui-stack", { gap: 3 }, [
        ...(wf.description ? [el("ui-text", {}, [wf.description])] : []),
        ...(problems ? [problems] : []),
        inputs,
        ...(wf.kept ? [small(s.t("wfKept", { kept: wf.kept }))] : []),
        el("ui-kv", { label: wf.name }, [el("ui-kv-item", { label: s.t("wfLastTest") }, [testLine])]),
        el("ui-disclosure", { label: s.t("wfModelReads"), keep: `reads:${wf.id}` }, [el("ui-code", {}, [wf.forModel])]),
      ]),
    ]);
  }

  function redraw(): void {
    if (closed) return;
    const s = strings();
    const full = list !== null && list.workflows.length >= list.max;
    const header = el("ui-page-header", { title: s.t("wfTitle"), icon: "workflow", meta: s.t("wfIntro") }, [
      el("ui-page-toolbar", { label: s.t("actions"), items: [
        { key: "back", label: s.t("backToComfy"), icon: "arrow-left", show: "auto" },
        { key: "add", label: s.t("wfAdd"), icon: "plus", disabled: full },
      ] }, [], { press: ({ key }) => {
        if (key === "back") back();
        else open({ kind: "add", text: "", name: "", id: "", idTouched: false, description: "", source: "" });
      } }),
    ]);
    let content: ElementNode;
    if (list === null) content = failed ? small(s.t("wfNotLoaded")) : el("ui-spinner", { label: s.t("readingState") });
    else content = el("ui-stack", { gap: 4, pad: 3 }, [...(full ? [small(s.t("wfFull", { max: list.max }))] : []), ...list.workflows.map((w) => card(w, s))]);
    // The tab page scrolls: a `ui-scroll` below the view's root would keep its default short height.
    send(...body.fill(el("ui-stack", { gap: 0 }, [header, content])));
  }

  return { node, load, redraw, comfyUp, close: () => { closed = true; } };
}
