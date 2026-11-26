import { type Config, catalog, effectiveBindings } from "../../../lib/shortcuts";

export function belongsToApp(config: Config, stroke: string): boolean {
  return catalog
    .filter((command) => command.contexts.includes("compose"))
    .some((command) =>
      effectiveBindings(config, command.id).some(
        (binding) => binding === stroke || binding.startsWith(`${stroke} `),
      ),
    );
}
