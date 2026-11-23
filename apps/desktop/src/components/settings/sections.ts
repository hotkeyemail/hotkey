import {
  ArchiveIcon as Archive,
  InfoIcon as Info,
  KeyboardIcon as Keyboard,
  PaletteIcon as Palette,
  SettingsIcon as Settings2,
  ShieldCheckIcon as ShieldCheck,
  TestTubeIcon as TestTube,
  UserRoundIcon as UserRound,
} from "@hotkey/ui/icons";

export type Section =
  | "general"
  | "accounts"
  | "mailChanges"
  | "appearance"
  | "shortcuts"
  | "privacy"
  | "labs"
  | "about";
export const sections = [
  {
    id: "general",
    name: "General",
    icon: Settings2,
    description: "Startup, notifications, sending and sync.",
  },
  {
    id: "accounts",
    name: "Accounts",
    icon: UserRound,
    description: "Connected mail accounts.",
  },
  {
    id: "mailChanges",
    name: "Mail changes",
    icon: Archive,
    description: "What Hotkey has sent to your providers: undo, retry or discard.",
  },
  {
    id: "appearance",
    name: "Appearance",
    icon: Palette,
    description: "Theme, density and motion.",
  },
  {
    id: "shortcuts",
    name: "Shortcuts",
    icon: Keyboard,
    description: "Keyboard shortcuts and presets.",
  },
  {
    id: "privacy",
    name: "Privacy & security",
    icon: ShieldCheck,
    description: "What stays on this device and what leaves it.",
  },
  {
    id: "labs",
    name: "Developer",
    icon: TestTube,
    description: "Diagnostics for development builds.",
  },
  {
    id: "about",
    name: "About Hotkey",
    icon: Info,
    description: "Version and build information.",
  },
] as const;

/** Sections that exist only in debug builds. */
export const debugOnlySections: readonly Section[] = ["labs"];
