import { useQuery } from "@tanstack/react-query";
import { describeCommandError } from "../../../lib/error";
import { mailKeys } from "../../../lib/mail";
import { commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";
import type { Person } from "../helpers/recipients";

export function useRecipientSuggestions(accountId: number): readonly Person[] {
  const people = useQuery({
    queryKey: [...mailKeys.account(accountId), "recipient-suggestions"],
    queryFn: () => readCommand(commands.recipientSuggestions(accountId), describeCommandError),
    staleTime: 60_000,
  });
  return people.data ?? [];
}
