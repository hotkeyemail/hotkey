import type { FolderChoice, FolderCreation } from "../../lib/folder-actions";
import type { FolderNode } from "../../lib/folders";
import type { FolderAction } from "../../lib/shortcuts";
import type { Account } from "../../lib/tauri/generated/bindings";

export type FolderDestination = { account: Account; node: FolderNode };
type MoveRequest = {
  accountId: number;
  isCurrent: () => boolean;
  onMove: (folder: FolderChoice) => Promise<boolean>;
  onCreate: (name: string) => Promise<FolderCreation>;
};
export type FolderPalettePage =
  | { kind: "folderAccount"; accounts: Account[]; preferredAccountId: number | null }
  | { kind: "folderTarget"; action: FolderAction; destinations: FolderDestination[] }
  | { kind: "folderName"; account: Account; parent: string | null }
  | ({ kind: "folderRename" } & FolderDestination)
  | ({ kind: "folderDelete" } & FolderDestination)
  | { kind: "folderMove"; request: MoveRequest }
  | {
      kind: "folderCreateAndMove";
      request: MoveRequest;
      onCreated: (folder: FolderChoice) => void;
    };

export type PalettePage =
  | FolderPalettePage
  | {
      kind: "remind";
      onRemind: (at: Date) => Promise<boolean>;
      onClear: (() => Promise<boolean>) | undefined;
    };
