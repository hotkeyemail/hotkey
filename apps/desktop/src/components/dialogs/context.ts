import { createContext } from "react";
import type { Overlays } from "../../lib/overlays";
import type { PalettePage } from "./palette-page";

export type AppOverlays = Overlays<PalettePage>;

export const OverlaysContext = createContext<AppOverlays | null>(null);
