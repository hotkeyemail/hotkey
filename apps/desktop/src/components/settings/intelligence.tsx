import {
  Button,
  Input,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Toggle,
} from "@hotkey/ui";
import { ShieldCheckIcon as ShieldCheck } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import {
  aiBudgetPresets,
  aiStatusQuery,
  aiStatusText,
  describeModelCheck,
  modelCheckKey,
} from "../../lib/intelligence";
import { secondsOptions } from "../../lib/preferences";
import type { AiBackend } from "../../lib/tauri/generated/bindings";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { useCheckAiModel } from "./hooks/use-check-ai-model";
import { SecondsSelect } from "./seconds-select";

const backends: { value: AiBackend; label: string }[] = [
  { value: "auto", label: "This computer's own model" },
  { value: "openAiCompatible", label: "A model server on this computer" },
];

export function IntelligenceSettings() {
  const app = useUiPreferences();
  const { values, limits } = app.stored;
  const status = useQuery(aiStatusQuery(values));
  const local = values.aiBackend === "openAiCompatible";
  const check = useCheckAiModel();
  const configuration = modelCheckKey(values);
  const checked = check.variables === configuration ? check.data : undefined;
  return (
    <>
      <div className="settings-callout">
        <ShieldCheck />
        <div>
          <h3>Read on this computer, never sent away.</h3>
          <p>
            A model on this computer reads the selected conversation's newest message and suggests
            the next step, such as opening a sign-in link or setting a reminder. Hotkey never
            contacts a cloud model, and nothing changes in your mailbox until you choose a
            suggestion.
          </p>
        </div>
      </div>
      <div className="settings-group">
        <div className="setting-row">
          <div>
            <strong>Suggest next steps</strong>
            <p role="status">{status.data ? aiStatusText[status.data] : "Checking…"}</p>
          </div>
          <Toggle
            checked={values.aiEnabled}
            onChange={(aiEnabled) => app.update({ aiEnabled })}
            label="Suggest next steps"
          />
        </div>
        <div className="setting-row">
          <div>
            <strong>Model</strong>
            <p>A server such as Ollama or LM Studio must listen on this computer only.</p>
          </div>
          <Select
            items={backends}
            value={local ? "openAiCompatible" : "auto"}
            onValueChange={(aiBackend) => {
              if (aiBackend === "auto" || aiBackend === "openAiCompatible") {
                app.update({ aiBackend });
              }
            }}
          >
            <SelectTrigger aria-label="Model">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {backends.map((backend) => (
                <SelectItem key={backend.value} value={backend.value}>
                  {backend.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
        {local && (
          <>
            <div className="setting-row">
              <div>
                <strong>Server address</strong>
                <p>Only addresses on this computer are used, such as http://127.0.0.1:11434.</p>
              </div>
              <Input
                aria-label="Server address"
                defaultValue={values.aiEndpoint}
                spellCheck={false}
                onBlur={(event) => {
                  if (event.currentTarget.value !== values.aiEndpoint) {
                    app.update({ aiEndpoint: event.currentTarget.value });
                  }
                }}
              />
            </div>
            <div className="setting-row">
              <div>
                <strong>Model name</strong>
                <p>The name the server expects, such as deepseek-r1.</p>
              </div>
              <Input
                aria-label="Model name"
                defaultValue={values.aiModel}
                spellCheck={false}
                onBlur={(event) => {
                  if (event.currentTarget.value !== values.aiModel) {
                    app.update({ aiModel: event.currentTarget.value });
                  }
                }}
              />
            </div>
            <div className="setting-row">
              <div>
                <strong>Test this model</strong>
                <p role="status">
                  {checked
                    ? describeModelCheck(checked)
                    : "Reads a few sample messages, including one that tries to give it orders."}
                </p>
                {check.isError && check.variables === configuration && (
                  <p role="alert">The test could not be saved. Try again.</p>
                )}
              </div>
              <Button
                variant="outline"
                size="sm"
                disabled={check.isPending || app.saving || status.data === "endpointInvalid"}
                onClick={() => check.mutate(configuration)}
              >
                {check.isPending ? "Testing…" : "Test model"}
              </Button>
            </div>
            <div className="setting-row">
              <div>
                <strong>Time allowed</strong>
                <p>A slower model needs longer. A suggestion that is late is dropped.</p>
              </div>
              <SecondsSelect
                label="Time allowed per message"
                options={secondsOptions(aiBudgetPresets, limits.aiBudget, values.aiBudgetSeconds)}
                value={values.aiBudgetSeconds}
                onChange={(aiBudgetSeconds) => app.update({ aiBudgetSeconds })}
              />
            </div>
          </>
        )}
      </div>
    </>
  );
}
