import { ChooseAccountStep, ChooseFolderStep } from "./choice-step";
import { DeleteFolderStep } from "./delete-step";
import { CreateAndMoveStep, MoveStep } from "./move-steps";
import { FolderNameStep } from "./name-step";
import type { FolderPage } from "./workflow";

export function FolderWorkflowPage({ page }: { page: FolderPage }) {
  switch (page.kind) {
    case "folderAccount":
      return <ChooseAccountStep page={page} />;
    case "folderTarget":
      return <ChooseFolderStep page={page} />;
    case "folderName":
    case "folderRename":
      return <FolderNameStep page={page} />;
    case "folderDelete":
      return <DeleteFolderStep page={page} />;
    case "folderMove":
      return <MoveStep page={page} />;
    case "folderCreateAndMove":
      return <CreateAndMoveStep page={page} />;
  }
}
