import { expect, test } from "bun:test";
import { QueryClientProvider } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { preferencesQuery } from "../lib/preferences";
import { createQueryClient } from "../lib/query";
import { shortcutConfigQuery } from "../lib/shortcuts/storage";
import type {
  ConfigFileStatus_Serialize as ConfigFileStatus,
  PreferencesState_Serialize as PreferencesState,
  ShortcutsState_Serialize as ShortcutsState,
} from "../lib/tauri/generated/bindings";
import { ConfigFileNotices } from "./config-files";

const healthy = (path: string): ConfigFileStatus => ({ path, problem: null, ignoredKeys: [] });

function render(settings: ConfigFileStatus, shortcuts: ConfigFileStatus): string {
  const queryClient = createQueryClient();
  queryClient.setQueryData(preferencesQuery.queryKey, {
    values: {},
    limits: {},
    file: settings,
  } as unknown as PreferencesState);
  queryClient.setQueryData(shortcutConfigQuery.queryKey, {
    config: {},
    file: shortcuts,
  } as unknown as ShortcutsState);
  return renderToStaticMarkup(
    <QueryClientProvider client={queryClient}>
      <ConfigFileNotices />
    </QueryClientProvider>,
  );
}

const settingsPath = "/home/a/.config/hotkey/config.toml";
const shortcutsPath = "/home/a/.config/hotkey/shortcuts.toml";

test("healthy files show nothing but the live region that announces a reload", () => {
  const html = render(healthy(settingsPath), healthy(shortcutsPath));
  expect(html).toContain('role="status"');
  expect(html).not.toContain('role="alert"');
  expect(html).not.toContain("Reset to defaults");
});

test("an invalid file is announced with its path, its line and a reset that keeps a copy", () => {
  const html = render(
    { path: settingsPath, problem: { kind: "syntax", line: 7 }, ignoredKeys: [] },
    healthy(shortcutsPath),
  );
  expect(html).toContain('role="alert"');
  expect(html).toContain("config.toml has a syntax error");
  expect(html).toContain("Look near line 7");
  expect(html).toContain(settingsPath);
  expect(html).toContain("Reset to defaults");
  expect(html).toContain("config.toml.bak");
});

test("each file is reported on its own", () => {
  const html = render(healthy(settingsPath), {
    path: shortcutsPath,
    problem: { kind: "notUtf8" },
    ignoredKeys: [],
  });
  expect(html).toContain("shortcuts.toml is not valid text");
  expect(html).toContain("default shortcuts");
  expect(html).not.toContain("config.toml has");
});

test("unknown keys are a quiet note without a reset", () => {
  const html = render(
    { path: settingsPath, problem: null, ignoredKeys: ["themme"] },
    healthy(shortcutsPath),
  );
  expect(html).toContain("config.toml has keys Hotkey does not know");
  expect(html).toContain("themme");
  expect(html).not.toContain('role="alert"');
  expect(html).not.toContain("Reset to defaults");
});
