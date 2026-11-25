import { useMutation, useQueryClient } from "@tanstack/react-query";
import { launchAtLoginMutation } from "../../../lib/desktop-integration";

export function useLaunchAtLogin() {
  return useMutation(launchAtLoginMutation(useQueryClient()));
}
