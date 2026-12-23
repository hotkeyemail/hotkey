/** Watch Rust independently of draft persistence, which may itself be stalled. */
export function monitorRestart(
  readSnapshot: () => Promise<{ kind: string }>,
  finished: () => void,
  schedule: (poll: () => Promise<void>) => () => void = (poll) => {
    const timer = setInterval(() => void poll(), 500);
    return () => clearInterval(timer);
  },
): () => void {
  let active = true;
  let reading = false;
  const cancel = schedule(async () => {
    if (!active || reading) {
      return;
    }
    reading = true;
    try {
      const snapshot = await readSnapshot();
      if (active && snapshot.kind !== "preparingRestart") {
        active = false;
        cancel();
        finished();
      }
    } catch {
    } finally {
      reading = false;
    }
  });
  return () => {
    active = false;
    cancel();
  };
}

export async function acknowledgeDrafts(
  attempt: number,
  save: () => Promise<boolean>,
  reply: (attempt: number, saved: boolean) => Promise<void>,
): Promise<"delivered" | "deliveryUnknown"> {
  let saved = false;
  try {
    saved = await save();
  } catch {
    saved = false;
  }
  try {
    await reply(attempt, saved);
    return "delivered";
  } catch {
    return "deliveryUnknown";
  }
}
