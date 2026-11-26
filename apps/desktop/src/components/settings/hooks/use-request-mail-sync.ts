import { useMutation, useQueryClient } from "@tanstack/react-query";
import { describeCommandError } from "../../../lib/error";
import { reloadMail } from "../../../lib/mail";
import { commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";

export function useRequestMailSync() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => readCommand(commands.requestMailSync(), describeCommandError),
    onSuccess: () => reloadMail(queryClient),
  });
}
