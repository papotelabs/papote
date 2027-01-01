// The ComfyUI tab (`shell.tab` `comfyui`, marked `actsForPerson`: its Start and Stop act as the
// person). Its address picks the page:
// - none: ComfyUI's own interface in a frame under a slim bar while it runs; Start ComfyUI, its
//   folder and whether agents may start it while it does not;
// - `workflows`: the Agent workflows screen;
// - `image/<run>/<n>`: one image a run made, as the card shows it, opened from the card.
// The state is read every few seconds; the frame is built once per start and kept while the bar
// changes, so ComfyUI's page is never reloaded unasked. Failures are toasts. The image shown among a
// run's is in the address; the dialogs come back with what was typed (kept.ts). Bundled into
// dist/views/tab.js.

import { ROOT_ID, Region, ask, call, el, insert, keptState, navigate, onContext, onEnvironmentChange, onInit, poller, reason, remove, send, toast, type MutationRecord, type Poller } from "@papote/plugin/view";
import { stateOf, type ComfyState } from "../shared/types.ts";
import { act, tell } from "./act.ts";
import { bar, folderDialog, notRunning, type BarActions } from "./bar.ts";
import { controller, stoppedKey, type Controller } from "./imageController.ts";
import { folderDraft } from "./kept.ts";
import { COMFY_URL, STATE_MS, imageRoute, looksAbsolute, phaseOf, startFolder } from "./model.ts";
import { strings, type Strings } from "./strings.ts";
import { workflowsScreen, type Screen } from "./workflows.ts";

let s: Strings = strings("en");
let path: string[] = [];
let st: ComfyState | null = null;
let poll: Poller | null = null;
let page: { top: Region; main: Region; dialog: Region } | null = null;
let frameRev = 0;
let busy = false;
let stopping = false;
let toldRun: string | null = null;
let folder: { value: string; error: string | null; busy: boolean } | null = null;
let screen: Screen | null = null;
let image: { key: string; ctl: Controller } | null = null;

const small = (text: string) => el("ui-text", { size: "small", emphasis: "low" }, [text]);

async function refresh(): Promise<void> {
  await poll?.now();
}

const actions: BarActions = {
  start: async () => {
    if (!st || busy) return;
    busy = true;
    draw();
    const at = startFolder(st);
    await act("comfy.start", at ? { folder: at } : {}, (r) => s.t("startFailed", { reason: r }));
    busy = false;
    await refresh();
  },
  stopComfy: async () => {
    await act("comfy.stop", {}, (r) => s.t("stopFailed", { reason: r }));
    await refresh();
  },
  stopRun: async (job) => {
    stopping = true;
    draw();
    const answer = await act("job.cancel", { job }, (r) => s.t("cancelFailed", { reason: r }));
    if (answer) toast(s.t(stoppedKey(answer)));
    stopping = false;
    await refresh();
  },
  workflows: () => navigate({ path: ["workflows"] }),
  reload: () => {
    frameRev += 1;
    draw();
  },
  changeFolder: () => {
    folder = { value: st?.folder ?? st?.found ?? "", error: null, busy: false };
    folderDraft.set(folder.value);
    drawDialog();
  },
  startForAgents: async (on) => {
    await act("config.set", { startForAgents: on }, (r) => s.t("saveFailed", { reason: r }));
    await refresh();
  },
};

async function saveFolder(): Promise<void> {
  if (!folder || folder.busy) return;
  const value = folder.value.trim();
  if (!looksAbsolute(value)) {
    folder = { ...folder, error: s.t("folderEmpty") };
    drawDialog();
    return;
  }
  folder = { ...folder, busy: true, error: null };
  drawDialog();
  try {
    await call("config.set", { folder: value });
    folder = null;
    folderDraft.clear();
  } catch (e) {
    // In the dialog, where the person can fix what they typed.
    folder = { value, busy: false, error: reason(e) };
  }
  drawDialog();
  await refresh();
}

function drawDialog(): void {
  if (!page) return;
  send(...page.dialog.fill(folder ? folderDialog(s, folder.value, folder.error, folder.busy, {
    input: (v) => { if (folder) { folder.value = v; folderDraft.set(v); } },
    submit: () => void saveFolder(),
    close: () => { folder = null; folderDraft.clear(); drawDialog(); },
  }) : null));
}

/** The main page: the bar and ComfyUI's frame, or the place that starts it. */
function drawMain(p: NonNullable<typeof page>): MutationRecord[] {
  if (!st) return [...p.top.fill(null), ...p.main.show(["loading"], () => el("ui-spinner", { label: s.t("readingState") }))];
  const phase = phaseOf(st);
  if (phase !== "up") return [...p.top.fill(null), ...p.main.fill(notRunning(st, phase, s, actions, busy))];
  // The frame stays while ComfyUI runs; Reload builds it again. A query changes its address so
  // the browser loads it afresh. No height: under the page's stacks, the shell gives it the room
  // the bar leaves, at any window size.
  const src = frameRev === 0 ? `${COMFY_URL}/` : `${COMFY_URL}/?papote=${frameRev}`;
  return [...p.top.fill(bar(st, s, actions, stopping)), ...p.main.show(["frame", src, s.locale], () => el("ui-frame", { src, title: s.t("frameTitle") }))];
}

/** The run's page: one controller per run; the image shown among its images is the address's `n` (`draw` tells it). */
function drawImage(p: NonNullable<typeof page>, route: { run: string; n: number }): MutationRecord[] {
  const key = route.run;
  if (image?.key !== key) {
    image?.ctl.stop();
    image = {
      key,
      ctl: controller({
        job: route.run, shown: route.n - 1, strings: () => s, redraw: () => { if (page && image?.key === key) send(...drawImage(page, route)); },
        missing: () => { if (page && image?.key === key) send(...p.main.fill(small(s.t("cardGone")))); },
        // Previous, Next or a new variation: the image shown goes in the address, replaced.
        moved: (n) => { if (image?.key === key) navigate({ path: ["image", key, String(n + 1)], replace: true }); },
      }),
    };
  }
  const header = el("ui-page-header", { title: s.t("title"), icon: "image" }, [
    el("ui-page-toolbar", { label: s.t("actions"), items: [{ key: "back", label: s.t("backToComfy"), icon: "arrow-left" }] }, [], { press: () => navigate({ path: [] }) }),
  ]);
  // The tab page scrolls: a `ui-scroll` below the view's root would keep its default short height.
  return [...p.top.fill(header), ...p.main.fill(el("ui-stack", { gap: 3, pad: 4 }, [image.ctl.draw()]))];
}

/** The image page's controller goes with its page: its poll and its events stop. */
function dropImage(): void {
  image?.ctl.stop();
  image = null;
}

function dropScreen(): void {
  screen?.close();
  screen = null;
}

function draw(): void {
  if (!page) return;
  const p = page;
  const route = imageRoute(path);
  if (!route) dropImage();
  // The screen's node leaves the page with it, and a node removed is never put back: the next
  // visit builds a new screen, and reads the list again.
  if (path[0] !== "workflows") dropScreen();
  if (path[0] === "workflows") {
    const fresh = screen === null;
    screen ??= workflowsScreen(() => s, () => navigate({ path: [] }));
    send(...p.top.fill(null), ...p.main.show(["workflows", s.locale], () => screen?.node ?? null));
    screen.redraw();
    if (fresh) void screen.load();
    return;
  }
  if (route) {
    if (image?.key === route.run) image.ctl.show(route.n - 1);
    send(...drawImage(p, route));
    return;
  }
  if (path.length > 0) {
    send(...p.top.fill(null), ...p.main.fill(el("ui-empty", { title: s.t("imageNotFound"), icon: "image" }, [
      el("ui-button", { label: s.t("backToComfy") }, [s.t("backToComfy")], { press: () => navigate({ path: [] }) }),
    ])));
    return;
  }
  send(...drawMain(p));
}

function buildPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = { top: new Region({ gap: 0 }), main: new Region({ gap: 0 }), dialog: new Region({ gap: 0 }) };
  dropScreen();
  dropImage();
  out.push(insert(ROOT_ID, 0, el("ui-stack", { gap: 0 }, [page.top.node, page.main.node, page.dialog.node])));
  return out;
}

/** A new state: drawn, and a run of ComfyUI's that ended told once, with its last line. */
function take(next: ComfyState): void {
  st = next;
  const r = next.run;
  if (r && !r.live && !next.up && r.id !== toldRun) {
    toldRun = r.id;
    const line = r.lastLines.at(-1);
    if (r.state === "failed") tell(line ? s.t("ended", { line }) : s.t("endedNoLine"), { id: "comfy-ended" });
  }
  if (path.length === 0) draw();
  // ComfyUI started or stopped while the workflows are shown: what they can do changed.
  else if (path[0] === "workflows") screen?.comfyUp(next.up);
}

function startReading(): void {
  poll ??= poller<ComfyState | null>({
    read: async () => {
      const got = await ask("state.read", {}, stateOf, "the plugin's backend answered something else");
      if (got.ok) return got.value;
      tell(s.t("failed", { reason: got.reason }), { id: "state-read", action: { label: s.t("retry"), run: () => void refresh() } });
      return null;
    },
    onAnswer: (v) => { if (v) take(v); },
    everyMs: STATE_MS,
  });
  poll.start();
}

function pathOf(context: Record<string, unknown>): string[] {
  return Array.isArray(context.path) ? context.path.filter((p): p is string => typeof p === "string") : [];
}

onContext((context) => {
  path = pathOf(context);
  draw();
});

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale")) return;
  s = strings(locale);
  send(...buildPage());
  draw();
  drawDialog();
});

onInit(async (context, init) => {
  s = strings(init.locale);
  path = pathOf(context);
  // The dialogs as they were left, before the first draw (kept.ts).
  await keptState().load();
  const typed = folderDraft.get();
  if (typed !== null) folder = { value: typed, error: null, busy: false };
  send(...buildPage());
  draw();
  drawDialog();
  startReading();
});
