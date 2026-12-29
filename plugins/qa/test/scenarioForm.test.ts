// New scenario, Edit and Delete (views/scenarioForm.ts, scenarioDetail.ts, tab.ts): the form's
// fields and what Save sends, the backend's refusal told inline, accepting a proposed scenario,
// Cancel, and the confirmation of Delete.

import { afterEach, describe, expect, it, vi } from "vitest";
import { inputOf, splitSteps, splitTags } from "../views/scenarioForm.ts";
import { act, boot, header, rowKeys, showRows } from "./harness.ts";
import { signIn } from "./fixtures.ts";
import type { FakeShell, Node } from "./fakeShell.ts";

afterEach(() => vi.useRealTimers());

const field = (shell: FakeShell, label: string) => ["ui-text-field", "ui-text-area", "ui-combobox"].flatMap((tag) => shell.all(tag, { label }))[0]!;
const type = (shell: FakeShell, label: string, value: string) => act(shell, field(shell, label), "input", { value });
const saves = (shell: FakeShell) => shell.calls.filter((c) => c.handler === "saveScenario").map((c) => c.args);

describe("the form's values", () => {
  it("splits tags on commas and steps on lines, trimmed, without empties or repeats", () => {
    expect(splitTags(" auth, smoke ,, auth,")).toEqual(["auth", "smoke"]);
    expect(splitSteps("Open\r\n\n  Press  \n")).toEqual(["Open", "Press"]);
    expect(inputOf({ name: " N ", dir: "", script: " dev ", tags: "a", goal: " g ", steps: "1\n2", expected: " e " }, null))
      .toEqual({ name: "N", script: "dev", tags: ["a"], goal: "g", steps: ["1", "2"], expected: "e" });
    expect(inputOf({ name: "N", dir: "", script: "dev", tags: "", goal: "", steps: "", expected: "" }, "n")).toMatchObject({ id: "n", dir: "", tags: [], steps: [] });
  });

  it("sends the folder cleaned of stray slashes and spaces, for a new scenario only when it is not the top level", () => {
    const base = { name: "N", script: "dev", tags: "", goal: "", steps: "", expected: "" };
    expect(inputOf({ ...base, dir: " /auth//login\\ " }, null).dir).toBe("auth/login");
    expect(inputOf({ ...base, dir: "  " }, null)).not.toHaveProperty("dir");
  });
});

describe("the Folder field", () => {
  it("offers the existing folders and saves the typed path with the scenario", async () => {
    const { shell } = await boot({ prepare: (backend) => { backend.dirs = ["auth/login", "billing"]; } });
    await act(shell, header(shell).newScenario);
    const folder = shell.one("ui-combobox", { label: "Folder" });
    expect(folder.props.options).toEqual([{ value: "auth", icon: "folder" }, { value: "auth/login", icon: "folder" }, { value: "billing", icon: "folder" }]);
    await type(shell, "Name", "Deep one");
    await type(shell, "Runner script", "dev");
    await act(shell, folder, "input", { value: "auth/login/new" });
    await act(shell, shell.byText("ui-button", "Save"));
    expect(saves(shell)[0]).toMatchObject({ name: "Deep one", dir: "auth/login/new" });
    await showRows(shell);
    expect(rowKeys(shell)).toContain("dir:auth/login/new");
    expect(rowKeys(shell)).toContain("auth/login/new/deep-one");
  });

  it("starts at the scenario's own folder when editing, and sends it back", async () => {
    const { shell } = await boot({ scenarios: [{ ...signIn, id: "auth/sign-in", dir: "auth" }] });
    await act(shell, shell.one("ui-tree"), "select", { selected: ["auth/sign-in"], via: "click", mods: {} });
    expect(shell.text()).toContain("auth");
    await act(shell, shell.byText("ui-button", "Edit"));
    expect(shell.one("ui-combobox", { label: "Folder" }).props.value).toBe("auth");
    await act(shell, shell.one("ui-combobox", { label: "Folder" }), "input", { value: "" });
    await act(shell, shell.byText("ui-button", "Save"));
    expect(saves(shell)[0]).toMatchObject({ id: "auth/sign-in", dir: "" });
  });
});

describe("the Runner script field", () => {
  const options = (shell: FakeShell) => (shell.one("ui-combobox", { label: "Runner script" }).props.options as { value: string }[]).map((o) => o.value);

  it("offers the Runner's scripts, says to pick or type, and saves a name it does not offer", async () => {
    const { shell } = await boot();
    await act(shell, header(shell).newScenario);
    const script = shell.one("ui-combobox", { label: "Runner script" });
    expect(script.props).toMatchObject({ hint: "Required. Pick the Runner script that serves the app, or type its name.", maxLength: 60 });
    expect(script.props.options).toEqual([{ value: "dev", icon: "play" }, { value: "preview", icon: "play" }]);
    expect(shell.calls.filter((c) => c.handler === "runnerScripts")).toEqual([{ handler: "runnerScripts", args: {} }]);
    await type(shell, "Name", "Typed script");
    await act(shell, script, "input", { value: "not-written-yet" });
    await act(shell, shell.byText("ui-button", "Save"));
    expect(saves(shell)[0]).toMatchObject({ script: "not-written-yet" });
  });

  it("reads the scripts again each time the form opens", async () => {
    const { shell, backend } = await boot();
    await act(shell, header(shell).newScenario);
    expect(options(shell)).toEqual(["dev", "preview"]);
    await act(shell, shell.byText("ui-button", "Cancel"));
    backend.scriptNames = { names: ["dev", "preview", "e2e"] };
    await act(shell, shell.byText("ui-button", "Edit"));
    expect(options(shell)).toEqual(["dev", "preview", "e2e"]);
    expect(field(shell, "Runner script").props.value).toBe("dev");
  });

  it("offers nothing and says nothing when the Runner is not there or the read fails, and still takes a typed name", async () => {
    const { shell, backend } = await boot({ prepare: (b) => { b.scriptNames = "qa.scripts: not offered"; } });
    await act(shell, header(shell).newScenario);
    expect(options(shell)).toEqual([]);
    expect(shell.toasts()).toEqual([]);
    expect(shell.all("ui-callout")).toEqual([]);
    await type(shell, "Name", "Free");
    await type(shell, "Runner script", "dev");
    await act(shell, shell.byText("ui-button", "Save"));
    expect(saves(shell)[0]).toMatchObject({ script: "dev" });
    backend.scriptNames = { names: "dev" };
    await act(shell, header(shell).newScenario);
    expect(options(shell)).toEqual([]);
  });

  it("keeps the scripts offered when the layout changes", async () => {
    const { shell } = await boot();
    await act(shell, header(shell).newScenario);
    shell.init("shell.tab", { tab: "qa", path: [], query: {} }, "compact");
    await shell.settle();
    expect(options(shell)).toEqual(["dev", "preview"]);
  });
});

describe("New scenario", () => {
  it("saves what the fields hold, then shows the new scenario", async () => {
    const { shell } = await boot();
    await act(shell, header(shell).newScenario);
    expect(shell.one("ui-page-header", { title: "New scenario" })).toBeTruthy();
    expect(shell.all("ui-text-field", { label: "Name" })[0]?.props.value).toBe("");
    await type(shell, "Name", "Brand new");
    await type(shell, "Runner script", "dev");
    await type(shell, "Tags", "a, b");
    await type(shell, "Goal", "Do it");
    await type(shell, "Steps (one per line)", "One\nTwo");
    await type(shell, "Expected result", "Done");
    await act(shell, shell.byText("ui-button", "Save"));
    expect(saves(shell)).toEqual([{ name: "Brand new", script: "dev", tags: ["a", "b"], goal: "Do it", steps: ["One", "Two"], expected: "Done" }]);
    await showRows(shell);
    expect(rowKeys(shell)).toContain("brand-new");
    expect(shell.all("ui-text-field", { label: "Name" })).toEqual([]);
    expect(shell.one("ui-page-header", { title: "Brand new" })).toBeTruthy();
  });

  it("shows the backend's refusal in the form and keeps what was typed", async () => {
    const { shell, backend } = await boot();
    await act(shell, header(shell).newScenario);
    await type(shell, "Name", "Nope");
    await type(shell, "Runner script", "dev");
    backend.refuse = "The script dev does not exist.";
    await act(shell, shell.byText("ui-button", "Save"));
    expect(shell.text()).toContain("Could not save the scenario: The script dev does not exist.");
    expect(shell.toasts()).toEqual([]);
    expect(shell.byText("ui-button", "Save").props.disabled).toBe(false);
    await act(shell, shell.byText("ui-button", "Save"));
    expect(shell.text()).not.toContain("Could not save the scenario");
    expect(saves(shell)).toHaveLength(2);
  });

  it("saves on Enter in a text field, and Cancel closes the form with nothing saved", async () => {
    const { shell } = await boot();
    await act(shell, header(shell).newScenario);
    await type(shell, "Name", "Quick");
    await type(shell, "Runner script", "dev");
    await act(shell, field(shell, "Name"), "submit");
    expect(saves(shell)).toHaveLength(1);
    await act(shell, header(shell).newScenario);
    await act(shell, shell.byText("ui-button", "Cancel"));
    expect(shell.all("ui-text-field", { label: "Name" })).toEqual([]);
    expect(saves(shell)).toHaveLength(1);
  });

  it("keeps what is typed when a language change builds the tab again", async () => {
    const { shell } = await boot();
    await act(shell, header(shell).newScenario);
    await type(shell, "Name", "Typed");
    shell.init("shell.tab", { tab: "qa", path: [], query: {} }, "regular", "fr");
    await shell.settle();
    expect(field(shell, "Name").props.value).toBe("Typed");
  });
});

describe("the required fields", () => {
  const NO_NAME = "Enter a name for the scenario";
  const NO_SCRIPT = "Pick or type the Runner script that starts the app";

  it("says Name and Runner script are required, each with the backend's limit", async () => {
    const { shell } = await boot();
    await act(shell, header(shell).newScenario);
    expect(field(shell, "Name").props).toMatchObject({ hint: "Required. Its file name comes from it.", maxLength: 120 });
    expect(field(shell, "Runner script").props.maxLength).toBe(60);
    expect(String(field(shell, "Runner script").props.hint)).toMatch(/^Required\. /);
  });

  it("sends nothing while one is empty, says so at each field, and stops saying it once the field is typed in", async () => {
    const { shell } = await boot();
    await act(shell, header(shell).newScenario);
    await act(shell, shell.byText("ui-button", "Save"));
    expect([field(shell, "Name").props.error, field(shell, "Runner script").props.error]).toEqual([NO_NAME, NO_SCRIPT]);
    await type(shell, "Name", "   ");
    expect(field(shell, "Name").props.error).toBe(NO_NAME);
    await type(shell, "Name", "Named");
    expect(field(shell, "Name").props.error ?? null).toBeNull();
    await act(shell, field(shell, "Name"), "submit");
    expect(field(shell, "Runner script").props.error).toBe(NO_SCRIPT);
    expect(saves(shell)).toEqual([]);
    expect(shell.text()).not.toContain("Could not save");
    await type(shell, "Runner script", "dev");
    await act(shell, shell.byText("ui-button", "Save"));
    expect(saves(shell)).toHaveLength(1);
  });
});

describe("the form's shape", () => {
  const tags = (shell: FakeShell, node: Node) => node.children.map((id) => shell.nodes.get(id)?.tag);
  /** The form's column: the stack that holds the fields' scroll box. */
  const column = (shell: FakeShell) => {
    const fields = shell.one("ui-scroll", { label: "Fields of the scenario" });
    return shell.all("ui-stack").find((n) => n.children.includes(fields.id))!;
  };
  const body = (shell: FakeShell) => shell.nodes.get("~")!.children[0];

  it("is a column whose fields scroll over its footer, alone in the splitter's region", async () => {
    const { shell } = await boot();
    await act(shell, header(shell).newScenario);
    expect(tags(shell, column(shell))).toEqual(["ui-page-header", "ui-scroll", "ui-divider", "ui-row", "ui-row"]);
    const region = shell.nodes.get(shell.one("ui-splitter").children[1]!)!;
    expect(region).toMatchObject({ tag: "ui-stack", children: [column(shell).id] });
    await act(shell, shell.byText("ui-button", "Cancel"));
    expect(tags(shell, region)).toEqual(["ui-scroll"]);
    expect(shell.one("ui-page-header", { title: "Sign in" })).toBeTruthy();
  });

  it("is the tab's body when alone: with a way back at the compact size, with none before the first scenario", async () => {
    const { shell } = await boot({ size: "compact" });
    await act(shell, header(shell).newScenario);
    expect(body(shell)).toBe(column(shell).id);
    expect(tags(shell, column(shell))[0]).toBe("ui-row");
    await act(shell, shell.byText("ui-button", "Back"));
    expect(shell.all("ui-text-field", { label: "Name" })).toEqual([]);
    expect(shell.all("ui-tree")).toHaveLength(1);
    const { shell: empty } = await boot({ scenarios: [], runs: [], findings: [] });
    await act(empty, empty.byText("ui-button", "New scenario"));
    expect(body(empty)).toBe(column(empty).id);
    expect(tags(empty, column(empty))[0]).toBe("ui-page-header");
    await act(empty, empty.byText("ui-button", "Cancel"));
    expect(empty.one("ui-empty").props.title).toBe("No QA scenario yet");
  });

  it("keeps what was typed and what it says when the layout changes", async () => {
    const { shell, backend } = await boot();
    await act(shell, header(shell).newScenario);
    await type(shell, "Name", "Typed");
    await act(shell, shell.byText("ui-button", "Save"));
    shell.init("shell.tab", { tab: "qa", path: [], query: {} }, "compact");
    await shell.settle();
    expect(field(shell, "Name").props.value).toBe("Typed");
    expect(field(shell, "Runner script").props.error).toBe("Pick or type the Runner script that starts the app");
    await type(shell, "Runner script", "dev");
    backend.refuse = "denied";
    await act(shell, shell.byText("ui-button", "Save"));
    shell.init("shell.tab", { tab: "qa", path: [], query: {} }, "regular");
    await shell.settle();
    expect(shell.text()).toContain("Could not save the scenario: denied");
    expect(field(shell, "Runner script").props.error ?? null).toBeNull();
  });
});

describe("Edit", () => {
  it("fills the fields from the scenario and saves with its id, following a rename", async () => {
    const { shell } = await boot();
    await act(shell, shell.byText("ui-button", "Edit"));
    expect(shell.one("ui-page-header", { title: "Edit scenario" })).toBeTruthy();
    expect(field(shell, "Name").props.value).toBe("Sign in");
    expect(field(shell, "Runner script").props.value).toBe("dev");
    expect(field(shell, "Tags").props.value).toBe("auth, smoke");
    expect(field(shell, "Steps (one per line)").props.value).toBe("Open the app\nEnter the password\nSubmit");
    await type(shell, "Name", "Log in");
    await act(shell, shell.byText("ui-button", "Save"));
    expect(saves(shell)[0]).toMatchObject({ id: "sign-in", name: "Log in", tags: ["auth", "smoke"] });
    await showRows(shell);
    expect(rowKeys(shell)).toContain("log-in");
    expect(rowKeys(shell)).not.toContain("sign-in");
    expect(shell.one("ui-page-header", { title: "Log in" })).toBeTruthy();
  });

  it("accepts a proposed scenario once it is saved", async () => {
    const { shell } = await boot();
    await act(shell, shell.one("ui-tree"), "select", { selected: ["reset-password"], via: "click" });
    const note = "The QA agent proposed this scenario. Edit then Save accepts it.";
    expect(shell.text()).toContain(note);
    expect(shell.text()).not.toContain("Proposed by agent");
    await act(shell, shell.byText("ui-button", "Edit"));
    await act(shell, shell.byText("ui-button", "Save"));
    await showRows(shell);
    expect(shell.text()).not.toContain(note);
  });
});

describe("Delete", () => {
  it("asks first, and deletes only once confirmed", async () => {
    const { shell } = await boot();
    await act(shell, shell.byText("ui-button", "Delete"));
    expect(shell.one("ui-confirm").props).toMatchObject({ open: true, title: "Delete Sign in?", confirmLabel: "Delete scenario", tone: "danger" });
    expect(String(shell.one("ui-confirm").props.text)).toContain(".papote/qa/scenarios/sign-in.md");
    await act(shell, shell.one("ui-confirm"), "close");
    expect(shell.all("ui-confirm")).toEqual([]);
    expect(shell.calls.some((c) => c.handler === "deleteScenario")).toBe(false);
    await act(shell, shell.byText("ui-button", "Delete"));
    await act(shell, shell.one("ui-confirm"), "confirm");
    expect(shell.calls.find((c) => c.handler === "deleteScenario")?.args).toEqual({ id: "sign-in" });
    expect(shell.toasts().at(-1)).toMatchObject({ id: "qa-delete", text: "Deleted Sign in." });
    await showRows(shell);
    expect(rowKeys(shell)).toEqual(["sign-out", "reset-password"]);
    expect(shell.one("ui-page-header", { title: "Sign out" })).toBeTruthy();
  });

  it("tells a refusal in a toast and keeps the scenario", async () => {
    const { shell, backend } = await boot();
    await act(shell, shell.byText("ui-button", "Delete"));
    backend.refuse = "denied";
    await act(shell, shell.one("ui-confirm"), "confirm");
    expect(shell.told("danger")).toEqual(["Could not delete Sign in: denied"]);
    expect(rowKeys(shell)).toContain(signIn.id);
  });
});
