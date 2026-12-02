import { createFileRoute } from "@tanstack/react-router";

export const Route = createFileRoute("/")({
  component: StatusHome,
});

function StatusHome() {
  return (
    <main className="mx-auto max-w-3xl p-6">
      <h1 className="text-lg font-medium">Hotkey Status</h1>
    </main>
  );
}
