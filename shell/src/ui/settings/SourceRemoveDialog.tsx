// "Remove <source>?": the confirmation before `plugin.sourceRemove` (wiki: Updates and
// distribution › Sources and the remote catalogue). It names the plugins installed from the
// source, which stay installed and keep running but are no longer updated.

import type { SourceView } from "@bindings/SourceView";
import { Show, createSignal } from "solid-js";
import { removeSource } from "../../state/pluginSources";
import { listText } from "../../state/sourceRows";
import { sx, sxCount } from "../../state/sourceStrings";
import { Button, Dialog } from "../lib";

export function SourceRemoveDialog(props: {
  view: SourceView;
  /** The names of the plugins whose installed version came from this source. */
  installedFrom: readonly string[];
  /** A plugin's name from its id, for the line after the removal. */
  nameOf: (id: string) => string;
  onClose: () => void;
}) {
  const [removing, setRemoving] = createSignal(false);
  const remove = async (view: SourceView, nameOf: (id: string) => string, done: () => void) => {
    setRemoving(true);
    await removeSource(view, nameOf);
    setRemoving(false);
    done();
  };
  return (
    <Dialog
      open
      size="small"
      title={sx("rm.title", { name: props.view.name })}
      aria-describedby="src-rm-d"
      data-dialog="source-remove"
      onClose={() => { if (!removing()) props.onClose(); }}
    >
      <div id="src-rm-d" class="flex flex-col gap-2 text-sm">
        <p class="m-0">{sx("rm.lede")}</p>
        <Show when={props.installedFrom.length > 0} fallback={<p class="m-0 text-muted">{sx("rm.none")}</p>}>
          <p class="m-0" data-part="installed-from">
            {sxCount("rm.stay", props.installedFrom.length, { plugins: listText(props.installedFrom) })}
          </p>
        </Show>
      </div>
      <div class="flex items-center gap-2">
        <span class="flex-1" />
        <Button size="large" emphasis="low" disabled={removing()} onPress={() => { props.onClose(); }}>{sx("rm.cancel")}</Button>
        <Button
          size="large"
          tone="danger"
          autofocus
          disabled={removing()}
          aria-busy={removing() ? "true" : undefined}
          data-action="source-remove-confirm"
          onPress={() => void remove(props.view, props.nameOf, props.onClose)}
        >
          {removing() ? sx("rm.removing") : sx("rm.confirm")}
        </Button>
      </div>
    </Dialog>
  );
}
