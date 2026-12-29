// The dev build's marker (mockup dev-build-marker, marker 1 "Pill"): a small yellow "DEV" after
// the logo in the top bar. Nothing in a release build. It is a button that opens the dev loop's
// menu: Rebuild and restart (the dev loop's controller and its pre-flight, state/devLoop.ts),
// Reload window, and Show last failed build log (what the failed-rebuild toast's Open log does).
// A dot marks it while a rebuild is needed, and its name then says why (state/devPill.ts): red
// when the rebuild failed and this launch runs the previous build, the accent when an agent asked
// for a restart since this launch began.

import { Show, createMemo, createSignal } from "solid-js";
import { devLoop, launchedAt, openBuildLog, reloadWindow } from "../../state/devLoopStart";
import { dl } from "../../state/devLoopStrings";
import { devMenu, pillLabel, pillMark, rebuildNeed } from "../../state/devPill";
import { flavour } from "../../state/flavour";
import { bell } from "../../state/notifications";
import { Button, Menu, MenuDivider, MenuItem } from "../lib";
import { cx } from "../lib/native";

const PILL =
  "inline-flex flex-none items-center whitespace-nowrap rounded-pill border border-[var(--dev-ink)] bg-[var(--dev)] px-2 py-[0.05rem] text-[0.66rem]/[1.4] font-extrabold tracking-[0.06em] text-[var(--dev-ink)] uppercase";
/**
 * The button around the pill: the library's low-emphasis one with no box of its own, so the pill
 * is all that shows; at compact width it keeps the library's 44px touch target, the pill centred.
 */
const PILL_BUTTON = "flex-none rounded-pill! px-0! py-0! hover:bg-transparent! hover:brightness-95";
/** The dot on the pill's corner while a rebuild is needed, ringed as the gear's update dot is. */
const DOT = "absolute inset-bs-[-4px] end-[-4px] block-[10px] inline-[10px] rounded-[50%] border-2 border-surface";
const DOT_TONE = { failed: "bg-bad-text", requested: "bg-accent" } as const;

export function DevPill() {
  return (
    <Show when={flavour() === "dev"}>
      <DevPillMenu />
    </Show>
  );
}

function DevPillMenu() {
  const [open, setOpen] = createSignal(false);
  const [button, setButton] = createSignal<HTMLButtonElement>();
  const need = createMemo(() => rebuildNeed(devLoop.state, bell.state.entries, launchedAt), undefined, { equals: (a, b) => a.failed === b.failed && a.requested === b.requested });
  const items = createMemo(() => devMenu(devLoop.state, need()));
  const label = () => pillLabel(need());
  return (
    <>
      {/* The menu sets the button's aria-haspopup and aria-expanded. */}
      <Button
        ref={setButton}
        emphasis="low"
        class={PILL_BUTTON}
        aria-label={label()}
        title={label()}
        data-part="dev-pill"
        data-action="dev-menu"
        data-rebuild={pillMark(need()) ?? undefined}
        onPress={() => setOpen(!open())}
      >
        <span class="relative inline-flex">
          <span class={PILL}>DEV</span>
          <Show when={pillMark(need())}>
            {(mark) => <span class={cx(DOT, DOT_TONE[mark()])} aria-hidden="true" data-part="dev-pill-dot" />}
          </Show>
        </span>
      </Button>
      <Menu open={open()} anchor={button()} label={dl("pill.menu")} data-menu="dev-loop" onClose={() => setOpen(false)}>
        <MenuItem
          icon="refresh-cw"
          label={dl("act.restart")}
          detail={items().restart.detail ?? undefined}
          title={items().restart.disabled ? undefined : dl("act.restartTitle")}
          disabled={items().restart.disabled}
          data-action="dev-restart"
          onSelect={() => { devLoop.request(); }}
        />
        <MenuItem icon="rotate-cw" label={dl("pill.reload")} detail={dl("pill.reloadDetail")} data-action="dev-reload" onSelect={reloadWindow} />
        <MenuDivider />
        <MenuItem
          icon="file-text"
          label={dl("pill.log")}
          detail={items().log.detail ?? undefined}
          disabled={items().log.disabled}
          data-action="dev-open-log"
          onSelect={() => { void openBuildLog(); }}
        />
      </Menu>
    </>
  );
}
