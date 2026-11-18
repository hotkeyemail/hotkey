import {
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
    description: "Small adjustments. A better everyday.",
  },
  {
    id: "accounts",
    name: "Accounts",
    icon: UserRound,
    description: "One place for every part of your day.",
  },
  {
    id: "appearance",
    name: "Appearance",
    icon: Palette,
    description: "A familiar space, in your own light.",
  },
  {
    id: "shortcuts",
    name: "Shortcuts",
    icon: Keyboard,
    description: "Your hands can stay right where they are.",
  },
  {
    id: "privacy",
    name: "Privacy & security",
    icon: ShieldCheck,
    description: "Your inbox should belong to you.",
  },
  {
    id: "labs",
    name: "Labs",
    icon: TestTube,
    description: "Experimental stuff. A place to try what’s next.",
  },
  {
    id: "about",
    name: "About Hotkey",
    icon: Info,
    description: "The email client for what’s next.",
  },
] as const;
