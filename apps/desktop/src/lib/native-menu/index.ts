import { LogicalPosition } from "@tauri-apps/api/dpi";
import { Menu } from "@tauri-apps/api/menu";

/**
 * A native context menu, drawn by the operating system. Rust owns the window, so the menu is built
 * through Tauri's menu API and each item's action runs here when it is chosen.
 */
export type NativeMenuItem =
  | { kind: "item"; text: string; action: () => void; enabled?: boolean }
  | { kind: "separator" };

let previousMenu: Menu | undefined;
let popupInProgress = false;

export async function popUpMenu(
  items: readonly NativeMenuItem[],
  anchor?: HTMLElement,
): Promise<void> {
  if (popupInProgress) {
    return;
  }
  const bounds = anchor?.getBoundingClientRect();
  const position = bounds && new LogicalPosition(bounds.left, bounds.bottom);
  popupInProgress = true;
  try {
    const replacedMenu = previousMenu;
    previousMenu = undefined;
    await replacedMenu?.close().catch(() => undefined);
    previousMenu = await Menu.new({
      items: items.map((item) =>
        item.kind === "separator"
          ? { item: "Separator" as const }
          : {
              text: item.text,
              enabled: item.enabled ?? true,
              action: item.action,
            },
      ),
    });
    await previousMenu.popup(position);
  } finally {
    popupInProgress = false;
  }
}

export function isContextMenuKey(event: Pick<KeyboardEvent, "key" | "shiftKey">): boolean {
  return event.key === "ContextMenu" || (event.shiftKey && event.key === "F10");
}
