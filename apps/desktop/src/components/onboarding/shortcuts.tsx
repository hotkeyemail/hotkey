import { Button, Toggle } from "@hotkey/ui";
import { useQueryClient } from "@tanstack/react-query";
import { getRouteApi, useNavigate, useRouter } from "@tanstack/react-router";
import { useState } from "react";
import { describeError } from "../../lib/error";
import { completeOnboarding, shortcutConfigForChoices } from "../../lib/onboarding";
import {
  type CommandId,
  type Config,
  configurationIssues,
  formatBinding,
  isMac,
  type Preset,
  presetBindings,
  presets,
} from "../../lib/shortcuts/core";
import { shortcutConfigQuery } from "../../lib/shortcuts/storage";
import { ConfigFileNotices } from "../settings/config-files";
import { useSaveShortcuts } from "../shortcuts/hooks/use-save-shortcuts";
import { handOffToApp } from "./handoff";
import { StepFrame } from "./step-frame";

const Route = getRouteApi("/onboarding/shortcuts");

const presetDetails: Record<Preset, { title: string; summary: string }> = {
  superhuman: { title: "Superhuman", summary: "Fast, single-key, built for speed" },
  gmail: { title: "Gmail", summary: "The web shortcuts you already know" },
  outlook: { title: "Outlook", summary: "Command-key shortcuts from Outlook for Mac" },
};

/** The commands shown to compare layouts at a glance. */
const sampleCommands: { id: CommandId; label: string }[] = [
  { id: "compose", label: "Compose" },
  { id: "reply", label: "Reply" },
  { id: "forward", label: "Forward" },
  { id: "archive", label: "Archive" },
  { id: "star", label: "Star" },
  { id: "next", label: "Next message" },
  { id: "previous", label: "Previous message" },
  { id: "commands", label: "Command menu" },
];

function primaryBindingLabel(preset: Preset, command: CommandId): string | null {
  const [binding] = presetBindings[preset][command] ?? [];
  return binding ? formatBinding(binding, isMac()) : null;
}

/**
 * Returns a user-facing failure message, or null once Rust has stored the
 * configuration and the shared cache holds it for the mail shell.
 */
async function saveConfig(
  config: Config,
  save: (config: Config) => Promise<unknown>,
): Promise<string | null> {
  const issues = configurationIssues(config);
  if (issues.length > 0) {
    return issues.join(" ");
  }
  try {
    await save(config);
    return null;
  } catch (error) {
    return describeError(error);
  }
}

/**
 * The preset and single-key choice are an unacknowledged editing buffer; they
 * only become the active configuration once Rust confirms the save.
 */
export function ShortcutsStep() {
  const { config: storedConfig, loadError } = Route.useLoaderData();
  const navigate = useNavigate();
  const router = useRouter();
  const saveShortcuts = useSaveShortcuts();
  const queryClient = useQueryClient();
  const [preset, setPreset] = useState<Preset>(storedConfig.preset);
  const [singleKeys, setSingleKeys] = useState(storedConfig.singleKeys);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);

  const finish = async () => {
    if (saving) {
      return;
    }
    setSaving(true);
    setSaveError(null);
    const current = queryClient.getQueryData(shortcutConfigQuery.queryKey)?.config ?? storedConfig;
    const changed = shortcutConfigForChoices(current, { preset, singleKeys });
    // Focus reloads can change the active configuration while these controls retain
    // the user's choices. Compare with that current state before skipping a save.
    const config = changed ?? (loadError ? { ...current, preset, singleKeys } : null);
    const failure = config
      ? await saveConfig(config, (next) =>
          saveShortcuts.mutateAsync({ config: next, baseline: current, removals: [] }),
        )
      : null;
    if (failure) {
      setSaving(false);
      setSaveError(failure);
      return;
    }
    // Saving stays set through the handoff so a second Enter cannot start another.
    completeOnboarding();
    await handOffToApp(
      () => router.preloadRoute({ to: "/" }),
      (options) => navigate({ to: "/", ...options }),
    );
  };

  return (
    <StepFrame
      step="shortcuts"
      title="Pick your keyboard layout"
      description="Start with a layout you already know. Every key can be changed later in Settings."
      onContinue={() => void finish()}
      primaryAction={
        <Button className="onboarding-primary" disabled={saving} onClick={() => void finish()}>
          Open inbox<kbd>↵</kbd>
        </Button>
      }
    >
      <ConfigFileNotices inline />
      <fieldset className="onboarding-presets">
        <legend className="sr-only">Keyboard layout</legend>
        {presets.map((candidate) => (
          <label key={candidate} className="onboarding-preset" data-chosen={candidate === preset}>
            <input
              type="radio"
              name="shortcut-preset"
              className="sr-only"
              checked={candidate === preset}
              onChange={() => setPreset(candidate)}
            />
            <strong>{presetDetails[candidate].title}</strong>
            <small>{presetDetails[candidate].summary}</small>
          </label>
        ))}
      </fieldset>
      <dl className="onboarding-keymap" aria-label={`${presetDetails[preset].title} shortcuts`}>
        {sampleCommands.map((command) => {
          const label = primaryBindingLabel(preset, command.id);
          return (
            <div key={command.id}>
              <dt>{command.label}</dt>
              <dd>
                {label ? <kbd>{label}</kbd> : <span className="onboarding-unbound">None</span>}
              </dd>
            </div>
          );
        })}
      </dl>
      <div className="setting-row onboarding-single-keys">
        <div>
          <strong>Single-key shortcuts</strong>
          <p>
            Act without a modifier, like E to archive. Turn off if you trigger them by accident.
          </p>
        </div>
        <Toggle checked={singleKeys} onChange={setSingleKeys} label="Single-key shortcuts" />
      </div>
      {loadError && (
        <p className="onboarding-notice" role="status">
          {loadError} Defaults are shown; choosing a layout replaces the stored configuration.
        </p>
      )}
      {saveError && (
        <p className="onboarding-error" role="alert">
          {saveError} Your layout was not saved. Try again.
        </p>
      )}
    </StepFrame>
  );
}
