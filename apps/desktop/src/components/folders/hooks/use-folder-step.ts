import { useSyncExternalStore } from "react";
import type { FolderPage, FolderStep } from "../workflow";
import { useFolderWorkflow } from "./use-folder-workflow";

export function useFolderStep(page: FolderPage): FolderStep {
  const workflow = useFolderWorkflow();
  return useSyncExternalStore(workflow.subscribe, () => workflow.step(page));
}
