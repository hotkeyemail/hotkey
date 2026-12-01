import { monitors } from "../checker/monitors.config";
import { type Declarations, validateDeclarations } from "./reports";

export const declarations: Declarations = validateDeclarations(
  { reports: [], maintenance: [] },
  monitors,
);
