import { LogicalPosition } from "@tauri-apps/api/dpi";
import { Menu } from "@tauri-apps/api/menu";

/**
 * A native context menu, drawn by the operating system. Rust owns the window, so the menu is built
 * through Tauri's menu API and each item's action runs here when it is chosen.
 */
export type NativeMenuItem =
  | { kind: "item"; text: string; action: () => void; enabled?: boolean }
  | { kind: "separator" };

/** Where to open the menu, in window coordinates. Without it the menu opens at the pointer. */
export type MenuAnchor = { x: number; y: number };

/**
 * Shows the menu and resolves once it is dismissed. A menu that cannot be shown is a failure the
 * caller may ignore: every action it offers is also reachable another way.
 */
export async function popUpMenu(
  items: readonly NativeMenuItem[],
  anchor?: MenuAnchor,
): Promise<void> {
  const menu = await Menu.new({
    items: items.map((item, index) =>
      item.kind === "separator"
        ? { item: "Separator" as const }
        : {
            id: `item-${index}`,
            text: item.text,
            enabled: item.enabled ?? true,
            action: item.action,
          },
    ),
  });
  try {
    await menu.popup(anchor ? new LogicalPosition(anchor.x, anchor.y) : undefined);
  } finally {
    await menu.close();
  }
}

/** The anchor just below an element's bottom-left corner, for a menu opened from a button. */
export function anchorBelow(element: Element): MenuAnchor {
  const box = element.getBoundingClientRect();
  return { x: box.left, y: box.bottom };
}
