import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { useOverlays } from "../dialogs/hooks/use-overlays";
import { FolderWorkflowContext } from "./context";
import { createFolderWorkflow } from "./workflow";

export function FolderWorkflowProvider({ children }: { children: ReactNode }) {
  const overlays = useOverlays();
  const queryClient = useQueryClient();
  const [workflow] = useState(() => createFolderWorkflow({ queryClient, overlays }));
  return (
    <FolderWorkflowContext.Provider value={workflow}>{children}</FolderWorkflowContext.Provider>
  );
}
