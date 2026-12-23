import { useContext } from "react";
import { FolderWorkflowContext } from "../context";
import type { FolderWorkflow } from "../workflow";

export function useFolderWorkflow(): FolderWorkflow {
  const workflow = useContext(FolderWorkflowContext);
  if (!workflow) {
    throw new Error("Folder workflow context is missing");
  }
  return workflow;
}
