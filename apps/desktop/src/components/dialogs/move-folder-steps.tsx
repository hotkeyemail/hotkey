import { CommandItem } from "@hotkey/ui";
import { FolderAddIcon, FolderIcon } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { type FolderChoice, MOVE_SELECTION_CHANGED } from "../../lib/folder-actions";
import { pickerFolders } from "../../lib/folders";
import { searchBy } from "../../lib/fuzzy";
import { mailboxesQuery } from "../../lib/mailboxes";
import type { FolderPalettePage } from "../preferences/context";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { FolderNameStep, type FolderTask } from "./folder-name-step";
import { PaletteCommand } from "./palette-command";

type MoveFolderStepsProps = {
  page: Extract<FolderPalettePage, { kind: "folderMove" | "folderCreateAndMove" }>;
  finish: () => void;
  runTask: FolderTask;
};

export function MoveFolderSteps({ page, finish, runTask }: MoveFolderStepsProps) {
  const { openPalettePage } = useUiPreferences();
  const { accountId, isCurrent, onMove, onCreate } = page.request;
  const mailboxes = useQuery(mailboxesQuery(accountId));
  const [query, setQuery] = useState("");
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [created, setCreated] = useState<FolderChoice | null>(null);
  const destinations = pickerFolders(mailboxes.data ?? []);
  const visibleFolders =
    created && !destinations.some((folder) => folder.id === created.id)
      ? [...destinations, created]
      : destinations;
  const folders = searchBy(visibleFolders, query, (folder) => folder.name);

  function move(folder: FolderChoice) {
    if (!isCurrent()) {
      setError(MOVE_SELECTION_CHANGED);
      return;
    }
    void runTask(async () => {
      setPending(true);
      setError(null);
      try {
        if (await onMove(folder).catch(() => false)) {
          finish();
          return;
        }
        setError("The conversation could not be moved. Try again.");
      } finally {
        setPending(false);
      }
    });
  }

  if (page.kind === "folderCreateAndMove") {
    return created ? (
      <PaletteCommand
        label="Retry move"
        icon={<FolderIcon size={20} />}
        input={{ value: created.name, readOnly: true }}
        notice={
          <>
            {error && (
              <p className="palette-notice" role="alert">
                {error}
              </p>
            )}
            {pending && (
              <p className="palette-notice" role="status">
                Moving…
              </p>
            )}
          </>
        }
      >
        <CommandItem value="retry-move" disabled={pending} onSelect={() => move(created)}>
          <FolderIcon />
          <span className="command-description">Retry move</span>
        </CommandItem>
      </PaletteCommand>
    ) : (
      <FolderNameStep
        title="Create folder and move"
        submitLabel="Create and move"
        pendingLabel="Creating and moving…"
        runTask={runTask}
        onSubmit={async (name) => {
          const result = await onCreate(name);
          if (result.error === null) {
            finish();
          } else if (result.folder) {
            setCreated(result.folder);
            page.onCreated(result.folder);
            setError(result.error);
          } else {
            return result.error;
          }
          return null;
        }}
      />
    );
  }

  return (
    <PaletteCommand
      label="Move to folder"
      icon={<FolderIcon size={20} />}
      input={{
        placeholder: "Move to folder…",
        value: query,
        readOnly: pending,
        onValueChange: setQuery,
      }}
      notice={
        <>
          {error && (
            <p className="palette-notice" role="alert">
              {error}
            </p>
          )}
          {pending && (
            <p className="palette-notice" role="status">
              Moving…
            </p>
          )}
          {mailboxes.isPending && (
            <p className="palette-notice" role="status">
              Loading folders…
            </p>
          )}
          {mailboxes.isSuccess && folders.length === 0 && (
            <p className="palette-notice">
              {query.trim() ? "No matching folders." : "This account has no folders yet."}
            </p>
          )}
          {mailboxes.isError && (
            <p className="palette-notice" role="alert">
              Folders could not be loaded.
            </p>
          )}
        </>
      }
    >
      {folders.map((folder) => (
        <CommandItem
          key={folder.id}
          value={`folder:${folder.id}`}
          disabled={pending}
          onSelect={() => move(folder)}
        >
          <FolderIcon />
          <span className="command-description">{folder.name}</span>
        </CommandItem>
      ))}
      <CommandItem
        value="create-and-move"
        disabled={pending}
        onSelect={() =>
          openPalettePage(
            {
              kind: "folderCreateAndMove",
              request: page.request,
              onCreated: setCreated,
            },
            true,
          )
        }
      >
        <FolderAddIcon />
        <span className="command-description">Create folder and move…</span>
      </CommandItem>
    </PaletteCommand>
  );
}
