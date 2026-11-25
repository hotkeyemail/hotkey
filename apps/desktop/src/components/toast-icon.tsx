import {
  ArchiveIcon,
  CheckIcon,
  FolderIcon,
  type IconProps,
  InboxIcon,
  InfoIcon,
  KeyboardIcon,
  MailIcon,
  RefreshCwIcon,
  SpamIcon,
  StarIcon,
  TrashIcon,
} from "@hotkey/ui/icons";
import type { ComponentType, ReactNode } from "react";
import type { ToastIconName } from "../lib/toasts";

const icons: Record<ToastIconName, ComponentType<IconProps>> = {
  archive: ArchiveIcon,
  trash: TrashIcon,
  spam: SpamIcon,
  inbox: InboxIcon,
  read: CheckIcon,
  unread: MailIcon,
  star: StarIcon,
  folder: FolderIcon,
  info: InfoIcon,
  keyboard: KeyboardIcon,
  reload: RefreshCwIcon,
};

export function toastIcon(name: ToastIconName | undefined): ReactNode {
  if (!name) {
    return null;
  }
  const Icon = icons[name];
  return <Icon aria-hidden aria-label={undefined} />;
}
