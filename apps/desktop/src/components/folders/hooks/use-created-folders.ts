import { useSyncExternalStore } from "react";
import type { FolderChoice } from "../../../lib/folder-actions";
import type { ConversationMove } from "../workflow";
import { useFolderWorkflow } from "./use-folder-workflow";

export function useCreatedFolders(request: ConversationMove): readonly FolderChoice[] {
  const workflow = useFolderWorkflow();
  return useSyncExternalStore(workflow.subscribe, () => workflow.createdFolders(request));
}
