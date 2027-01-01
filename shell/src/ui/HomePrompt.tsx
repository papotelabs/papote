// Home's prompt (wiki: App shell and workspace, The prompt; mockup: home.html `.prompt`): the
// text, the "In" chip (No workspace, or a workspace) opening its picker, the agent chip (what it
// starts on, as in the New-conversation form), and Ask. Ask creates the conversation with the
// chip's choice, sends the text and opens it in Home's panel at `/?c=<id>`.

import { Show, createMemo, createSignal } from "solid-js";
import { messageOf, startConversation, workspaces } from "../state/client";
import { ASSISTANT } from "../state/pame";
import { keptRead, keptSignal } from "../state/kept";
import { homeHref, navigate } from "../state/router";
import { createStartChoice } from "../state/startChoice";
import { AgentChip } from "./dock/AgentChip";
import { DemoStrip, UnusableStrip } from "./dock/ProviderNotes";
import { AgentAvatar, WorkspaceAvatar } from "./brand/Avatar";
import { avatarOfWorkspace } from "../state/workspaceAvatars";
import { Button, Chip, type FullChoice, Listbox, Popover, TextArea } from "./lib";
import { cx } from "./lib/native";
import { POP_LABEL } from "./dock/look";
import { WS_ICO_NONE } from "./look";
import { WandButton } from "./plugins/WandButton";
import { InvestigateError } from "./InvestigateButton";

/** The place `start` has no facts of its own: `{workspace}` and `{plugin}` only. */
const NO_FACTS: Readonly<Record<string, unknown>> = {};

/**
 * The prompt's box, which draws the frame its text area leaves out; on a phone (its page
 * compact) tighter, with 16 px text that does not zoom the page.
 */
const PROMPT = cx(
  "relative flex inline-[min(44rem,100%)] flex-col gap-2 rounded-lg border border-border-strong bg-surface pbs-3 pe-3 pbe-2 ps-4 text-start shadow-card",
  "focus-within:border-accent focus-within:shadow-[0_0_0_3px_var(--focus-ring)] @max-regular:p-3",
  "[&_.ui-text-area]:min-block-0 [&_.ui-text-area]:resize-none [&_.ui-text-area]:rounded-none [&_.ui-text-area]:border-0 [&_.ui-text-area]:bg-transparent",
  "[&_.ui-text-area]:p-0 [&_.ui-text-area]:text-[1.05rem] [&_.ui-text-area]:outline-none",
  "@max-regular:[&_.ui-text-area]:min-inline-0 @max-regular:[&_.ui-text-area]:text-[16px]",
);

/** The picker's value for "No workspace": a slug is never empty. */
const NONE = "";

// The In chip's choice "stays" (the spec), on this machine: NONE is "No workspace"; a kept slug
// whose workspace is gone shows No workspace (`chosen` below).
const [inKept, setInKept] = keptSignal("frame.home.in", NONE, keptRead.text(200));
const inChoice = () => (inKept() === NONE ? null : inKept());
const setInChoice = (slug: string | null) => { setInKept(slug ?? NONE); };
/** The text typed and not asked yet: a draft, removed when asked. */
const [promptDraft, setPromptDraft] = keptSignal("frame.home.prompt", "", keptRead.text(100_000), { draft: true });

/** A workspace's mark, or No workspace's, before its name. */
function WorkspaceMark(props: { slug: string | null }) {
  return (
    <Show when={props.slug} fallback={<span class={WS_ICO_NONE} aria-hidden="true" />}>
      {(slug) => <WorkspaceAvatar slug={slug()} avatar={avatarOfWorkspace(slug())} size={20} />}
    </Show>
  );
}

export function HomePrompt() {
  const text = promptDraft;
  const setText = setPromptDraft;
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [menu, setMenu] = createSignal(false);
  const [chip, setChip] = createSignal<HTMLElement>();
  /** The chosen workspace, if it still exists; null is "No workspace". */
  const chosen = createMemo(() => {
    const slug = inChoice();
    return slug === null ? null : workspaces.list.find((w) => w.slug === slug) ?? null;
  });
  const pame = createStartChoice(() => chosen()?.slug ?? null, "home-prompt");
  const places = createMemo((): FullChoice[] => [
    { value: NONE, label: "No workspace", detail: "only the Assistant" },
    ...workspaces.list.map((w) => ({ value: w.slug, label: w.name, detail: "with its plugins" })),
  ]);

  const ask = async () => {
    const message = text().trim();
    if (message === "" || busy()) return;
    setBusy(true);
    setError(null);
    try {
      const id = await startConversation(chosen()?.slug ?? null, message, pame.patch());
      setText("");
      navigate(homeHref(id));
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <form class={PROMPT} id="home-prompt" onSubmit={(e) => { e.preventDefault(); void ask(); }}>
      <Show when={pame.value()}>{(v) => <DemoStrip provider={v().provider} id="home-demo" />}</Show>
      <Show when={pame.value()}>{(v) => <UnusableStrip provider={v().provider} id="home-unusable" />}</Show>
      <TextArea
        aria-label="Ask or change anything"
        placeholder="Ask or change anything…"
        id="home-prompt-text"
        rows={2}
        grow={0.4}
        value={text()}
        onInput={(value) => { setText(value); }}
        onKeyDown={(e) => {
          // Enter asks, as the composer sends (Ctrl+Enter too); Shift+Enter is a new line.
          if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
            e.preventDefault();
            void ask();
          }
        }}
      />
      <div class="flex flex-wrap items-center gap-2">
        <Chip
          ref={setChip}
          caret
          id="home-in"
          aria-controls="in-pop"
          title="Where the conversation lives"
          data-in={chosen()?.slug ?? "none"}
          onPress={() => setMenu(!menu())}
        >
          <WorkspaceMark slug={chosen()?.slug ?? null} />
          <Show when={chosen()} fallback="No workspace">{(w) => <>In {w().name}</>}</Show>
        </Chip>
        <Show
          when={pame.value()}
          fallback={<Chip><AgentAvatar name={ASSISTANT} size={16} />Assistant</Chip>}
        >
          {(v) => <AgentChip value={v()} workspace={chosen()?.slug ?? null} panelId="pame-home" onChoose={pame.choose} />}
        </Show>
        <WandButton workspace={chosen()?.slug ?? null} place="start" context={NO_FACTS} owner={null} />
        <span class="flex-1" />
        <span class="text-xs text-muted">answers in the panel</span>
        <Button
          size="large"
          tone="primary"
          type="submit"
          data-action="ask"
          class="@max-regular:flex-[1_1_100%] @max-regular:justify-center"
          disabled={busy() || text().trim() === ""}
        >
          {busy() ? "Asking…" : "Ask ↵"}
        </Button>
      </div>
      <Popover open={menu()} anchor={chip()} placement="bottom-start" label="Where the conversation lives" id="in-pop" onClose={() => setMenu(false)}>
        <span class={POP_LABEL} id="in-pop-label">In</span>
        <Listbox
          aria-labelledby="in-pop-label"
          data-picker="in"
          value={chosen()?.slug ?? NONE}
          options={places()}
          lead={(o) => <WorkspaceMark slug={o.value === NONE ? null : o.value} />}
          onChange={(slug) => {
            setInChoice(slug === NONE ? null : slug);
            setMenu(false);
          }}
        />
      </Popover>
      <Show when={error()}>{(m) => <><p class="text-xs text-bad-text" role="alert" data-error="ask">{m()}</p><InvestigateError surface="workspace" area="Home prompt: send" message={m()} /></>}</Show>
    </form>
  );
}
