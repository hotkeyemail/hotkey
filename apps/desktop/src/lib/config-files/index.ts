import { type QueryClient, useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { describeConfigFileError } from "../error";
import { preferencesQuery } from "../preferences";
import { shortcutConfigQuery } from "../shortcuts/storage";
import {
  type ConfigFileKind,
  type ConfigFileStatus_Serialize as ConfigFileStatus,
  type ConfigReload_Serialize as ConfigReload,
  commands,
} from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/**
 * The two files a person edits by hand, `config.toml` and `shortcuts.toml`. Rust reads
 * them, decides what is valid and reports what is wrong; this module only words it.
 */
export type ConfigFileReport = {
  kind: ConfigFileKind;
  /** The file's name, such as `config.toml`. */
  name: string;
  path: string;
  /** An error keeps the file from being used; info is worth knowing but harmless. */
  severity: "error" | "info";
  headline: string;
  detail: string;
  /** Whether "Reset to defaults" can fix it: only a file the app could not use. */
  canReset: boolean;
};

/** The most bytes a config file may hold; Rust enforces it, this only words it. */
const FILE_SIZE_LIMIT = "64 KiB";

function fileName(path: string): string {
  return path.split(/[\\/]/).at(-1) || path;
}

/** What is wrong with a file, or worth saying about it; `null` when it is healthy. */
export function describeConfigFile(
  kind: ConfigFileKind,
  file: ConfigFileStatus,
): ConfigFileReport | null {
  const name = fileName(file.path);
  const defaults = kind === "settings" ? "the default settings" : "the default shortcuts";
  const kept = `Hotkey is using ${defaults} and will not change the file until it is fixed.`;
  const base = { kind, name, path: file.path };
  const { problem } = file;
  if (!problem) {
    if (file.ignoredKeys.length === 0) {
      return null;
    }
    return {
      ...base,
      severity: "info",
      headline: `${name} has keys Hotkey does not know`,
      detail: `Ignored: ${file.ignoredKeys.join(", ")}. They stay in the file as written.`,
      canReset: false,
    };
  }
  switch (problem.kind) {
    case "unreadable":
      return {
        ...base,
        severity: "error",
        headline: `${name} cannot be read`,
        detail: `It is not a readable regular file. ${kept}`,
        canReset: true,
      };
    case "tooLarge":
      return {
        ...base,
        severity: "error",
        headline: `${name} is too large`,
        detail: `It is over ${FILE_SIZE_LIMIT}. ${kept}`,
        canReset: true,
      };
    case "notUtf8":
      return {
        ...base,
        severity: "error",
        headline: `${name} is not valid text`,
        detail: `It is not UTF-8. ${kept}`,
        canReset: true,
      };
    case "syntax":
      return {
        ...base,
        severity: "error",
        headline: `${name} has a syntax error`,
        detail: `${problem.line === null ? "Check the file" : `Look near line ${problem.line}`}. ${kept}`,
        canReset: true,
      };
    case "invalidValue": {
      const where = problem.line === null ? "" : ` on line ${problem.line}`;
      const what =
        problem.key === null
          ? `A value${where} is the wrong kind`
          : `"${problem.key}"${where} is not accepted`;
      return {
        ...base,
        severity: "error",
        headline: `${name} has an invalid value`,
        detail: `${what}. ${kept}`,
        canReset: true,
      };
    }
    case "notCreated":
      return {
        ...base,
        severity: "info",
        headline: `${name} could not be created`,
        detail: `Hotkey is using ${defaults}. A change is saved once the folder can be written.`,
        canReset: false,
      };
  }
}

/** The files whose edits an outside change brought in, by name. */
function reloadedNames(result: ConfigReload): string[] {
  const names: string[] = [];
  for (const state of [result.preferences, result.shortcuts]) {
    if (state) {
      names.push(fileName(state.file.path));
    }
  }
  return names;
}

export function describeReload(names: readonly string[]): string {
  return `Reloaded ${names.join(" and ")} from disk.`;
}

/**
 * Asks Rust whether either file changed outside the app and, if so, puts what it
 * returns in the cache. Returns the message to show, or `null` when nothing changed.
 */
export async function reloadConfig(queryClient: QueryClient): Promise<string | null> {
  const preferencesVersion = queryClient.getQueryState(preferencesQuery.queryKey)?.dataUpdateCount;
  const shortcutsVersion = queryClient.getQueryState(shortcutConfigQuery.queryKey)?.dataUpdateCount;
  const result = await readCommand(commands.reloadConfig(), describeConfigFileError);
  // A save or a newer read published while IPC was pending takes precedence.
  if (
    queryClient.getQueryState(preferencesQuery.queryKey)?.dataUpdateCount !== preferencesVersion
  ) {
    result.preferences = null;
  }
  if (
    queryClient.getQueryState(shortcutConfigQuery.queryKey)?.dataUpdateCount !== shortcutsVersion
  ) {
    result.shortcuts = null;
  }
  const names = reloadedNames(result);
  if (result.preferences) {
    queryClient.setQueryData(preferencesQuery.queryKey, result.preferences);
  }
  if (result.shortcuts) {
    queryClient.setQueryData(shortcutConfigQuery.queryKey, result.shortcuts);
  }
  return names.length === 0 ? null : describeReload(names);
}

/** How long the "reloaded" message stays before it goes away on its own. */
const RELOADED_NOTICE_MILLISECONDS = 5000;

/**
 * Takes in an edit made to either file while the window was in the background, when it
 * regains focus. Rust compares the files' modified times and sizes, so this is cheap when
 * nothing changed. Returns the message to announce, which clears itself.
 */
export function useReloadConfigOnFocus(): string | null {
  const queryClient = useQueryClient();
  const [notice, setNotice] = useState<string | null>(null);
  useEffect(() => {
    let running = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const reload = async () => {
      if (running || document.visibilityState === "hidden") {
        return;
      }
      running = true;
      try {
        const message = await reloadConfig(queryClient);
        if (message !== null) {
          setNotice(message);
          clearTimeout(timer);
          timer = setTimeout(() => setNotice(null), RELOADED_NOTICE_MILLISECONDS);
        }
      } catch {
        // Nothing was taken in; the next time the window gains focus tries again.
      } finally {
        running = false;
      }
    };
    window.addEventListener("focus", reload);
    document.addEventListener("visibilitychange", reload);
    return () => {
      window.removeEventListener("focus", reload);
      document.removeEventListener("visibilitychange", reload);
      clearTimeout(timer);
    };
  }, [queryClient]);
  return notice;
}

/** Replaces a file Hotkey cannot use with the default one, keeping a `.bak` copy. */
export function useResetConfigFile() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (kind: ConfigFileKind) => {
      await readCommand(commands.resetConfigFile(kind), describeConfigFileError);
    },
    // Re-read even with no component watching, so the cache returns to what Rust holds.
    onSettled: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: preferencesQuery.queryKey, refetchType: "all" }),
        queryClient.invalidateQueries({
          queryKey: shortcutConfigQuery.queryKey,
          refetchType: "all",
        }),
      ]),
  });
}
