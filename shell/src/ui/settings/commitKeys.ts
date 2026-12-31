// The keys of a typed setting that saves at once (state/fieldSaves.ts): leaving the field or Enter
// commits what was typed (Enter does not submit the form around it); Escape puts back the value in
// use, and is the field's own only then, so a panel or dialog around keeps its Escape otherwise.

export interface CommitKeys {
  onBlur: () => void;
  onKeyDown: (e: KeyboardEvent) => void;
}

export function commitKeys(commit: () => void, revert: () => boolean): CommitKeys {
  return {
    onBlur: commit,
    onKeyDown: (e) => {
      if (e.isComposing || e.defaultPrevented) return;
      if (e.key === "Enter") {
        e.preventDefault();
        commit();
      } else if (e.key === "Escape" && revert()) {
        e.preventDefault();
        e.stopPropagation();
      }
    },
  };
}
