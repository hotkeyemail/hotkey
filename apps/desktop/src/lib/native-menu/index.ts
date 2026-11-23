import { Menu } from "@tauri-apps/api/menu";

/**
 * A native context menu, drawn by the operating system. Rust owns the window, so the menu is built
 * through Tauri's menu API and each item's action runs here when it is chosen.
 */
export type NativeMenuItem =
  | { kind: "item"; text: string; action: () => void; enabled?: boolean }
  | { kind: "separator" };

/**
 * Shows the menu and resolves once it is dismissed. A menu that cannot be shown is a failure the
 * caller may ignore: every action it offers is also reachable another way.
 */
export async function popUpMenu(items: readonly NativeMenuItem[]): Promise<void> {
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
    await menu.popup();
  } finally {
    await menu.close();
  }
}
