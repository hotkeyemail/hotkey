import { useQueryClient } from "@tanstack/react-query";
import { useLocation, useNavigate, useRouter } from "@tanstack/react-router";
import { navigateAccountScope, resolveScope, setAccountScope } from "../../lib/account-scope";
import { describeError } from "../../lib/error";
import { useAccounts } from "../../lib/mail";
import { mailboxesQuery } from "../../lib/mailboxes";
import {
  type ActionId,
  accountCommandIds,
  accountNumberOf,
  type CommandId,
} from "../../lib/shortcuts/core";
import type { MailboxRole } from "../../lib/tauri/generated/bindings";
import { useUiPreferences } from "../ui-preferences";

/** The go-to commands that open a mailbox the provider lists, and the role each one means. */
const mailboxRoleForCommand: Partial<
  Record<CommandId, Extract<MailboxRole, "starred" | "sent" | "trash" | "spam">>
> = {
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
  "goReminders",
  "switchAccount",
  "showAllAccounts",
  ...accountCommandIds,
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
  const router = useRouter();
  const pathname = useLocation().pathname;
  const { accounts } = useAccounts();
  const { stored } = useUiPreferences();
  const scope = resolveScope(
    accounts.map((account) => account.id),
    stored.values.lastViewedAccountId,
  );

  function unavailable(id: CommandId): string | undefined {
    // The Inbox is the place with nothing to read yet, so it opens with no account too.
    if (id === "inbox") {
      return undefined;
    }
    if (viewedAccountId === null && accountNumberOf(id) === undefined && id !== "showAllAccounts") {
      return "No account is connected.";
    }
    if ((id === "switchAccount" || id === "showAllAccounts") && accounts.length < 2) {
      return "Only one account is connected.";
    }
    const number = accountNumberOf(id);
    if (number !== undefined && accounts[number - 1] === undefined) {
      return `There is no account ${number}.`;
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
    setAccountScope(queryClient, next.id);
    // Staying in Drafts shows the next account's drafts; anywhere else opens its Inbox.
    if (pathname === "/drafts") {
      await navigate({ to: "/drafts", search: { account: next.id } });
    } else {
      await navigate({ to: "/", search: { account: next.id } });
    }
    return null;
  }

  /** Shows All Accounts, or the account with this number in the person's order. */
  async function showScope(accountId: number | null): Promise<string | null> {
    await navigateAccountScope(queryClient, accountId, router);
    return null;
  }

  async function run(id: CommandId): Promise<string | null> {
    if (id === "showAllAccounts") {
      return showScope(null);
    }
    const number = accountNumberOf(id);
    if (number !== undefined) {
      const account = accounts[number - 1];
      return account ? showScope(account.id) : `There is no account ${number}.`;
    }
    if (id === "inbox") {
      // Without an account in the address the Inbox follows the sidebar's scope.
      await navigate({ to: "/", search: {} });
      return null;
    }
    if (viewedAccountId === null) {
      return "No account is connected.";
    }
    if (id === "goReminders") {
      await navigate({ to: "/", search: { unified: "reminders" } });
      return null;
    }
    if (id === "goDrafts") {
      await navigate({ to: "/drafts", search: { account: viewedAccountId } });
      return null;
    }
    if (id === "switchAccount") {
      return switchToNextAccount(viewedAccountId);
    }
    const role = mailboxRoleForCommand[id];
    if (role === undefined) {
      return null;
    }
    // Under All Accounts a role lists that role from every account.
    if (scope.kind === "all" && accounts.length > 1) {
      await navigate({ to: "/", search: { unified: role } });
      return null;
    }
    return goToRole(viewedAccountId, role);
  }

  return { unavailable, run };
}
