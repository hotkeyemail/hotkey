import { createFileRoute } from "@tanstack/react-router";
import { Settings } from "../components/settings";
import { settingsSearchFromParams } from "../components/settings/helpers/settings-address";

export const Route = createFileRoute("/_app/settings")({
  validateSearch: settingsSearchFromParams,
  component: Settings,
});
