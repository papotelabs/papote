// "Install from folder or zip…" (wiki: Installing from a folder or a zip, "The flow"; mockup
// settings-marketplace's head button): picks a plugin folder or a `.zip`, asks how to use a
// folder (FolderChoiceDialog), then reads it (`plugin.installPlan`, state/pluginInstall.ts) and
// opens the install view, which shows the plan or why it was refused.
//
// In the desktop app the system file dialog picks, through Tauri's dialog plugin. One system
// dialog cannot take a folder or a file at once (Windows asks for one or the other), so the
// button opens a menu of two: Folder… and Zip…. In a browser there is no system dialog: Papote's
// own file dialog (ui-file-dialog) browses the server's machine, which is where the server reads
// the path, and takes a folder or a `.zip` in one.

import { Show, createSignal } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { isTauri } from "../../state/external";
import { serverIsRemote } from "../../state/remoteServer";
import { developFolderAndTell } from "../../state/folderDevelop";
import { shellBrowser } from "../../state/fs";
import { installPickRule, type Picked } from "../../state/installStrings";
import { prepareInstall } from "../../state/pluginInstall";
import { installHref, navigate } from "../../state/router";
import { Button, FileDialog, Menu, MenuItem } from "../lib";
import { FolderChoiceDialog } from "./FolderChoiceDialog";
import { ins } from "./installStrings";

/** Opens the system dialog for a folder or a zip; the path, or null when cancelled. */
async function systemPick(kind: Picked): Promise<string | null> {
  const { open } = await import("@tauri-apps/plugin-dialog");
  const chosen = await open(
    kind === "folder"
      ? { directory: true, multiple: false, title: ins("pick.folderTitle") }
      : { directory: false, multiple: false, title: ins("pick.zipTitle"), filters: [{ name: ins("pick.zipFilter"), extensions: ["zip"] }] },
  );
  return typeof chosen === "string" ? chosen : null;
}

export function InstallPicker(props: {
  workspace: string;
  /** The button's words; "Install from folder or zip…" when absent. */
  label?: string;
  tone?: "primary";
  size?: "large";
}) {
  // The system dialog returns a path on this computer: right only when the server reads this
  // computer's disk. With a remote server the server-side file dialog browses its machine instead.
  const native = () => isTauri() && !serverIsRemote();
  const [menuOpen, setMenuOpen] = createSignal(false);
  const [browsing, setBrowsing] = createSignal(false);
  const [folder, setFolder] = createSignal<string | null>(null);
  const [failed, setFailed] = createSignal<string | null>(null);
  const [button, setButton] = createSignal<HTMLButtonElement>();

  const install = (path: string, picked: Picked) => {
    setFolder(null);
    void prepareInstall(path, picked);
    navigate(installHref(props.workspace));
  };
  const picked = (path: string, kind: Picked) => {
    if (kind === "zip") install(path, "zip");
    else setFolder(path);
  };
  const pickSystem = async (kind: Picked) => {
    setFailed(null);
    try {
      const path = await systemPick(kind);
      if (path !== null) picked(path, kind);
    } catch (error: unknown) {
      setFailed(ins("pick.failed", { message: error instanceof Error ? error.message : String(error) }));
    }
  };

  return (
    <>
      <Button
        ref={setButton}
        size={props.size}
        tone={props.tone}
        icon="folder"
        aria-haspopup={native() ? "menu" : "dialog"}
        aria-expanded={native() ? menuOpen() : undefined}
        data-action="install-from-file"
        onPress={() => (native() ? setMenuOpen(!menuOpen()) : setBrowsing(true))}
      >
        {props.label ?? ins("pick.button")}
      </Button>
      <Show when={native()}>
        <Menu open={menuOpen()} anchor={button()} label={ins("pick.menu")} onClose={() => setMenuOpen(false)}>
          <MenuItem label={ins("pick.folder")} icon="folder" data-action="install-pick-folder" onSelect={() => void pickSystem("folder")} />
          <MenuItem label={ins("pick.zip")} icon="package" data-action="install-pick-zip" onSelect={() => void pickSystem("zip")} />
        </Menu>
      </Show>
      <Show when={!native() && browsing()}>
        <FileDialog
          open
          title={ins("pick.dialogTitle")}
          mode="any"
          browser={shellBrowser()}
          confirm={ins("pick.choose")}
          accept={installPickRule}
          notFound={ins("pick.notFound")}
          data-node="install-from-file"
          onChoose={(path, kind) => {
            setBrowsing(false);
            picked(path, kind === "folder" ? "folder" : "zip");
          }}
          onClose={() => setBrowsing(false)}
        />
      </Show>
      <Show when={failed()}>{(m) => <><p class="m-0 text-xs text-bad-text" role="alert">{m()}</p><InvestigateError surface="install" area="Install from a file" message={m()} /></>}</Show>
      <Show when={folder()}>
        {(path) => (
          <FolderChoiceDialog
            path={path()}
            onCopy={() => { install(path(), "folder"); }}
            onDevelop={() => { setFolder(null); void developFolderAndTell(path()); }}
            onClose={() => { setFolder(null); }}
          />
        )}
      </Show>
    </>
  );
}
