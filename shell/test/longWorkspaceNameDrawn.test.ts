// @vitest-environment jsdom
// A workspace named with 650 letters and no space, drawn at 1280 and 400 px (ui/Home.tsx, ui/frame/WorkArea.tsx,
// ui/dock/Dock.tsx, ui/frame/Topbar.tsx, ui/workspace/WorkspaceDialogs.tsx). jsdom lays nothing out, so no box is
// measured here: what keeps the layout whole is checked where the fix puts it: the card and its name may shrink
// (`min-inline-0`, `truncate`, the whole name in a `title`), the sentences show the name cut (`cutName`), and the
// buttons of the empty states are drawn. The boxes themselves are for a look in a real browser.

import type { Workspace } from "@bindings/Workspace";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const LONG = "A".repeat(650);
const CUT = `${"A".repeat(39)}…`;

const h = vi.hoisted((): { list: unknown[]; plugins: Record<string, unknown> } => ({ list: [], plugins: {} }));
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  workspaces: new Proxy({}, { get: (_t, key) => (key === "status" ? "ready" : key === "error" ? null : key === "list" ? h.list : undefined) }),
  useConversations: () => () => ({ status: "ready", error: null, errorCode: null, data: { conversations: {} } }),
}));
vi.mock("../src/state/router", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/router")>()),
  route: () => ({ name: "workspace", slug: "long", tab: null, path: [] }),
  navigate: () => undefined,
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: { plugins: h.plugins } }),
}));

const { Home } = await import("../src/ui/Home");
const { WorkArea } = await import("../src/ui/frame/WorkArea");
const { ConversationList } = await import("../src/ui/dock/Dock");
const { WorkspaceSwitcher } = await import("../src/ui/frame/Topbar");
const { DeleteWorkspaceDialog } = await import("../src/ui/workspace/WorkspaceDialogs");
const { setSwitcherOpen } = await import("../src/state/layout");

const workspace = { slug: "long", name: LONG, folder: null, avatar: null, plugins: [] } as unknown as Workspace;

let dispose: (() => void) | undefined;
const widthBefore = window.innerWidth;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof Element.prototype.scrollIntoView !== "function") {
    Element.prototype.scrollIntoView = function scrollIntoView(this: Element) { /* nothing to scroll */ };
  }
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; this.dispatchEvent(new Event("close")); };
});
afterEach(() => {
  setSwitcherOpen(false);
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  h.list = [];
  h.plugins = {};
  window.innerWidth = widthBefore;
});

function mount(view: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => view() as never, host);
  return host;
}
/** The page `width` px wide, as far as jsdom knows it (the media queries and `innerWidth`). */
function at(width: number): void {
  window.innerWidth = width;
  window.dispatchEvent(new Event("resize"));
}

describe.each([1280, 400])("a workspace named with 650 letters, at %i px", (width) => {
  it("Home: the card shrinks to its grid cell and the name is one cut line, whole in its title", () => {
    at(width);
    h.list = [workspace];
    const host = mount(() => createComponent(Home, { full: false }));
    const card = host.querySelector<HTMLElement>('a[data-workspace="long"]');
    expect(card).not.toBeNull();
    // The card may shrink below its content's width, so the grid cell is its widest.
    expect(card?.classList.contains("min-inline-0")).toBe(true);
    const name = card?.querySelector("h3");
    expect(name?.textContent).toBe(LONG);
    expect(name?.classList.contains("truncate")).toBe(true);
    expect(name?.getAttribute("title")).toBe(LONG);
    // Its box may shrink too, or the ellipsis never shows.
    expect(name?.parentElement?.classList.contains("min-inline-0")).toBe(true);
    // The page keeps its width: a column of its own, not a row that grows with its content.
    const page = host.querySelector<HTMLElement>("main#home");
    expect(page?.classList.contains("inline-full")).toBe(true);
    expect(page?.classList.contains("max-inline-[68rem]")).toBe(true);
  });

  it("the work area's empty state says a cut name, and draws Browse plugins and Ask the Assistant", async () => {
    at(width);
    const host = mount(() => createComponent(WorkArea, { slug: "long", name: LONG }));
    await vi.waitFor(() => { expect(host.querySelector('[data-empty="work"]')).not.toBeNull(); });
    const empty = host.querySelector<HTMLElement>('[data-empty="work"]');
    const line = empty?.querySelector("p")?.textContent ?? "";
    expect(line).toContain(CUT);
    expect(line).not.toContain("A".repeat(41));
    expect(line.length).toBeLessThan(200);
    expect(empty?.textContent).not.toContain(LONG);
    const browse = empty?.querySelector<HTMLElement>('[data-action="browse-plugins"]');
    const ask = empty?.querySelector<HTMLElement>('[data-action="ask-assistant"]');
    expect(browse?.textContent).toBe("Browse plugins");
    expect(ask?.textContent).toBe("Ask the Assistant");
    expect(browse?.getAttribute("href")).toContain("long");
  });

  it("the conversation list's empty state says a cut name and draws its new-conversation button", () => {
    at(width);
    const host = mount(() => createComponent(ConversationList, {
      list: { status: "ready", error: null, groups: [{ slug: "long", name: LONG, rows: [] }] },
      frame: "long",
      label: "Conversations",
      workspaceName: LONG,
      onNew: () => undefined,
    }));
    const empty = host.querySelector<HTMLElement>('[data-empty="conversations"]');
    expect(empty).not.toBeNull();
    expect(empty?.querySelector("h1, h2, h3, h4")?.textContent).toBe(`No conversations in ${CUT} yet`);
    expect(empty?.textContent).not.toContain("A".repeat(41));
    expect(empty?.querySelector('[data-action="empty-new-conversation"]')).not.toBeNull();
  });

  it("the conversation list's group label shows the name cut, whole in its title", () => {
    at(width);
    const rows = [{
      id: "c1", workspace: "long", title: "T", tags: [], state: "your-turn", agent: "assistant", provider: "demo", model: "demo",
      effort: null, approvalMode: "ask", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 1, createdAt: 0, updatedAt: 0,
    }];
    const host = mount(() => createComponent(ConversationList, {
      list: { status: "ready", error: null, groups: [{ slug: "long", name: LONG, rows: rows as never }] },
      frame: null,
      label: "Conversations",
      workspaceName: null,
      onNew: () => undefined,
    }));
    const label = host.querySelector<HTMLElement>(`span[title="${LONG}"]`);
    expect(label?.textContent).toBe(CUT);
  });

  it("the switcher's row keeps the name on one line, whole in its title", () => {
    at(width);
    h.list = [workspace];
    const host = mount(() => createComponent(WorkspaceSwitcher, { current: null }));
    host.querySelector<HTMLElement>("#workspace-switcher")?.click();
    const name = document.querySelector<HTMLElement>('#ws-pop [data-workspace="long"] b');
    expect(name?.textContent).toBe(LONG);
    expect(name?.classList.contains("truncate")).toBe(true);
    expect(name?.getAttribute("title")).toBe(LONG);
  });

  it("the switcher's box may shrink at every width, so its button stays in the bar", () => {
    at(width);
    h.list = [workspace];
    const host = mount(() => createComponent(WorkspaceSwitcher, { current: workspace }));
    const box = host.querySelector<HTMLElement>("#workspace-switcher")?.parentElement;
    // Without it the box takes the whole name's width and the button's centre lands off screen.
    expect(box?.classList.contains("min-inline-0")).toBe(true);
    expect(box?.classList.contains("flex-none")).toBe(false);
  });

  it("the switcher's button keeps its icon, four characters and ▾ from regular width, never drawn past its box", () => {
    at(width);
    h.list = [workspace];
    const host = mount(() => createComponent(WorkspaceSwitcher, { current: workspace }));
    const button = host.querySelector<HTMLElement>("#workspace-switcher");
    // A grid whose name column is at least 4ch (6ch from wide width: four characters and the
    // ellipsis at 1280px): its narrowest is what it draws, not 0 (a flex row that may shrink to 0
    // drew its avatar and name over the branch chip at 1024px).
    for (const c of ["regular:inline-grid", "regular:grid-flow-col", "regular:grid-cols-[auto_minmax(min(4ch,var(--name-ch,4ch)),auto)]", "wide:grid-cols-[auto_minmax(min(6ch,var(--name-ch,6ch)),auto)]", "regular:min-inline-auto"]) {
      expect(button?.classList.contains(c), c).toBe(true);
    }
    // The box gives way down to that, from regular width; below it, as before.
    expect(button?.parentElement?.classList.contains("regular:min-inline-auto")).toBe(true);
    // The name is still cut with its ellipsis inside it, never below its floor.
    const name = button?.querySelector("span.truncate");
    expect(name?.textContent).toBe(LONG);
    expect(name?.classList.contains("wide:min-inline-[min(6ch,var(--name-ch,6ch))]")).toBe(true);
    expect(button?.parentElement?.style.getPropertyValue("--name-ch")).toBe("650ch");
  });

  it("the switcher's floor is a short name's own length, so no empty room stands before its ▾", () => {
    at(width);
    const short: Workspace = { ...workspace, slug: "ops", name: "Ops" };
    h.list = [short];
    const host = mount(() => createComponent(WorkspaceSwitcher, { current: short }));
    expect(host.querySelector<HTMLElement>("#workspace-switcher")?.parentElement?.style.getPropertyValue("--name-ch")).toBe("3ch");
  });

  it("the delete dialog's title says the name cut", () => {
    at(width);
    const host = mount(() => createComponent(DeleteWorkspaceDialog, { open: true, workspace, onClose: () => undefined, onDone: () => undefined } as never));
    const title = host.querySelector<HTMLElement>('[data-dialog="delete-workspace"] h2, [data-dialog="delete-workspace"] h1, [data-dialog="delete-workspace"] h3');
    expect(title?.textContent).toContain(CUT);
    expect(title?.textContent).not.toContain("A".repeat(41));
  });
});
