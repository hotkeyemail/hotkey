/** The palette's command list, or a page of one of its workflows. */
export type PaletteEntry<Page> = "commands" | Page;

/**
 * What is open above the mail shell. The palette always shows a page, its last one, and only its
 * first can be the command list.
 */
export type Overlay<Page> =
  | { kind: "palette"; pages: readonly [PaletteEntry<Page>, ...Page[]] }
  | { kind: "accountIcon"; accountId: number }
  | { kind: "shortcutHelp" }
  | { kind: "connectAccount" };

/** The dialog an overlay is drawn in. */
export type OverlayDialog = "palette" | "shortcutHelp" | "connectAccount";

/** The dialog that is open. The icon picker is drawn in the palette, which then counts as open. */
export function dialogOf(overlay: Overlay<unknown> | null): OverlayDialog | null {
  switch (overlay?.kind) {
    case undefined:
      return null;
    case "palette":
    case "accountIcon":
      return "palette";
    case "shortcutHelp":
    case "connectAccount":
      return overlay.kind;
  }
}

/** Owns the one overlay that is open, how to go back and when closing has to wait. */
export type Overlays<Page> = {
  /** The open overlay, or `null` when there is none. */
  snapshot: () => Overlay<Page> | null;
  subscribe: (listener: () => void) => () => void;
  /** Opens an overlay in place of the one that is open. */
  open: (overlay: Overlay<Page>) => void;
  /** Shows a page above those the palette is showing, or on its own when it shows none. */
  addPage: (page: Page) => void;
  /** Returns to the page before, or closes when there is none. */
  back: () => void;
  /** Closes what has done its work, unless something else is showing by now. */
  finish: (done: Page | Overlay<Page>) => void;
  /** Closes whatever is open. */
  close: () => void;
  /**
   * Runs a change whose result the person has to see. Until it settles, only `finish` closes the
   * overlay, and another change is not started.
   */
  holdOpen: (change: () => Promise<void>) => Promise<void>;
};

export function createOverlays<Page extends { kind: string }>(): Overlays<Page> {
  let current: Overlay<Page> | null = null;
  let held = false;
  const listeners = new Set<() => void>();

  function show(next: Overlay<Page> | null): void {
    current = next;
    for (const listener of listeners) {
      listener();
    }
  }

  function replace(next: Overlay<Page> | null): void {
    if (!held) {
      show(next);
    }
  }

  return {
    snapshot: () => current,
    subscribe: (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    open: replace,
    addPage: (page) => {
      if (current?.kind !== "palette") {
        replace({ kind: "palette", pages: [page] });
        return;
      }
      const [first, ...rest] = current.pages;
      replace({ kind: "palette", pages: [first, ...rest, page] });
    },
    back: () => {
      if (current?.kind !== "palette" || current.pages.length === 1) {
        replace(null);
        return;
      }
      const [first, ...rest] = current.pages;
      replace({ kind: "palette", pages: [first, ...rest.slice(0, -1)] });
    },
    finish: (done) => {
      if (current === done || (current?.kind === "palette" && current.pages.at(-1) === done)) {
        show(null);
      }
    },
    close: () => replace(null),
    holdOpen: async (change) => {
      if (held) {
        return;
      }
      held = true;
      try {
        await change();
      } finally {
        held = false;
      }
    },
  };
}
