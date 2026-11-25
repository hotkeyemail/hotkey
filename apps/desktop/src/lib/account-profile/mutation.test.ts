import { expect, mock, test } from "bun:test";
import { MutationObserver } from "@tanstack/react-query";

const tauriCore = { ...(await import("@tauri-apps/api/core")) };
const requests: unknown[] = [];
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: async (_command: string, args: unknown) => {
    requests.push(args);
    throw { kind: "nameTaken" };
  },
}));
const { createQueryClient } = await import("../query");
const { mailKeys } = await import("../mail");
const { setAccountAppearanceMutation } = await import("./index");

test("a refused appearance edit keeps the acknowledged name and allows retry without a refresh", async () => {
  const client = createQueryClient();
  const stored = { name: "Personal", color: "red", icon: "provider" } as const;
  const snapshot = { accounts: [{ id: 1, appearance: stored }] };
  client.setQueryData(mailKeys.accountStatus, snapshot);
  const mutation = new MutationObserver(client, setAccountAppearanceMutation(client));
  const request = { accountId: 1, appearance: { name: "Taken" } };
  for (let attempt = 0; attempt < 2; attempt++) {
    await expect(mutation.mutate(request)).rejects.toThrow();
    expect(client.getQueryData(mailKeys.accountStatus)).toEqual(snapshot);
  }
  const iconRequest = { accountId: 1, appearance: { icon: "home", color: "green" } } as const;
  await expect(mutation.mutate(iconRequest)).rejects.toThrow();
  expect(client.getQueryData(mailKeys.accountStatus)).toEqual(snapshot);
  expect(requests).toEqual([request, request, iconRequest]);
  client.clear();
});
