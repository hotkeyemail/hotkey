import { createFileRoute } from "@tanstack/react-router";

export const Route = createFileRoute("/")({ component: Console });

function Console() {
  return <h1>Hotkey Console</h1>;
}
