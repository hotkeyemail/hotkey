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
