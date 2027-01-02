// The ComfyUI plugin's words, for its tab, its card and its Agent workflows screen, by key with
// named placeholders, and the locale's numbers, sizes, plurals and times (wiki: UI component
// guidelines › 1. Text: i18n). English only until Papote gives plugins catalogues: a locale
// without its own falls back to `en`, while numbers, sizes and plurals follow the view's locale.
// The pattern is the Ollama plugin's.

import { createStrings, type CoreStrings } from "@papote/plugin/provider";
import { formats } from "@papote/plugin/view";

const EN = {
  title: "ComfyUI",
  frameTitle: "ComfyUI's own interface",
  barLabel: "ComfyUI",
  actions: "ComfyUI actions",
  moreActions: "More",
  running: "Running",
  starting: "Starting",
  notRunning: "Not running",
  idle: "Idle",
  busyElsewhere: "Busy with a run not started from Papote",
  making: "Making “{prompt}”",
  makingFor: "for {agent}",
  queue: "{count} in the queue",
  stopRun: "Stop run",
  vram: "VRAM {used} / {total}",
  agentWorkflows: "Agent workflows",
  agentWorkflowsCount: "Agent workflows · {on}",
  reload: "Reload",
  stopComfy: "Stop ComfyUI",
  changeFolder: "Change folder",
  readingState: "Reading ComfyUI…",
  stateNotLoaded: "ComfyUI's state not loaded",
  failed: "Could not ask the plugin's backend: {reason}",
  retry: "Retry",

  downTitle: "ComfyUI is not running",
  downText: "Start it here: Papote runs it from its folder, and its interface opens in this tab.",
  downNoFolder: "Papote does not know where ComfyUI is on this computer yet. Choose its folder to start it here.",
  chooseFolder: "Choose folder",
  startingTitle: "ComfyUI is starting",
  startingText: "Its interface shows here once it answers on {address}; the first start can take a minute.",
  start: "Start ComfyUI",
  folder: "Folder",
  noFolder: "Not chosen yet",
  foundFolder: "{folder} (found)",
  command: "Command",
  startForAgents: "Start it when an agent asks for an image",
  startForAgentsDetail: "The conversation's approval mode decides whether you are asked first.",
  startForAgentsNever: "Agents can start it once you have started it here.",
  startFailed: "Could not start ComfyUI: {reason}",
  stopFailed: "Could not stop ComfyUI: {reason}",
  ended: "ComfyUI stopped: {line}",
  endedNoLine: "ComfyUI stopped.",
  saveFailed: "Could not save the setting: {reason}",
  cancelFailed: "Could not stop the run: {reason}",
  stopped: "Stopped the image.",
  stopUnsure: "ComfyUI could not confirm the image is stopped: it is not sent again, and shows here if it is made.",

  folderTitle: "ComfyUI's folder",
  folderLabel: "Folder",
  folderPlaceholder: "C:\\ComfyUI_windows_portable",
  folderHelp: "The folder that holds python_embeded (the portable build), or ComfyUI with its .venv.",
  folderSave: "Use this folder",
  folderEmpty: "Give the folder's whole path.",
  cancel: "Cancel",

  imagePrompt: "Prompt",
  imageWorkflow: "Workflow",
  imageSize: "Size",
  imageSeed: "Seed",
  imageTime: "Time",
  imageFile: "File",
  imageSteps: "Steps",
  open: "Open",
  copyPath: "Copy path",
  copied: "Path copied.",
  showInFolder: "Show in folder",
  variation: "Make a variation",
  received: "What the model received",
  imageAlt: "Image made by ComfyUI from “{prompt}”",
  ofImages: "{n} of {count}",
  previous: "Previous image",
  next: "Next image",
  waiting: "Waiting for ComfyUI to start",
  queued: "Waiting in ComfyUI's queue",
  queuedAhead: "Waiting in ComfyUI's queue, {ahead} ahead",
  generating: "Generating",
  steps: "{steps} steps",
  noSteps: "ComfyUI tells its steps only to its own page: the time shows instead.",
  cancelled: "Cancelled",
  imageFailed: "No image: {reason}",
  cardGone: "This image is no longer kept: the plugin keeps the last 100 runs.",
  cardOld: "This card was made by another version of the ComfyUI plugin.",
  runNotLoaded: "The run not loaded",
  backToComfy: "Back to ComfyUI",
  imageNotFound: "No such image",

  wfTitle: "Agent workflows",
  wfIntro: "What agents may run with comfyui__generate, text to image for now. Each one's inputs are what an agent can set.",
  wfAdd: "Add workflow",
  wfBuiltin: "Built in",
  wfOn: "On for agents",
  wfTest: "Test",
  wfTesting: "Testing…",
  wfRemove: "Remove",
  wfReplace: "Replace file",
  wfEdit: "Edit",
  wfInputs: "Inputs",
  wfKept: "Kept as saved: {kept}",
  wfProblems: "ComfyUI lacks what this workflow needs",
  wfUnknown: "Start ComfyUI to check the models and nodes this workflow needs.",
  wfModelReads: "What the model reads",
  wfLastTest: "Last test",
  wfTestOk: "Worked in {seconds}",
  wfTestOkNoTime: "Worked",
  wfTestFailed: "Failed: {message}",
  wfNever: "Not tested",
  wfAddInput: "Add input",
  wfRemoveInput: "Remove input {name}",
  wfNameInput: "Input name",
  wfField: "Field",
  wfAddTitle: "Add a workflow",
  wfReplaceTitle: "Replace the workflow's file",
  wfName: "Name",
  wfId: "Id agents call it by",
  wfDescription: "What the model reads",
  wfDescriptionHelp: "When to use it and what it makes, in plain words.",
  wfFile: "The workflow in API format",
  wfFileHelp: "In ComfyUI: Workflow › Export (API), then paste the file's text here.",
  wfSource: "File name",
  wfSave: "Add",
  wfSaveReplace: "Replace",
  wfSaveEdit: "Save",
  wfMissing: "Give it a name, an id and the workflow's text.",
  wfRemoveTitle: "Remove {name}?",
  wfRemoveText: "Agents can no longer run it. ComfyUI's own files are not touched.",
  wfFailed: "Could not change the workflow: {reason}",
  wfNotLoaded: "Workflows not loaded",
  wfFull: "There are {max} workflows: remove one to add another.",
  wfDropped: "No longer in the file, so removed: {names}",
  wfDefault: "Default",
  wfRandom: "random",
  wfNone: "none",
  wfSeedNotWhole: "The seed must be a whole number, not “{text}”. Leave it empty for a random seed.",
  wfNotWhole: "The default of {name} must be a whole number, not “{text}”.",
  wfNotNumber: "The default of {name} must be a number, not “{text}”.",
  wfNotBoolean: "The default of {name} must be true or false, not “{text}”.",

  justNow: "just now",
} as const;

export type Key = keyof typeof EN;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

export interface Strings extends CoreStrings<Key, never> {
  /** A size by the SDK's convention: `12 GB`. */
  bytes(n: number): string;
  /** Seconds to a tenth, without a trailing `.0`: `3.5 s`. */
  seconds(s: number): string;
}

export function strings(locale: string): Strings {
  const core = createStrings<Key, never>(locale, EN, CATALOGUES);
  const f = formats(core.locale);
  const tenth = new Intl.NumberFormat(core.locale, { maximumFractionDigits: 1 });
  return { ...core, bytes: (n) => f.bytes(n), seconds: (s) => `${tenth.format(s)} s`, time: (ms) => f.time(ms) };
}
