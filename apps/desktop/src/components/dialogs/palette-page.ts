import type { FolderPage } from "../folders/workflow";

export type PalettePage =
  | FolderPage
  | {
      kind: "remind";
      onRemind: (at: Date) => Promise<boolean>;
      onClear: (() => Promise<boolean>) | undefined;
    };
