// First import: wraps the console before the rest of the shell loads (api/windowConsole.ts).
import { windowConsole } from "./api/windowConsoleBoot";
// Second: keeps the browser's own socket and DOM functions, and takes the app's launch seam off
// `window`, before any plugin code can run in the window (api/guard.ts).
import "./api/guard";
import { watchShiftAtBoot } from "./state/safeMode";
import { createEffect, createMemo, createRoot, on } from "solid-js";
import { render } from "solid-js/web";
import { bootTransport } from "./api/boot";
import { failureReason } from "./state/boot";
import { createBoot } from "./state/bootController";
import { startOwnBackground } from "./state/backgroundOwn";
import { connection, startClient } from "./state/client";
import { startDevLoop } from "./state/devLoopStart";
import { loadFlavour } from "./state/flavour";
import { startExperimental, updatesOn } from "./state/experimental";
import { startNotifications } from "./state/notifications";
import { listenForPushClicks, startPush } from "./state/pushLive";
import { startPanelMotion } from "./state/motion";
import { startTheme } from "./state/theme";
import { startWebLinks } from "./state/webLinks";
import { updates } from "./state/updateClient";
import { startUpdateToasts } from "./state/updateToast";
import { newsReady, openUpdateAll, pluginNews, securityText, withdrawnText } from "./state/pluginUpdateNews";
import { startPluginUpdates } from "./state/pluginUpdates";
import { App } from "./ui/App";
import { BootPanel } from "./ui/boot/BootPanel";
import { setSpelling, startContextMenus } from "./ui/lib/contextMenuListener";
import { createSpelling } from "./ui/lib/spelling";
import { isTauri } from "./state/external";
import { isBrowserMode, pageMaySignIn } from "./api/launch";
import { takeHashKey } from "./api/hashKey";
import { loadSession } from "./api/session";
import { takeEndedNote, takeNotReachedNote } from "./state/browserAuth";
import { signInNotice } from "./state/signIn";
import { SignIn, SignInRefused } from "./ui/SignIn";
import { tauriBridge } from "./state/tauriBridge";
// base.css, theme.css and boot.css are linked by index.html, for the boot screen's first paint.
// Tailwind, then the keys pass's two stylesheets (Keyboard shortcuts and the palette, not migrated
// yet): unlayered, so they still win over a utility.
import "./styles/tailwind.css";
import "./styles/keys-kept.css";
import "./styles/keys.css";

// Shift pressed (or held) while the boot screen shows starts Papote in safe mode (state/safeMode.ts).
const stopShiftWatch = watchShiftAtBoot();
const root = document.getElementById("root");
if (!root) throw new Error("index.html has no #root");
// The WebView's own right-click menu never shows, from the boot screen on (ui/lib/contextMenu.ts).
startContextMenus();
// In the desktop app, the spelling suggestions of a field's word join its menu (ui/lib/spelling.ts).
if (isTauri()) {
  setSpelling(createSpelling({ invoke: async (command, args) => (await tauriBridge()).invoke(command, args) }));
}
// The saved theme (theme-boot.js drew it already), and the OS's for System, live.
startTheme();
// Whether panels animate as they collapse and open (Settings › Appearance).
startPanelMotion();
// In a browser tab of a remote Papote: a click on a pushed notification is heard from now on, and
// held until the bell takes it (the sign-in screen, the boot). Nothing elsewhere.
listenForPushClicks();

/** The shell proper: connects to the server (asking the app for its port and token) and draws. */
function startShell(host: HTMLElement) {
  // Safe mode is settled now: Shift from here on is a key like any other.
  stopShiftWatch();
  // The bell, toasts, sounds and desktop notifications: listening before the connection opens.
  startNotifications();
  // Notifications on this device (Web Push), in a browser tab of a remote Papote only.
  startPush();
  // The window's console errors go to the server once the connection is ready (and again after a reconnect).
  windowConsole.attach({
    isOpen: () => connection.isReady(),
    send: (params) => connection.request("windowConsole.report", params),
    onOpen: (handler) => connection.onReady(handler),
  });
  // The background tray's own entries (the app's update downloading), declared again on each connection.
  startOwnBackground();
  startClient();
  // Web links the person clicks open in the Browser tab when the workspace on screen has it (state/webLinks.ts).
  startWebLinks();
  // Settings › Experimental's flags, before the stores they gate.
  startExperimental();
  // Papote's own updates: the app's status and events, inside the desktop app only, and only while
  // Updates is on (Settings › Experimental): no `update_*` command is sent while it is off.
  createRoot(() => {
    createEffect(on(updatesOn, (enabled) => { if (enabled) void updates.refresh(); }));
  });
  // The installed plugins' updates, from boot: the Marketplace's strip and the Settings list's count.
  startPluginUpdates();
  // Their news as a toast, once per version per run (the gear keeps its dot); the plugins' too.
  const news = createRoot(() => createMemo(pluginNews));
  startUpdateToasts({
    digest: () => news().digest,
    security: () => news().security,
    securityText,
    withdrawn: () => news().withdrawn,
    withdrawnText,
    ready: newsReady,
    openUpdateAll,
  });
  // The dev loop (debug builds started by Papote's dev script): whether Rebuild and restart works,
  // and the failed rebuild's toast, once per launch. Nothing is asked in a browser.
  startDevLoop();
  // Dev or release, for the top bar's DEV pill.
  void loadFlavour();
  render(() => <App />, host);
}

// A phone that scanned a pairing QR arrives with `#key=<hex>`: taken out of the address now,
// before anything else runs, and used below for the sign-in only (never stored, never logged).
const arrived = { key: takeHashKey() };
// The boot screen (index.html's #boot) stays until Papote is ready: the app's port and token are
// asked for only then. Where nothing reports a start-up, the shell starts at once.
const screen = document.getElementById("boot");
const live = document.getElementById("boot-live");
const transport = bootTransport();
if (isBrowserMode() && loadSession() === null) {
  // A browser tab with no live session: the access key first (api/session.ts); the shell, and so
  // the connection, starts only once it is signed in.
  screen?.remove();
  const ended = takeEndedNote();
  const notice = signInNotice(ended, takeNotReachedNote());
  if (pageMaySignIn(location)) {
    // Handed over once: the variable holds nothing after this line.
    const autoKey = arrived.key ?? undefined;
    arrived.key = null;
    const disposeSignIn = render(() => <SignIn {...(notice === undefined ? {} : { notice })} {...(autoKey === undefined ? {} : { autoKey })} onDone={() => { disposeSignIn(); root.replaceChildren(); startShell(root); }} />, root);
  } else {
    // http: to a host that is not this machine: no form, so the key is never typed for the network to carry in clear.
    render(() => <SignInRefused />, root);
  }
} else if (!transport || !screen || !live) {
  screen?.remove();
  startShell(root);
} else {
  live.textContent = "";
  createRoot((dispose) => {
    let disposePanel = () => {};
    const handOver = () => {
      // After this tick: the controller may call it while it is still being made.
      queueMicrotask(() => {
        disposePanel();
        dispose();
        screen.remove();
        startShell(root);
      });
    };
    const boot = createBoot(transport, handOver);
    // The screen's name says what it shows.
    createEffect(() => {
      screen.setAttribute("aria-label", failureReason(boot.status()) ? "Papote couldn't start" : "Papote is starting");
    });
    disposePanel = render(() => <BootPanel boot={boot} />, live);
  });
}
// A key no sign-in took (a live session, a page that may not sign in) is forgotten here.
arrived.key = null;
