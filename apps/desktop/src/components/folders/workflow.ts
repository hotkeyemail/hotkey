import { MutationObserver, type MutationOptions, type QueryClient } from "@tanstack/react-query";
import type { ListScope } from "../../lib/conversations";
import { describeError } from "../../lib/error";
import {
  createAndMoveFolder,
  createFolderMutation,
  deleteFolderTreeMutation,
  deletionOrder,
  type FolderChoice,
  folderManagementUnavailable,
  folderNameProblem,
  MOVE_SELECTION_CHANGED,
  renamedFolders,
  renameFolderTreeMutation,
} from "../../lib/folder-actions";
import { allFolders, type FolderNode } from "../../lib/folders";
import type { Overlays } from "../../lib/overlays";
import type { FolderAction } from "../../lib/shortcuts";
import type { Account, AccountStatus } from "../../lib/tauri/generated/bindings";
import { isViewedFolder } from "./helpers/viewed-folder";

export type FolderCommand = "createFolder" | FolderAction;
export type FolderDestination = { account: Account; node: FolderNode };

export type FoldersView = {
  accounts: readonly {
    account: Account;
    status: AccountStatus | undefined;
    folders: readonly FolderNode[];
  }[];
  accountId: number | null;
  list: ListScope | null;
};

export type ConversationMove = {
  accountId: number;
  isCurrent: () => boolean;
  move: (folder: FolderChoice) => Promise<boolean>;
};

export type FolderPage =
  | { kind: "folderAccount"; accounts: readonly Account[] }
  | { kind: "folderTarget"; action: FolderAction; destinations: readonly FolderDestination[] }
  | { kind: "folderName"; account: Account; parent: string | null }
  | ({ kind: "folderRename" } & FolderDestination)
  | ({ kind: "folderDelete" } & FolderDestination)
  | { kind: "folderMove"; request: ConversationMove }
  | { kind: "folderCreateAndMove"; request: ConversationMove };

export type PageOf<Kind extends FolderPage["kind"]> = Extract<FolderPage, { kind: Kind }>;
export type FolderNamePage = PageOf<"folderName" | "folderRename" | "folderCreateAndMove">;
export type FolderMovePage = PageOf<"folderMove" | "folderCreateAndMove">;

export type FolderStep =
  | { kind: "ready" }
  | { kind: "running" }
  | { kind: "failed"; reason: string };

export type FolderWorkflow = {
  start: (command: FolderCommand, view: FoldersView, destination?: FolderDestination) => void;
  chooseAccount: (account: Account) => void;
  chooseFolder: (action: FolderAction, destination: FolderDestination) => void;
  startMove: (request: ConversationMove) => void;
  nameDestination: (page: PageOf<"folderMove">) => void;
  submitName: (page: FolderNamePage, name: string) => Promise<void>;
  deleteFolder: (page: PageOf<"folderDelete">, accounts: readonly Account[]) => Promise<void>;
  moveTo: (page: FolderMovePage, folder: FolderChoice) => Promise<void>;
  step: (page: FolderPage) => FolderStep;
  createdFolders: (request: ConversationMove) => readonly FolderChoice[];
  unmoved: (page: PageOf<"folderCreateAndMove">) => FolderChoice | null;
  subscribe: (listener: () => void) => () => void;
};

type FolderWorkflowOptions = {
  queryClient: QueryClient;
  overlays: Pick<Overlays<FolderPage>, "addPage" | "finish" | "holdOpen">;
};

type ViewedAccountFolders = FoldersView["accounts"][number];

function accountUnavailable({ account, status }: ViewedAccountFolders): string | undefined {
  return folderManagementUnavailable(account.appearance.name, account.canOrganize, status);
}

function usableAccounts(view: FoldersView): ViewedAccountFolders[] {
  return view.accounts.filter((entry) => accountUnavailable(entry) === undefined);
}

function usableDestinations(view: FoldersView): FolderDestination[] {
  return usableAccounts(view).flatMap(({ account, folders }) =>
    allFolders(folders).map((node) => ({ account, node })),
  );
}

export function folderCommandUnavailable(
  command: FolderCommand,
  view: FoldersView,
  destination?: FolderDestination,
): string | undefined {
  if (destination) {
    const owner = view.accounts.find(({ account }) => account.id === destination.account.id);
    return owner ? accountUnavailable(owner) : "No account.";
  }
  if (usableAccounts(view).length === 0) {
    const [first] = view.accounts;
    return first ? accountUnavailable(first) : "No account.";
  }
  return command !== "createFolder" && usableDestinations(view).length === 0
    ? "There are no folders to change in this view."
    : undefined;
}

function creationPage(view: FoldersView): FolderPage {
  const accounts = usableAccounts(view).map(({ account }) => account);
  const [only] = accounts;
  if (only && accounts.length === 1) {
    return { kind: "folderName", account: only, parent: null };
  }
  const isViewed = (account: Account) => account.id === view.accountId;
  return {
    kind: "folderAccount",
    accounts: [...accounts.filter(isViewed), ...accounts.filter((account) => !isViewed(account))],
  };
}

function actionPage(action: FolderAction, { account, node }: FolderDestination): FolderPage {
  switch (action) {
    case "createSubfolder":
      return { kind: "folderName", account, parent: node.path };
    case "renameFolder":
      return { kind: "folderRename", account, node };
    case "deleteFolder":
      return { kind: "folderDelete", account, node };
  }
}

function firstPage(
  command: FolderCommand,
  view: FoldersView,
  destination: FolderDestination | undefined,
): FolderPage {
  if (command === "createFolder") {
    return creationPage(view);
  }
  const destinations = usableDestinations(view);
  const target =
    destination ??
    destinations.find(({ account, node }) => isViewedFolder(node, account.id, view.list));
  return target
    ? actionPage(command, target)
    : { kind: "folderTarget", action: command, destinations };
}

export function acceptsFolderName(page: FolderNamePage, name: string): boolean {
  const trimmed = name.trim();
  return (
    trimmed !== "" &&
    folderNameProblem(trimmed) === undefined &&
    !(page.kind === "folderRename" && trimmed === page.node.name)
  );
}

export function folderDeletion(
  { account, node }: FolderDestination,
  accounts: readonly Account[],
): { subfolders: number; unavailable: string | undefined } {
  return {
    subfolders: deletionOrder(node).length - (node.mailbox ? 1 : 0),
    unavailable: accounts.some(({ id }) => id === account.id)
      ? undefined
      : "This account is no longer available.",
  };
}

const READY: FolderStep = { kind: "ready" };
const NONE_CREATED: readonly FolderChoice[] = [];

function isSameFolderName(first: string, second: string): boolean {
  return first.toLowerCase() === second.toLowerCase();
}

async function moveConversation(
  request: ConversationMove,
  folder: FolderChoice,
): Promise<string | null> {
  if (!request.isCurrent()) {
    return MOVE_SELECTION_CHANGED;
  }
  const moved = await request.move(folder).catch(() => false);
  return moved ? null : "The conversation could not be moved. Try again.";
}

export function createFolderWorkflow({
  queryClient,
  overlays,
}: FolderWorkflowOptions): FolderWorkflow {
  const steps = new WeakMap<FolderPage, FolderStep>();
  const created = new WeakMap<ConversationMove, readonly FolderChoice[]>();
  const unmoved = new WeakMap<FolderPage, FolderChoice>();
  const listeners = new Set<() => void>();
  let running = false;

  function setStep(page: FolderPage, step: FolderStep): void {
    running = step.kind === "running";
    steps.set(page, step);
    for (const listener of listeners) {
      listener();
    }
  }

  function openPage(page: FolderPage): void {
    if (!running) {
      overlays.addPage(page);
    }
  }

  function mutate<Result, Request>(
    options: MutationOptions<Result, Error, Request>,
    request: Request,
  ): Promise<Result> {
    return new MutationObserver(queryClient, options).mutate(request);
  }

  function submit(page: FolderPage, change: () => Promise<string | null>): Promise<void> {
    return overlays.holdOpen(async () => {
      setStep(page, { kind: "running" });
      const reason = await change().catch(describeError);
      setStep(page, reason === null ? READY : { kind: "failed", reason });
      if (reason === null) {
        overlays.finish(page);
      }
    });
  }

  function create(accountId: number, name: string): Promise<number> {
    return mutate(createFolderMutation(queryClient), { accountId, name });
  }

  const createdFolders = (request: ConversationMove) => created.get(request) ?? NONE_CREATED;

  async function createAndMove(
    page: PageOf<"folderCreateAndMove">,
    name: string,
  ): Promise<string | null> {
    const { request } = page;
    const earlier = createdFolders(request).find((folder) => isSameFolderName(folder.name, name));
    if (earlier) {
      unmoved.set(page, earlier);
      return moveConversation(request, earlier);
    }
    const { folder, error } = await createAndMoveFolder(
      name,
      (path) => create(request.accountId, path),
      request.move,
      request.isCurrent,
    );
    if (folder && error !== null) {
      created.set(request, [...createdFolders(request), folder]);
      unmoved.set(page, folder);
    }
    return error;
  }

  async function applyName(page: FolderNamePage, name: string): Promise<string | null> {
    switch (page.kind) {
      case "folderCreateAndMove":
        return createAndMove(page, name);
      case "folderRename":
        await mutate(renameFolderTreeMutation(queryClient), {
          accountId: page.account.id,
          changes: renamedFolders(page.node, name),
        });
        return null;
      case "folderName":
        await create(page.account.id, page.parent === null ? name : `${page.parent}/${name}`);
        return null;
    }
  }

  return {
    start: (command, view, destination) => {
      if (folderCommandUnavailable(command, view, destination) === undefined) {
        openPage(firstPage(command, view, destination));
      }
    },
    chooseAccount: (account) => openPage({ kind: "folderName", account, parent: null }),
    chooseFolder: (action, destination) => openPage(actionPage(action, destination)),
    startMove: (request) => openPage({ kind: "folderMove", request }),
    nameDestination: ({ request }) => openPage({ kind: "folderCreateAndMove", request }),
    submitName: async (page, name) => {
      if (acceptsFolderName(page, name)) {
        await submit(page, () => applyName(page, name.trim()));
      }
    },
    deleteFolder: async (page, accounts) => {
      if (folderDeletion(page, accounts).unavailable !== undefined) {
        return;
      }
      await submit(page, async () => {
        await mutate(deleteFolderTreeMutation(queryClient), {
          accountId: page.account.id,
          mailboxIds: deletionOrder(page.node),
        });
        return null;
      });
    },
    moveTo: (page, folder) => submit(page, () => moveConversation(page.request, folder)),
    createdFolders,
    unmoved: (page) => unmoved.get(page) ?? null,
    step: (page) => steps.get(page) ?? READY,
    subscribe: (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}
