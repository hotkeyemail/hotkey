import {
  BoltIcon,
  BookIcon,
  BriefcaseIcon,
  BuildingIcon,
  CameraIcon,
  CarIcon,
  CodeIcon,
  CoffeeIcon,
  GameIcon,
  GiftIcon,
  GlobeIcon,
  GoogleIcon,
  GraduationIcon,
  HeartIcon,
  HomeIcon,
  type IconProps,
  LeafIcon,
  MailIcon,
  MusicIcon,
  PlaneIcon,
  RocketIcon,
  ShieldIcon,
  ShoppingIcon,
  StarIcon,
  UserRoundIcon,
  UsersIcon,
  WalletIcon,
} from "@hotkey/ui/icons";
import type { ComponentType } from "react";
import { accountColorValue } from "../../lib/account-profile";
import type { AccountAppearance, AccountIcon } from "../../lib/tauri/generated/bindings";

// Exhaustive so a new icon must be drawn. `provider` is resolved from the account's provider.
const icons: Record<Exclude<AccountIcon, "provider">, ComponentType<IconProps>> = {
  briefcase: BriefcaseIcon,
  home: HomeIcon,
  heart: HeartIcon,
  star: StarIcon,
  user: UserRoundIcon,
  users: UsersIcon,
  building: BuildingIcon,
  graduation: GraduationIcon,
  shopping: ShoppingIcon,
  code: CodeIcon,
  game: GameIcon,
  music: MusicIcon,
  camera: CameraIcon,
  plane: PlaneIcon,
  car: CarIcon,
  book: BookIcon,
  coffee: CoffeeIcon,
  rocket: RocketIcon,
  shield: ShieldIcon,
  globe: GlobeIcon,
  wallet: WalletIcon,
  gift: GiftIcon,
  leaf: LeafIcon,
  bolt: BoltIcon,
};

/** The provider's own mark: Google's for Gmail, a generic envelope for anything else. */
function providerIcon(providerLabel: string): ComponentType<IconProps> {
  return providerLabel === "Gmail" ? GoogleIcon : MailIcon;
}

type AccountMarkProps = {
  appearance: AccountAppearance;
  /** The provider's name, used when the account shows its provider's logo. */
  providerLabel: string;
  size?: number;
  className?: string;
};

/** An account's icon in its color. Decorative: the account's name is always written beside it. */
export function AccountMark({ appearance, providerLabel, size = 15, className }: AccountMarkProps) {
  const Icon =
    appearance.icon === "provider" ? providerIcon(providerLabel) : icons[appearance.icon];
  return (
    <span
      className={className ? `account-mark ${className}` : "account-mark"}
      style={{ color: accountColorValue(appearance.color), width: size, height: size }}
      aria-hidden="true"
    >
      <Icon size={size} className="size-full" />
    </span>
  );
}

/** A small dot in the account's color, for rows that need to say whose they are. */
export function AccountDot({ appearance }: { appearance: AccountAppearance }) {
  return (
    <span
      className="account-dot"
      style={{ background: accountColorValue(appearance.color) }}
      aria-hidden="true"
    />
  );
}
