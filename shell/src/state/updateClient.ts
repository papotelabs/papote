// Papote's own updates, through the desktop app's Tauri commands (`update_*`) and its
// `update-status` event (wiki: Updates and distribution › Papote updates). One store the views
// read: the status, the settings, what is being done and what failed. Outside the desktop app
// (the browser dev mode) nothing is loaded: `desktop` is false and the card says so.
//
// The Tauri modules are imported only when the app runs inside Tauri, so a browser never loads
// them (as state/external.ts does with the opener).

import type { UpdateSettings } from "@bindings/UpdateSettings";
import type { UpdateStatus } from "@bindings/UpdateStatus";
import { createStore, type SetStoreFunction } from "solid-js/store";
import { isTauri } from "./external";
import { tauriBridge, type TauriBridge } from "./tauriBridge";
import { asUpdateStatus, errorText } from "./updates";

/** What the store needs of Tauri: `invoke` and `listen`, the payload left unchecked. */
export type UpdateBridge = TauriBridge;
export { tauriBridge };

export type UpdateAction = "check" | "download" | "cancel" | "install";

/** The Tauri command each action sends. */
const COMMANDS: Record<UpdateAction, string> = {
  check: "update_check",
  download: "update_download",
  cancel: "update_cancel",
  install: "update_install",
};

/** What the store and the card say outside the desktop app. */
export const NOT_DESKTOP_TEXT = "Updates are handled by the desktop app.";

export interface UpdatesState {
  /** Inside the desktop app; false in a browser, where nothing else is filled. */
  desktop: boolean;
  /** Null until the first answer. */
  status: UpdateStatus | null;
  /** Why the status could not be read. */
  loadError: string | null;
  settings: UpdateSettings | null;
  settingsError: string | null;
  savingSettings: boolean;
  /** The command under way, so its button waits. */
  command: UpdateAction | null;
  /** Why the last command was refused. */
  actionError: string | null;
  /** "Install when they finish" was chosen: the install waits for the running turns. */
  installWhenClear: boolean;
  /** The toast's Update now was pressed before the download ended: once ready, it waits to install. */
  installAfterDownload: boolean;
  /** The version the person said Later to: the gear's dot stays off for it until the next start. */
  laterVersion: string | null;
}

export class UpdatesController {
  readonly state: UpdatesState;
  private readonly set: SetStoreFunction<UpdatesState>;
  private bridge: UpdateBridge | null = null;
  private unlisten: (() => void) | null = null;
  private stopped = false;
  private starting: Promise<void> | null = null;
  /** Counts the commands sent, so a command released early (a hung check) cannot end a newer one. */
  private commandsSent = 0;

  constructor(private readonly loadBridge: (() => Promise<UpdateBridge>) | null) {
    const [state, set] = createStore<UpdatesState>({
      desktop: loadBridge !== null,
      status: null,
      loadError: null,
      settings: null,
      settingsError: null,
      savingSettings: false,
      command: null,
      actionError: null,
      installWhenClear: false,
      installAfterDownload: false,
      laterVersion: null,
    });
    this.state = state;
    this.set = set;
  }

  /** Listens to the app's events, then reads the status and settings. Nothing outside Tauri. Once only. */
  start(): Promise<void> {
    this.starting ??= this.begin();
    return this.starting;
  }

  /**
   * Starts, or reads the status and settings again when started already: Updates turned back on
   * in Settings › Experimental, after the app refused every command while it was off.
   */
  async refresh(): Promise<void> {
    if (this.starting === null) return this.start();
    const starting = this.starting;
    await starting;
    if (this.bridge !== null) {
      await Promise.all([this.loadStatus(), this.loadSettings()]);
      return;
    }
    if (this.loadBridge === null || this.stopped) return;
    // The bridge failed to load (`loadError` says why): try it again, once for overlapping calls.
    if (this.starting === starting) this.starting = this.begin();
    return this.starting;
  }

  private async begin(): Promise<void> {
    if (this.loadBridge === null) return;
    try {
      const bridge = await this.loadBridge();
      // Listening first, so no change between the read and the listen is lost.
      const unlisten = await bridge.listen("update-status", (payload) => {
        const status = asUpdateStatus(payload);
        if (status === null) return;
        const before = this.state.status?.state.kind;
        if (!this.setStatus(status)) return;
        // A check the app has finished (or dropped, for a new channel) while its command has not
        // answered: the app has left `checking`, so the card is usable again. The command's late
        // answer, if any, carries a lower seq and is dropped.
        if (this.state.command === "check" && before === "checking" && status.state.kind !== "checking") {
          this.set("command", null);
        }
      });
      // Kept only once listening, so a failed `listen` is tried again by `refresh`.
      this.bridge = bridge;
      if (this.stopped) unlisten();
      else this.unlisten = unlisten;
    } catch (err: unknown) {
      this.set("loadError", errorText(err));
      return;
    }
    await Promise.all([this.loadStatus(), this.loadSettings()]);
  }

  /** Stops listening (tests; the app listens as long as the page lives). */
  stop(): void {
    this.stopped = true;
    this.unlisten?.();
    this.unlisten = null;
  }

  private async loadStatus(): Promise<void> {
    try {
      const status = asUpdateStatus(await this.call<unknown>("update_status"));
      if (status === null) {
        // A newer app's state, or a malformed answer: said, never drawn (the card cannot draw it).
        if (this.state.status === null) this.set("loadError", "Papote's update status could not be read.");
        return;
      }
      this.setStatus(status);
      this.set("loadError", null);
    } catch (err: unknown) {
      this.set("loadError", errorText(err));
    }
  }

  private async loadSettings(): Promise<void> {
    try {
      this.set({ settings: await this.call<UpdateSettings>("update_settings_get"), settingsError: null });
    } catch (err: unknown) {
      this.set("settingsError", errorText(err));
    }
  }

  private call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
    if (this.bridge === null) return Promise.reject(new Error(NOT_DESKTOP_TEXT));
    return this.bridge.invoke<T>(command, args);
  }

  /**
   * A status, from a command's answer or an event, kept only when its `seq` is higher than the
   * one held. The app numbers every status under its lock but sends the events after it, on
   * another channel than the answers: a fast download's `ready` may come before
   * `update_download`'s `downloading`, a progress event sent before Cancel after it. The lower
   * one is the older and is dropped; an equal one is the same status (a command answers what it
   * emitted). Says whether it was kept.
   */
  private setStatus(status: UpdateStatus): boolean {
    const held = this.state.status;
    if (held !== null && status.seq <= held.seq) return false;
    this.set("status", status);
    // The wait is for this ready update only: a new check, a failure or a cancel ends it.
    if (status.state.kind !== "ready" && this.state.installWhenClear) this.set("installWhenClear", false);
    // Update now: the download it started is in, so the install waits for the running turns.
    if (this.state.installAfterDownload) {
      const kind = status.state.kind;
      if (kind === "ready") this.set({ installAfterDownload: false, installWhenClear: true });
      else if (kind !== "available" && kind !== "downloading") this.set("installAfterDownload", false);
    }
    return true;
  }

  private async run(action: UpdateAction): Promise<void> {
    if (this.state.command !== null) return;
    const sent = ++this.commandsSent;
    this.set({ command: action, actionError: null });
    // Still this command's turn: a hung check released by an event is no longer, and its late
    // refusal or end must not touch the command sent after it.
    const current = () => this.commandsSent === sent && this.state.command === action;
    try {
      const status = asUpdateStatus(await this.call<unknown>(COMMANDS[action]));
      if (status !== null) this.setStatus(status);
    } catch (err: unknown) {
      if (current()) this.set("actionError", errorText(err));
    } finally {
      if (current()) this.set("command", null);
    }
  }

  check(): Promise<void> {
    return this.run("check");
  }

  download(): Promise<void> {
    return this.run("download");
  }

  cancel(): Promise<void> {
    this.set("installAfterDownload", false);
    return this.run("cancel");
  }

  /**
   * Installs and restarts. On Windows the app exits, so this resolves only when the install could
   * not start; the status then says why.
   */
  async install(): Promise<void> {
    // Another command under way: this one is not sent, so the wait (if any) goes on.
    if (this.state.command !== null) return;
    this.set("installWhenClear", false);
    await this.run("install");
  }

  /** "Install when they finish": the install waits until no turn runs (state/preflightWatch.ts). */
  installWhenClear(): void {
    if (this.state.status?.state.kind !== "ready") return;
    this.set({ installWhenClear: true, actionError: null });
  }

  /** Ends the wait; the update stays ready. */
  cancelInstallWhenClear(): void {
    this.set({ installWhenClear: false, installAfterDownload: false });
  }

  /**
   * The toast's Update now: downloads the update if it is not in yet, then installs it once no
   * turn is working (as "Install when they finish"), so a running conversation is never cut.
   */
  async updateNow(): Promise<void> {
    const kind = this.state.status?.state.kind;
    if (kind === "ready") {
      this.installWhenClear();
      return;
    }
    if (kind === "downloading") {
      this.set({ installAfterDownload: true, actionError: null });
      return;
    }
    if (kind !== "available") return;
    this.set("installAfterDownload", true);
    await this.download();
    // Refused, or another command was under way: nothing is downloading, so nothing waits.
    if (this.state.status?.state.kind === "available") this.set("installAfterDownload", false);
  }

  /** Later: no dot on the gear for this version until the next start. */
  later(version: string): void {
    this.set("laterVersion", version);
  }

  /** Saves the settings; the store keeps what the app saved, or the old values with the refusal. */
  async saveSettings(settings: UpdateSettings): Promise<void> {
    const before = this.state.settings;
    this.set({ settings, savingSettings: true, settingsError: null });
    try {
      this.set("settings", await this.call<UpdateSettings>("update_settings_set", { settings }));
    } catch (err: unknown) {
      this.set({ settings: before, settingsError: errorText(err) });
    } finally {
      this.set("savingSettings", false);
    }
  }
}

/** The shell's one controller: inside Tauri it talks to the app, in a browser it stays empty. */
export const updates = new UpdatesController(isTauri() ? tauriBridge : null);
