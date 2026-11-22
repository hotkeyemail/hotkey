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
  const cancel = schedule(async () => {
    try {
      const snapshot = await readSnapshot();
      if (active && snapshot.kind !== "preparingRestart") {
        active = false;
        cancel();
        finished();
      }
    } catch {
      // Transport failure is no proof that Rust stopped preparing/installing.
      // Retain the editing barrier; the next poll can observe authoritative recovery.
    }
  });
  return () => {
    active = false;
    cancel();
  };
}
