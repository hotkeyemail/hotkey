import { createFileRoute } from "@tanstack/react-router";
import { Settings } from "../components/settings";
import { type Section, sections } from "../components/settings/sections";
export const Route = createFileRoute("/_app/settings")({
  validateSearch: (search: Record<string, unknown>): { section?: Section } => ({
    section: sections.find((item) => item.id === search.section)?.id ?? "general",
  }),
  component: Settings,
});
