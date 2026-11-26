import { useEffect, useLayoutEffect, useRef } from "react";
import type { CommandId } from "../../../lib/shortcuts";
import type { Action } from "../context";
import { useShortcuts } from "./use-shortcuts";

export function useShortcutActions(actions: readonly (readonly [CommandId, Action])[]): void {
  const { register } = useShortcuts();
  const current = useRef(new Map<CommandId, Action>());
  useLayoutEffect(() => {
    current.current = new Map(actions);
  }, [actions]);
  const metadata = JSON.stringify(
    actions.map(([id, action]) => [id, action.title, action.fallbackShortcut]),
  );

  // biome-ignore lint/correctness/useExhaustiveDependencies: Register again only when command IDs or palette metadata change.
  useEffect(() => {
    const cleanups = [...current.current].map(([id, { title, fallbackShortcut }]) =>
      register(id, {
        title,
        fallbackShortcut,
        run: () => current.current.get(id)?.run(),
        get unavailable() {
          return current.current.get(id)?.unavailable;
        },
      }),
    );
    return () =>
      cleanups.forEach((cleanup) => {
        cleanup();
      });
  }, [register, metadata]);
}
