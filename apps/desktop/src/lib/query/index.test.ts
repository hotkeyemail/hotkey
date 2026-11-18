import { afterEach, expect, test } from "bun:test";
import { MutationObserver, onlineManager } from "@tanstack/react-query";
import { createQueryClient } from "./index";

afterEach(() => {
  onlineManager.setOnline(true);
});

test("local commands run while the browser reports it is offline", async () => {
  onlineManager.setOnline(false);
  const queryClient = createQueryClient();

  const data = await queryClient.fetchQuery({
    queryKey: ["offline-read"],
    queryFn: async () => "local snapshot",
  });
  const mutation = new MutationObserver(queryClient, {
    mutationFn: async (value: string) => value,
  });

  expect(data).toBe("local snapshot");
  expect(await mutation.mutate("local change")).toBe("local change");
});

test("failed reads and commands surface once instead of being retried", async () => {
  const queryClient = createQueryClient();
  let reads = 0;
  let commands = 0;

  const read = queryClient.fetchQuery({
    queryKey: ["failing-read"],
    queryFn: async () => {
      reads += 1;
      throw new Error("unavailable");
    },
  });
  const mutation = new MutationObserver(queryClient, {
    mutationFn: async () => {
      commands += 1;
      throw new Error("uncertain");
    },
  });

  await expect(read).rejects.toThrow("unavailable");
  await expect(mutation.mutate()).rejects.toThrow("uncertain");
  expect(reads).toBe(1);
  expect(commands).toBe(1);
});
