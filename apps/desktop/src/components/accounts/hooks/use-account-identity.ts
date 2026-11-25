import { useState } from "react";
import { accountNameProblem } from "../../../lib/account-profile";
import type { Account, AccountAppearance } from "../../../lib/tauri/generated/bindings";
import { useSetAccountAppearance } from "./use-set-account-appearance";

/**
 * The state of naming a new account and picking its icon and color, starting from the defaults it
 * already has. `submit` saves a change, or just finishes when nothing changed.
 */
export function useAccountIdentity(account: Account, onDone: () => void) {
  const save = useSetAccountAppearance();
  const [appearance, setAppearance] = useState<AccountAppearance>(account.appearance);
  const problem = accountNameProblem(appearance.name);
  const valid = problem === undefined;
  const unchanged =
    appearance.name.trim() === account.appearance.name &&
    appearance.color === account.appearance.color &&
    appearance.icon === account.appearance.icon;

  function submit() {
    if (!valid) {
      return;
    }
    if (unchanged) {
      onDone();
      return;
    }
    save.mutate(
      { accountId: account.id, appearance: { ...appearance, name: appearance.name.trim() } },
      { onSuccess: onDone },
    );
  }

  return { appearance, setAppearance, valid, problem, save, submit };
}
