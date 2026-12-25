import { beforeEach, describe, expect, mock, test } from "bun:test";
import { ToastProvider } from "@hotkey/ui";
import { QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, RouterContextProvider, RouterProvider } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";

/** The account the sidebar is filtered to; `null` is All Accounts. */
let selectedAccount: number | null = null;
let secondAccountRemoved = false;
let mailUnavailable = false;
/** Whether Rust refuses to store which account the sidebar lists. */
let choiceRefused = false;
/** Every page or search asked of Rust, by what it covers. */
let listReads: unknown[] = [];
/** While set, Rust does not answer for a list. */
let listGate: Promise<void> | null = null;

const account = (id: number) => ({
  id,
  label: `account-${id}@example.com`,
  providerLabel: "Synthetic",
  canReadInbox: true,
  appearance: { name: `Account ${id}`, color: "blue", icon: "home" },
});
const mailbox = (id: number, name: string, role: string | null) => ({
  id,
  name,
  role,
  kind: { kind: "label" },
  color: null,
});

type FixtureArguments = { accountId?: number | null; request?: { scope: unknown } };

async function answer(command: string, args: FixtureArguments = {}): Promise<unknown> {
  switch (command) {
    case "accounts":
      return secondAccountRemoved ? [account(1)] : [account(1), account(2)];
    case "load_preferences":
      return {
        values: { theme: "system", animations: true, lastViewedAccountId: selectedAccount },
        limits: {},
      };
    case "set_last_viewed_account":
      if (choiceRefused) {
        throw { kind: "storageUnavailable" };
      }
      selectedAccount = args.accountId ?? null;
      return null;
    case "app_info":
      return { version: "0.0.0", debugBuild: false };
    case "load_shortcuts":
      return {
        config: {
          version: 1,
          preset: "superhuman",
          singleKeys: true,
          overrides: { superhuman: {}, gmail: {}, outlook: {} },
        },
        file: { problem: null, ignoredKeys: [] },
      };
    case "mailboxes":
      return [mailbox(10, "INBOX", "inbox"), mailbox(11, "Sent", "sent")];
    case "needs_attention":
      return [{ accountId: 2, failedOperations: 1, failedMessages: 0, uncertainMessages: 0 }];
    case "check_for_updates":
      return null;
    case "list_drafts":
      return [];
    case "conversation_page":
    case "search_mail":
      listReads.push(args.request?.scope);
      await listGate;
      if (mailUnavailable) {
        throw { kind: "sourceUnavailable" };
      }
      return command === "search_mail"
        ? { conversations: [], coverage: "complete", accountCoverage: [], older: null }
        : { conversations: [], total: 0, coverage: "complete", older: null, newer: null };
    default:
      throw { kind: "unavailable" };
  }
}

const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({ ...tauriCore, invoke: answer }));

// Static rendering asks each store for a server snapshot. The app never renders on a server, so
// its stores give none, and the current one stands in.
const react = { ...(await import("react")) };
mock.module("react", () => ({
  ...react,
  useSyncExternalStore: (
    subscribe: (changed: () => void) => () => void,
    read: () => unknown,
    serverRead = read,
  ) => react.useSyncExternalStore(subscribe, read, serverRead),
}));

const { createAppRouter } = await import("./router");
const { createQueryClient } = await import("../lib/query");
const { completeOnboarding } = await import("../lib/onboarding");
const { navigateAccountScope } = await import("../lib/account-scope");
const { accountsQuery } = await import("../lib/mail");
const { attentionQuery } = await import("../lib/attention");
const { toastManager } = await import("../lib/toasts");
const { UiPreferencesProvider } = await import("../components/preferences/provider");
const { OverlaysProvider } = await import("../components/dialogs/provider");
const { FolderWorkflowProvider } = await import("../components/folders/provider");
const { ComposerProvider } = await import("../components/composer/provider");
const { ShortcutsProvider } = await import("../components/shortcuts/provider");
const { useShortcuts } = await import("../components/shortcuts/hooks/use-shortcuts");
const { NameConnectedAccount } = await import("../components/dialogs/connect-account");

type CommandId = Parameters<ReturnType<typeof useShortcuts>["execute"]>[0];

beforeEach(() => {
  completeOnboarding();
  selectedAccount = null;
  secondAccountRemoved = false;
  mailUnavailable = false;
  choiceRefused = false;
  listReads = [];
  listGate = null;
});

/** Hands out the way to run a command, as the shortcut handler and the palette get it. */
function CommandReader({ read }: { read: (execute: (id: CommandId) => void) => void }) {
  read(useShortcuts().execute);
  return null;
}

/** Hands out what Continue does once a newly connected account is named. */
function NamingReader({ read }: { read: (finish: () => void) => void }) {
  read(NameConnectedAccount({ account: account(2) }).props.onClose);
  return null;
}

const textOf = (html: string | undefined) => html?.replace(/<[^>]*>/g, "").trim();

/** The app at an address, as a person sees and drives it. */
async function openApp(path: string) {
  const queryClient = createQueryClient();
  const router = createAppRouter(
    createMemoryHistory({ initialEntries: [path] }),
    queryClient,
    "http://localhost",
  );
  await router.load();

  function render(content: ReactNode): string {
    const { window } = globalThis;
    const { startTransition } = router;
    Object.assign(globalThis, { window: { innerWidth: 1400 } });
    try {
      return renderToStaticMarkup(
        <QueryClientProvider client={queryClient}>
          <ToastProvider toastManager={toastManager}>{content}</ToastProvider>
        </QueryClientProvider>,
      );
    } finally {
      Object.assign(globalThis, { window });
      // A rendered router waits for its screen to report each navigation, which markup never does.
      router.startTransition = startTransition;
    }
  }

  /** Waits for a command to have opened the screen at `pathname`, and the section of Settings. */
  async function arriveAt(pathname: string, section?: string) {
    const place = () => {
      const { status, matches, location } = router.state;
      const shown = status === "idle" ? matches.at(-1)?.pathname : undefined;
      return { pathname: shown, section: section && location.search.section };
    };
    const arrived = () => place().pathname === pathname && place().section === section;
    for (let turn = 0; turn < 100 && !arrived(); turn++) {
      await new Promise((resolve) => setTimeout(resolve, 0));
    }
    expect(place()).toEqual({ pathname, section });
  }

  /** The app's markup. A screen that failed to render shows the route's loading state. */
  function renderApp(): string {
    const html = render(<RouterProvider router={router} />);
    expect(html).not.toContain("Opening your view.");
    return html;
  }

  const app = {
    queryClient,
    router,
    arriveAt,
    address: () => router.state.location.href,
    /** What is on screen: the list, its account, and what the sidebar marks. */
    screen() {
      const html = renderApp();
      return {
        title: textOf(html.match(/<h1 class="mailbox-title">.*?<\/h1>/)?.[0]),
        account: textOf(html.match(/<p class="sr-only">.*?<\/p>/)?.[0]),
        unavailable: html.includes("Mailbox unavailable"),
        loading: html.includes("<p>Loading…</p>"),
        sidebarLists: html.match(/Show mail from: ([^"]*)"[^>]*account-selector/)?.[1],
        marked: textOf(html.match(/data-active=""[^>]*href=.*?<span>(.*?)<\/span>/)?.[1]),
      };
    },
    /** Follows a link on screen by its accessible name or text. */
    async follow(name: string) {
      const link = renderApp()
        .match(/<a [^>]*>.*?<\/a>/g)
        ?.find((item) => item.includes(`aria-label="${name}`) || textOf(item) === name);
      const href = link?.match(/href="([^"]*)"/)?.[1]?.replaceAll("&amp;", "&");
      expect(href, `a link called ${name}`).toBeDefined();
      await router.navigate({ href });
    },
    /** Runs a command as its shortcut and its palette row do. */
    run(id: CommandId) {
      let execute: ((id: CommandId) => void) | undefined;
      render(
        <RouterContextProvider router={router}>
          <UiPreferencesProvider>
            <OverlaysProvider>
              <FolderWorkflowProvider>
                <ComposerProvider>
                  <ShortcutsProvider>
                    <CommandReader
                      read={(current) => {
                        execute = current;
                      }}
                    />
                  </ShortcutsProvider>
                </ComposerProvider>
              </FolderWorkflowProvider>
            </OverlaysProvider>
          </UiPreferencesProvider>
        </RouterContextProvider>,
      );
      execute?.(id);
    },
    /** Names the newly connected second account and continues. */
    finishConnecting() {
      let finish: (() => void) | undefined;
      render(
        <RouterContextProvider router={router}>
          <OverlaysProvider>
            <NamingReader
              read={(current) => {
                finish = current;
              }}
            />
          </OverlaysProvider>
        </RouterContextProvider>,
      );
      finish?.();
    },
    /** Makes the next navigation fail, as WebKit does when an address changes too often. */
    failNextNavigation() {
      const { push } = router.history;
      router.history.push = () => {
        router.history.push = push;
        throw new Error("The address could not be changed.");
      };
    },
    /** Waits until Rust has answered and the navigations that follow have ended. */
    async settle() {
      for (let turn = 0; turn < 20 || router.state.status !== "idle"; turn++) {
        expect(turn).toBeLessThan(200);
        await new Promise((resolve) => setTimeout(resolve, 0));
      }
    },
    async chooseScope(accountId: number | null) {
      await navigateAccountScope(queryClient, accountId, router);
    },
  };
  return app;
}
type App = Awaited<ReturnType<typeof openApp>>;

const command = (id: CommandId) => async (app: App) => {
  app.run(id);
  await app.arriveAt("/settings");
};
const waysIn: [string, (app: App) => Promise<void>][] = [
  ["the settings command", command("settings")],
  ["the check for updates command", command("checkForUpdates")],
  ["the sidebar button", (app) => app.follow("Settings")],
  ["the sidebar's account status", (app) => app.follow("2 accounts connected")],
  [
    "the notice about failed changes",
    async (app) => {
      await app.queryClient.ensureQueryData(attentionQuery);
      await app.follow("1 item needs attention");
    },
  ],
];

async function leaveSettings(app: App) {
  app.run("exitSettings");
  await app.arriveAt("/");
}

describe("leaving Settings", () => {
  for (const [way, enter] of waysIn) {
    test(`returns to All inboxes after ${way}`, async () => {
      const app = await openApp("/");
      const before = app.screen();
      expect(before).toMatchObject({ title: "All inboxes", marked: "Inbox" });

      await enter(app);
      expect(app.router.state.location.pathname).toBe("/settings");
      expect(app.router.state.location.search.account).toBeUndefined();
      await leaveSettings(app);

      expect(app.address()).toBe("/");
      expect(app.screen()).toEqual(before);
    });

    test(`returns to the Inbox the sidebar lists after ${way} in Drafts or the Outbox`, async () => {
      for (const path of ["/drafts?account=2", "/outbox?account=2"]) {
        const app = await openApp(path);
        await enter(app);
        expect(app.router.state.location.search.account).toBe(2);
        await leaveSettings(app);
        expect(app.screen()).toMatchObject({ title: "All inboxes", sidebarLists: "All Accounts" });
      }
    });
  }

  for (const path of [
    "/?account=2",
    "/?account=2&mailbox=11",
    "/?account=2&folder=Clients",
    "/?category=social",
    "/?unified=sent",
    "/?unified=reminders",
    "/?unread=true",
    "/?account=2&q=invoice&unread=true",
    "/?q=invoice",
  ]) {
    test(`returns to ${path}`, async () => {
      for (const [, enter] of waysIn) {
        const app = await openApp(path);
        const before = [app.address(), app.screen()];
        await enter(app);
        await leaveSettings(app);
        expect([app.address(), app.screen()]).toEqual(before);
      }
    });
  }

  test("returns to the list after moving around in Settings and opening it again there", async () => {
    const app = await openApp("/?unified=sent");
    app.run("settings");
    await app.arriveAt("/settings");
    // The Viewed account choice and the section list both change this address in place.
    await app.router.navigate({
      to: "/settings",
      search: (previous) => ({ ...previous, account: 2, section: "accounts" }),
    });
    await app.follow("2 accounts connected");
    app.run("checkForUpdates");
    await app.arriveAt("/settings", "general");
    expect(app.router.state.location.search.account).toBe(2);

    await leaveSettings(app);
    expect(app.address()).toBe("/?unified=sent");
  });

  test("ignores a list to return to that is not one", async () => {
    for (const returnTo of ["7", '{"account":-1,"mailbox":"x","unified":"nope","q":" "}']) {
      const app = await openApp(`/settings?returnTo=${encodeURIComponent(returnTo)}`);
      await leaveSettings(app);
      expect(app.address()).toBe("/");
    }
  });

  test("ignores a list to return to that another screen's address carries", async () => {
    const returnTo = encodeURIComponent('{"unified":"sent"}');
    for (const path of ["/drafts", "/outbox"]) {
      const app = await openApp(`${path}?returnTo=${returnTo}`);
      app.run("settings");
      await app.arriveAt("/settings");
      await leaveSettings(app);
      expect(app.address()).toBe("/");
    }
  });

  test("returns to the unavailable account's Inbox", async () => {
    mailUnavailable = true;
    const app = await openApp("/?account=2");
    expect(app.screen().unavailable).toBe(true);
    await app.follow("Account settings");
    expect(app.router.state.location.search).toMatchObject({ account: 2, section: "accounts" });
    await leaveSettings(app);
    expect(app.address()).toBe("/?account=2");
  });

  test("returns to the Inbox the sidebar lists once the list's account was removed", async () => {
    const app = await openApp("/?account=2&mailbox=11");
    app.run("settings");
    await app.arriveAt("/settings");
    secondAccountRemoved = true;
    await app.queryClient.invalidateQueries({ queryKey: accountsQuery.queryKey });
    await app.router.invalidate();

    await leaveSettings(app);
    expect(app.address()).toBe("/");
    expect(app.screen()).toMatchObject({ title: "Inbox", account: "account-1@example.com" });
  });
});

describe("returning to an address", () => {
  test("shows the account the sidebar lists now, not the one listed before", async () => {
    selectedAccount = 1;
    const app = await openApp("/");
    expect(app.screen()).toMatchObject({ account: "account-1@example.com", marked: "Inbox" });
    await app.chooseScope(2);

    // Rust has not answered anything since, so this is the first screen the person sees.
    listGate = new Promise(() => undefined);
    await app.router.navigate({ to: "/", search: {} });
    expect(app.screen()).toMatchObject({
      account: "account-2@example.com",
      sidebarLists: "Account 2",
      marked: "Inbox",
      loading: false,
    });
  });

  test("shows a list that was never read as loading instead of the earlier account's", async () => {
    selectedAccount = 1;
    const app = await openApp("/?unread=true");
    await app.chooseScope(2);

    listGate = new Promise(() => undefined);
    await app.router.navigate({ to: "/", search: { unread: true } });
    expect(app.screen()).toMatchObject({ account: "account-2@example.com", loading: true });
    expect(listReads.at(-1)).toMatchObject({ accountId: 2 });
  });

  test("does not blame the account listed now for mail another account could not open", async () => {
    selectedAccount = 1;
    mailUnavailable = true;
    const app = await openApp("/");
    expect(app.screen().unavailable).toBe(true);
    mailUnavailable = false;
    await app.chooseScope(2);

    listGate = new Promise(() => undefined);
    await app.router.navigate({ to: "/", search: {} });
    expect(app.screen()).toMatchObject({ unavailable: false, account: "account-2@example.com" });
  });

  test("shows a list read before at once, without asking Rust again", async () => {
    const app = await openApp("/?account=2&mailbox=11");
    const before = app.screen();
    await app.router.navigate({ to: "/", search: { unified: "sent" } });
    app.run("settings");
    await app.arriveAt("/settings");
    const reads = listReads.length;

    listGate = new Promise(() => undefined);
    await app.router.navigate({ to: "/", search: { account: 2, mailbox: 11 } });
    expect(app.screen()).toEqual(before);
    expect(before.loading).toBe(false);
    expect(listReads).toHaveLength(reads);
  });
});

describe("choosing another account", () => {
  const inbox = (id: number) => ({
    title: "Inbox",
    account: `account-${id}@example.com`,
    sidebarLists: `Account ${id}`,
    marked: "Inbox",
  });
  const drafts = (id: number) => ({
    account: `account-${id}@example.com`,
    sidebarLists: `Account ${id}`,
    marked: "Drafts",
  });
  const nextAccount = (app: App) => app.run("switchAccount");
  const finishConnecting = (app: App) => app.finishConnecting();
  const ways = [
    ["Next account from the Inbox", nextAccount, "/?account=1", "/?account=2", inbox],
    ["Next account from Drafts", nextAccount, "/drafts?account=1", "/drafts?account=2", drafts],
    ["finishing Connect an account", finishConnecting, "/?account=1", "/?account=2", inbox],
  ] as const;

  for (const [way, choose, from, to, shows] of ways) {
    test(`${way} shows that account in the sidebar and the list`, async () => {
      selectedAccount = 1;
      const app = await openApp(from);
      choose(app);
      await app.settle();
      expect(app.address()).toBe(to);
      expect(app.screen()).toMatchObject(shows(2));
      expect(selectedAccount).toBe(2);
    });

    test(`${way} returns to the stored account when the choice is refused`, async () => {
      selectedAccount = 1;
      const app = await openApp(from);
      choiceRefused = true;
      choose(app);
      await app.settle();
      expect(app.address()).toBe(from);
      expect(app.screen()).toMatchObject(shows(1));
    });

    test(`${way} keeps the earlier choice when the navigation fails`, async () => {
      selectedAccount = 1;
      const app = await openApp(from);
      app.failNextNavigation();
      choose(app);
      await app.settle();
      expect(app.address()).toBe(from);
      expect(app.screen()).toMatchObject(shows(1));
      expect(selectedAccount).toBe(1);
    });
  }

  test("a refused Next account under All Accounts returns to the merged Inbox", async () => {
    const app = await openApp("/");
    choiceRefused = true;
    nextAccount(app);
    await app.settle();
    expect(app.address()).toBe("/");
    expect(app.screen()).toMatchObject({ title: "All inboxes", sidebarLists: "All Accounts" });
  });

  test("a refused Next account from Drafts under All Accounts returns to Drafts", async () => {
    const app = await openApp("/drafts?account=1");
    choiceRefused = true;
    nextAccount(app);
    await app.settle();
    expect(app.address()).toBe("/drafts");
    expect(app.screen()).toMatchObject({
      account: "account-1@example.com",
      sidebarLists: "All Accounts",
      marked: "Drafts",
    });
  });

  test("an earlier choice whose navigation fails does not undo Next account", async () => {
    const app = await openApp("/");
    app.failNextNavigation();
    const earlier = app.chooseScope(2);
    nextAccount(app);
    await expect(earlier).rejects.toThrow("The address could not be changed.");
    await app.settle();
    expect(app.address()).toBe("/?account=1");
    expect(app.screen()).toMatchObject(inbox(1));
    expect(selectedAccount).toBe(1);
  });
});
