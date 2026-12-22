import { createContext } from "react";
import type { FolderWorkflow } from "./workflow";

export const FolderWorkflowContext = createContext<FolderWorkflow | null>(null);
