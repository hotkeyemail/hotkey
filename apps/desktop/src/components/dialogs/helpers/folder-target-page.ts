import type { FolderAction } from "../../../lib/shortcuts";
import type { FolderDestination, FolderPalettePage } from "../../preferences/context";

export const folderActionTitles: Record<FolderAction, string> = {
  createSubfolder: "New subfolder",
  renameFolder: "Rename folder",
  deleteFolder: "Delete folder",
};

export function folderTargetPage(
  action: FolderAction,
  { account, node }: FolderDestination,
): FolderPalettePage {
  switch (action) {
    case "createSubfolder":
      return { kind: "folderName", account, parent: node.path };
    case "renameFolder":
      return { kind: "folderRename", account, node };
    case "deleteFolder":
      return { kind: "folderDelete", account, node };
  }
}
