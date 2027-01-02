// What the server pushes (patches, plugin events, notices, bell entries, streams) and who listens:
// the part of `Connection` (api/connection.ts) that has no socket in it.

import type { ExperimentalFlags } from "@bindings/ExperimentalFlags";
import type { GeneralSettingsView } from "@bindings/GeneralSettingsView";
import type { LinkChangedParams } from "@bindings/LinkChangedParams";
import type { NoticeParams } from "@bindings/NoticeParams";
import type { NotificationParams } from "@bindings/NotificationParams";
import type { NotificationsDismissedParams } from "@bindings/NotificationsDismissedParams";
import type { NotificationsReadParams } from "@bindings/NotificationsReadParams";
import type { NotificationsSettledParams } from "@bindings/NotificationsSettledParams";
import type { PatchNotice } from "@bindings/PatchNotice";
import type { PluginEventParams } from "@bindings/PluginEventParams";
import type { PluginInstalledChangedParams } from "@bindings/PluginInstalledChangedParams";
import type { PluginReloadedParams } from "@bindings/PluginReloadedParams";
import type { ProvidersView } from "@bindings/ProvidersView";
import type { ScreencastFrameParams } from "@bindings/ScreencastFrameParams";
import type { ScreencastLiveParams } from "@bindings/ScreencastLiveParams";
import type { TurnEndedParams } from "@bindings/TurnEndedParams";
import type { Incoming } from "./incomingWire";
import type { PtyNote } from "./ptyWire";

/** What the server pushes, as opposed to the answer to a request (or a progress report of one). */
export type Pushed = Exclude<Incoming, { kind: "response" | "error" | "call-progress" }>;

/** The handlers of each pushed notification kind, and the `onX` methods that add one. */
export class PushedEvents {
  /** The handlers of each pushed notification kind; `receive` calls those of the message's kind. */
  protected readonly listeners: { [K in Pushed["kind"]]: Set<(message: Extract<Pushed, { kind: K }>) => void> } = {
    patch: new Set(),
    "plugin-event": new Set(),
    notice: new Set(),
    "link-changed": new Set(),
    "plugin-reloaded": new Set(),
    "plugin-installed-changed": new Set(),
    "plugin-sources-changed": new Set(),
    "plugin-updates-changed": new Set(),
    "experimental-changed": new Set(),
    "general-changed": new Set(),
    "providers-changed": new Set(),
    "turn-ended": new Set(),
    notification: new Set(),
    "notifications-read": new Set(),
    "notifications-dismissed": new Set(),
    "notifications-settled": new Set(),
    "screencast-frame": new Set(),
    "screencast-live": new Set(),
    pty: new Set(),
  };

  /** `reportError` gets what a handler throws. */
  constructor(private readonly reportError: (error: unknown) => void) {}

  /** Runs each handler with `arg`; one that throws goes to `reportError`, and the others still run. */
  protected each<T>(handlers: Iterable<(arg: T) => void>, arg: T): void {
    for (const handler of handlers) {
      try {
        handler(arg);
      } catch (error) {
        this.reportError(error);
      }
    }
  }

  private listen<K extends Pushed["kind"]>(kind: K, handler: (message: Extract<Pushed, { kind: K }>) => void): () => void {
    const handlers: Set<(message: Extract<Pushed, { kind: K }>) => void> = this.listeners[kind];
    handlers.add(handler);
    return () => handlers.delete(handler);
  }

  onPatch(handler: (notice: PatchNotice) => void): () => void {
    return this.listen("patch", (message) => {
      handler(message.notice);
    });
  }

  /**
   * A plugin backend told its views something (`plugin.event`). An event, not state: it has no
   * `seq`, and one sent while the socket was down is not replayed.
   */
  onPluginEvent(handler: (event: PluginEventParams) => void): () => void {
    return this.listen("plugin-event", (message) => {
      handler(message.event);
    });
  }

  /**
   * Something for the person in a watched workspace (`notice`), shown once as a toast: not a
   * patch, no `seq`, and one sent while the socket was down is not replayed.
   */
  onNotice(handler: (notice: NoticeParams) => void): () => void {
    return this.listen("notice", (message) => {
      handler(message.notice);
    });
  }

  /** A scheme owner's resolved links to forget (`link.changed`): no `seq`, not replayed. */
  onLinkChanged(handler: (change: LinkChangedParams) => void): () => void {
    return this.listen("link-changed", (message) => {
      handler(message.change);
    });
  }

  /**
   * A plugin was read again and restarted (`plugin.reloaded`), sent to every connection: no
   * `seq`, not replayed. Its open views load again.
   */
  onPluginReloaded(handler: (reloaded: PluginReloadedParams) => void): () => void {
    return this.listen("plugin-reloaded", (message) => {
      handler(message.reloaded);
    });
  }

  /**
   * An installed plugin was installed, undone or removed (`plugin.installedChanged`), from this
   * window or another: no `seq`, not replayed. The plugins snapshots are read again.
   */
  onPluginInstalledChanged(handler: (changed: PluginInstalledChangedParams) => void): () => void {
    return this.listen("plugin-installed-changed", (message) => {
      handler(message.changed);
    });
  }

  /** The plugin sources or their update settings changed (`plugin.sourcesChanged`): read `plugin.sources` again. */
  onPluginSourcesChanged(handler: () => void): () => void {
    return this.listen("plugin-sources-changed", () => {
      handler();
    });
  }

  /** The plugin update offers changed (`plugin.updatesChanged`): read `plugin.updates` again. */
  onPluginUpdatesChanged(handler: (count: number) => void): () => void {
    return this.listen("plugin-updates-changed", (message) => {
      handler(message.count);
    });
  }

  /** A flag of Settings › Experimental changed (`experimental.changed`): every flag, as stored now. */
  onExperimentalChanged(handler: (flags: ExperimentalFlags) => void): () => void {
    return this.listen("experimental-changed", (message) => {
      handler(message.flags);
    });
  }

  /** Settings › General changed (`general.changed`): the view as stored now. */
  onGeneralChanged(handler: (view: GeneralSettingsView) => void): () => void {
    return this.listen("general-changed", (message) => {
      handler(message.view);
    });
  }

  /**
   * The provider list changed (`providers.changed`), in this window or another: the whole view
   * after the change, in the order applied. No `seq`, not replayed: each reconnection lists again.
   */
  onProvidersChanged(handler: (view: ProvidersView) => void): () => void {
    return this.listen("providers-changed", (message) => {
      handler(message.view);
    });
  }

  /**
   * A bell entry (`notification`), sent to every connection after `hello`: not a patch, no
   * `seq`; one sent while the socket was down is found again with `notifications.list`.
   */
  onNotification(handler: (notification: NotificationParams) => void): () => void {
    return this.listen("notification", (message) => {
      handler(message.notification);
    });
  }

  /** Bell entries that became read, in this window or another (`notifications.read`). */
  onNotificationsRead(handler: (read: NotificationsReadParams) => void): () => void {
    return this.listen("notifications-read", (message) => {
      handler(message.read);
    });
  }

  /** Bell entries removed, in this window or another (`notifications.dismissed`). */
  onNotificationsDismissed(handler: (dismissed: NotificationsDismissedParams) => void): () => void {
    return this.listen("notifications-dismissed", (message) => {
      handler(message.dismissed);
    });
  }

  /** Needs-you entries whose card settled, answered in any window or stopped (`notifications.settled`). */
  onNotificationsSettled(handler: (settled: NotificationsSettledParams) => void): () => void {
    return this.listen("notifications-settled", (message) => {
      handler(message.settled);
    });
  }

  /** A frame of one of this connection's streams (`screencast.frame`): no `seq`, not replayed. */
  onScreencastFrame(handler: (frame: ScreencastFrameParams) => void): () => void {
    return this.listen("screencast-frame", (message) => { handler(message.frame); });
  }

  /** A terminal stream's message (`pty.data`, `.replayed`, `.state`, `.detached`): this connection's only. */
  onPty(handler: (note: PtyNote) => void): () => void {
    return this.listen("pty", (message) => { handler(message.note); });
  }

  /** A stream's page opened or closed (`screencast.live`). */
  onScreencastLive(handler: (live: ScreencastLiveParams) => void): () => void {
    return this.listen("screencast-live", (message) => { handler(message.live); });
  }

  /** A turn of a conversation in a watched workspace ended (`turn.ended`), for its plugins' views: no `seq`, not replayed. */
  onTurnEnded(handler: (ended: TurnEndedParams) => void): () => void {
    return this.listen("turn-ended", (message) => { handler(message.ended); });
  }
}
