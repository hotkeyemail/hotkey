import { useQueryClient } from "@tanstack/react-query";
import { useLocation, useNavigate } from "@tanstack/react-router";
import { describeError } from "../../lib/error";
import { useAccounts } from "../../lib/mail";
import { mailboxesQuery } from "../../lib/mailboxes";
import type { ActionId, CommandId } from "../../lib/shortcuts/core";
import type { MailboxRole } from "../../lib/tauri/generated/bindings";

/** The go-to commands that open a mailbox the provider lists, and the role each one means. */
const mailboxRoleForCommand: Partial<Record<CommandId, MailboxRole>> = {
  goStarred: "starred",
  goSent: "sent",
  goTrash: "trash",
  goSpam: "spam",
};

/** The commands this module runs. Each one only changes what the window shows. */
export const navigationCommands: CommandId[] = [
  "inbox",
  "goStarred",
  "goSent",
  "goDrafts",
  "goTrash",
  "goSpam",
  "switchAccount",
];

export function isNavigationCommand(id: ActionId): id is CommandId {
  return navigationCommands.some((command) => command === id);
}

export type MailNavigation = {
  /** Why a navigation command cannot run now, or `undefined` when it can. */
  unavailable: (id: CommandId) => string | undefined;
  /** Runs a navigation command. Resolves with a safe explanation when it could not. */
  run: (id: CommandId) => Promise<string | null>;
};

/**
 * Navigation by keyboard: the Inbox, the mailboxes with a fixed role, Drafts, and the next
 * account. The router owns where the window is, so every command is a navigation, and
 * Rust's mailbox list decides which roles the viewed account has.
 */
export function useMailNavigation(viewedAccountId: number | null): MailNavigation {
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const pathname = useLocation().pathname;
  const { accounts } = useAccounts();

  function unavailable(id: CommandId): string | undefined {
    // The Inbox is the place with nothing to read yet, so it opens with no account too.
    if (id === "inbox") {
      return undefined;
    }
    if (viewedAccountId === null) {
      return "No account is connected.";
    }
    if (id === "switchAccount" && accounts.length < 2) {
      return "Only one account is connected.";
    }
    return undefined;
  }

  async function goToRole(accountId: number, role: MailboxRole): Promise<string | null> {
    try {
      const mailboxes = await queryClient.ensureQueryData(mailboxesQuery(accountId));
      const mailbox = mailboxes.find((candidate) => candidate.role === role);
      if (!mailbox) {
        return "This account has no such mailbox.";
      }
      await navigate({ to: "/", search: { account: accountId, mailbox: mailbox.id } });
      return null;
    } catch (error) {
      return describeError(error);
    }
  }

  async function switchToNextAccount(accountId: number): Promise<string | null> {
    const index = accounts.findIndex((account) => account.id === accountId);
    const next = accounts[(index + 1) % accounts.length];
    if (!next) {
      return "No account is connected.";
    }
    // Staying in Drafts shows the next account's drafts; anywhere else opens its Inbox.
    if (pathname === "/drafts") {
      await navigate({ to: "/drafts", search: { account: next.id } });
    } else {
      await navigate({ to: "/", search: { account: next.id } });
    }
    return null;
  }

  async function run(id: CommandId): Promise<string | null> {
    if (id === "inbox") {
      await navigate({ to: "/", search: { account: viewedAccountId ?? undefined } });
      return null;
    }
    if (viewedAccountId === null) {
      return "No account is connected.";
    }
    if (id === "goDrafts") {
      await navigate({ to: "/drafts", search: { account: viewedAccountId } });
      return null;
    }
    if (id === "switchAccount") {
      return switchToNextAccount(viewedAccountId);
    }
    const role = mailboxRoleForCommand[id];
    return role ? goToRole(viewedAccountId, role) : null;
  }

  return { unavailable, run };
}
