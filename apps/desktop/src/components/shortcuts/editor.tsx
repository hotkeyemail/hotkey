import {
  Button,
  Dialog,
  Input,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Toggle,
} from "@hotkey/ui";
import { useBlocker } from "@tanstack/react-router";
import { useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { ShortcutOverrideRemoval } from "../../lib/shortcuts";
import {
  bindingProblem,
  type CommandId,
  type Config,
  catalog,
  configurationIssues,
  conflictsFor,
  effectiveBindings,
  eventStroke,
  formatBinding,
  isMac,
  missingValue,
  validateBindings,
} from "../../lib/shortcuts";
import { useShortcuts } from "./hooks/use-shortcuts";
import "./editor.css";

const presets = [
  { id: "superhuman", title: "Superhuman" },
  { id: "gmail", title: "Gmail" },
  { id: "outlook", title: "Outlook desktop (Mac)" },
] as const;
const clone = (config: Config): Config => structuredClone(config);
const displayBinding = (binding: string) => formatBinding(binding, isMac());
const commandTitle = (id: CommandId) => catalog.find((command) => command.id === id)?.title ?? id;

function sameConfig(left: Config, right: Config): boolean {
  if (
    left.version !== right.version ||
    left.preset !== right.preset ||
    left.singleKeys !== right.singleKeys
  ) {
    return false;
  }
  return presets.every(({ id }) => {
    const entries = Object.entries(left.overrides[id]);
    const rightOverrides = right.overrides[id];
    return (
      entries.length === Object.keys(rightOverrides).length &&
      entries.every(([command, bindings]) => {
        const other = rightOverrides[command as CommandId];
        return (
          other?.length === bindings.length &&
          bindings.every((binding, index) => binding === other[index])
        );
      })
    );
  });
}

export function ShortcutEditor() {
  const shortcuts = useShortcuts();
  const [draft, setDraft] = useState<Config>(() => clone(shortcuts.config));
  // What the draft was edited from. A save writes only what differs from it, so an edit made
  // outside the app in the meantime is kept even though this draft still holds the old value.
  const [baseline, setBaseline] = useState<Config>(() => clone(shortcuts.config));
  const [query, setQuery] = useState("");
  const searchId = useId();
  const [recording, setRecording] = useState<CommandId | null>(null);
  const [strokes, setStrokes] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState("");
  const [noticeError, setNoticeError] = useState(false);
  const removals = useRef(new Map<string, ShortcutOverrideRemoval>());
  const recorder = useRef<HTMLDivElement>(null);
  const dirty = !sameConfig(draft, baseline);
  if (!dirty && !sameConfig(baseline, shortcuts.config)) {
    // Nothing here is changed, so an edit taken in from outside becomes the starting point.
    setDraft(clone(shortcuts.config));
    setBaseline(clone(shortcuts.config));
  }
  const errors = configurationIssues(draft);
  const blocker = useBlocker({
    shouldBlockFn: () => dirty || busy,
    withResolver: true,
    enableBeforeUnload: dirty || busy,
  });
  const cancelLeave = () => {
    if (busy) {
      return;
    }
    blocker.reset?.();
  };
  const finishLeave = () => {
    if (blocker.status === "blocked") {
      blocker.proceed();
    }
  };
  const captured = strokes.join(" ");
  const captureProblem =
    recording && captured
      ? bindingProblem(
          captured,
          catalog.find((command) => command.id === recording) ?? missingValue(),
        )
      : null;
  const conflicts = recording && captured ? conflictsFor(draft, recording, captured) : [];
  const captureCandidate = (reassign = false) => {
    if (!recording || !captured) {
      return;
    }
    const next = clone(draft);
    if (reassign) {
      for (const conflict of conflicts) {
        next.overrides[next.preset][conflict] = effectiveBindings(next, conflict).filter(
          (binding) =>
            binding !== captured &&
            !binding.startsWith(`${captured} `) &&
            !captured.startsWith(`${binding} `),
        );
      }
    }
    next.overrides[next.preset][recording] = [
      ...new Set([...effectiveBindings(next, recording), captured]),
    ];
    const problems = validateBindings(next);
    if (problems.length) {
      setNoticeError(true);
      setNotice(problems.join(" "));
      return;
    }
    removals.current.delete(`${next.preset}:${recording}`);
    if (reassign) {
      for (const conflict of conflicts) {
        removals.current.delete(`${next.preset}:${conflict}`);
      }
    }
    setNoticeError(false);
    setDraft(next);
    setRecording(null);
    setStrokes([]);
    setNotice("Binding added. Save to apply your changes.");
  };
  useEffect(() => {
    if (!recording) {
      return;
    }
    recorder.current?.focus();
    const capture = (event: KeyboardEvent) => {
      if (event.key === "Tab") {
        return;
      }
      if (
        event.target instanceof HTMLElement &&
        event.target.closest("button") &&
        !event.metaKey &&
        !event.ctrlKey &&
        !event.altKey &&
        !event.shiftKey &&
        ["Enter", " "].includes(event.key)
      ) {
        return;
      }
      event.preventDefault();
      event.stopImmediatePropagation();
      if (event.key === "Escape") {
        setRecording(null);
        setStrokes([]);
        return;
      }
      if (event.isComposing || event.repeat) {
        return;
      }
      const stroke = eventStroke(event, isMac());
      if (stroke) {
        setStrokes((previous) => (previous.length < 4 ? [...previous, stroke] : previous));
      }
    };
    window.addEventListener("keydown", capture, true);
    return () => window.removeEventListener("keydown", capture, true);
  }, [recording]);
  /**
   * Asks Rust to delete an override from the file, but only one the baseline has. A removal
   * for an override that was never saved would later delete the same key if an outside edit
   * adds it.
   */
  const queueRemoval = (preset: Config["preset"], command: CommandId) => {
    const key = `${preset}:${command}`;
    if (baseline.overrides[preset][command] === undefined) {
      removals.current.delete(key);
    } else {
      removals.current.set(key, { preset, command });
    }
  };
  const changeBinding = (id: CommandId, bindings: string[] | undefined) => {
    setDraft((previous) => {
      const next = clone(previous);
      if (bindings === undefined) {
        delete next.overrides[next.preset][id];
        queueRemoval(next.preset, id);
      } else {
        next.overrides[next.preset][id] = bindings;
        removals.current.delete(`${next.preset}:${id}`);
      }
      return next;
    });
    setNotice("");
  };
  const save = async () => {
    if (busy || errors.length || recording) {
      return false;
    }
    setBusy(true);
    setNotice("");
    setNoticeError(false);
    try {
      const saved = await shortcuts.save(draft, baseline, [...removals.current.values()]);
      if (saved) {
        setDraft(saved);
        setBaseline(clone(saved));
        removals.current.clear();
        setNotice("Shortcuts saved on this device.");
      }
      return saved;
    } catch {
      setNoticeError(true);
      setNotice("Could not save shortcuts. Your changes are still here; try again.");
      return false;
    } finally {
      setBusy(false);
    }
  };
  let statusMessage = "Shortcuts are up to date.";
  if (dirty) {
    statusMessage = "Unsaved shortcut changes. Save to apply them.";
  }
  const visible = catalog.filter((command) =>
    `${command.title} ${command.contexts.join(" ")}`.toLowerCase().includes(query.toLowerCase()),
  );
  return (
    <div className="shortcut-editor" aria-busy={busy}>
      <p className="fine-print">Changes are saved only when you choose Save shortcuts.</p>
      {createPortal(
        <Dialog
          open={blocker.status === "blocked"}
          title="Unsaved shortcut changes"
          onClose={cancelLeave}
          className="shortcut-leave-dialog"
        >
          <div className="shortcut-leave-content">
            <p>Your shortcut changes have not been saved. Save them before leaving?</p>
            {errors.length > 0 && (
              <p role="alert">Resolve shortcut conflicts before saving, or discard your changes.</p>
            )}
            {shortcuts.issues.map((issue) => (
              <p role="alert" key={issue}>
                {issue}
              </p>
            ))}
            <div className="shortcut-editor-actions">
              <Button variant="outline" disabled={busy} onClick={cancelLeave}>
                Keep editing
              </Button>
              <Button variant="outline" disabled={busy} onClick={finishLeave}>
                Discard and leave
              </Button>
              <Button
                disabled={busy || errors.length > 0 || !!recording}
                onClick={() =>
                  void save().then((saved) => {
                    if (saved) {
                      finishLeave();
                    }
                  })
                }
              >
                {busy ? "Saving…" : "Save and leave"}
              </Button>
            </div>
          </div>
        </Dialog>,
        document.body,
      )}
      <div className="settings-group">
        <h3>Keyboard preset</h3>
        <div className="setting-row">
          <div>
            <strong>Use familiar shortcuts</strong>
            <p>
              Applies to every account on this device. Each preset keeps its own custom bindings.
            </p>
          </div>
          <Select
            items={presets.map((preset) => ({ value: preset.id, label: preset.title }))}
            disabled={busy || !!recording}
            value={draft.preset}
            onValueChange={(value) => {
              if (value !== null) {
                setDraft((previous) => ({ ...previous, preset: value }));
                setNotice("");
              }
            }}
          >
            <SelectTrigger aria-label="Keyboard preset">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {presets.map((preset) => (
                <SelectItem key={preset.id} value={preset.id}>
                  {preset.title}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
        <div className="setting-row">
          <div>
            <strong>Single-character shortcuts</strong>
            <p>
              Includes letter sequences. Modified shortcuts and focused list navigation remain
              available when disabled.
            </p>
          </div>
          <fieldset className="shortcut-toggle" disabled={busy || !!recording}>
            <Toggle
              label="Single-character shortcuts"
              checked={draft.singleKeys}
              onChange={(value) => {
                setDraft((previous) => ({ ...previous, singleKeys: value }));
                setNotice("");
              }}
            />
          </fieldset>
        </div>
        <p className="fine-print">
          Familiar bindings for Hotkey’s supported workflows. Native editing and system shortcuts
          are protected; some bindings differ from the original products.
        </p>
      </div>
      <div className="shortcut-editor-toolbar">
        <div className="shortcut-search">
          <label htmlFor={searchId}>Find a command</label>
          <Input
            id={searchId}
            type="search"
            disabled={!!recording}
            placeholder="Search commands or contexts…"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          />
        </div>
        <Button
          variant="outline"
          size="sm"
          disabled={busy || !!recording}
          onClick={() => {
            setDraft((previous) => {
              const next = clone(previous);
              for (const command of Object.keys(next.overrides[next.preset]) as CommandId[]) {
                queueRemoval(next.preset, command);
              }
              next.overrides[next.preset] = {};
              return next;
            });
            setNotice("Preset defaults restored. Save to apply your changes.");
          }}
        >
          Reset this preset
        </Button>
      </div>
      {recording && (
        <div
          role="toolbar"
          className="shortcut-recorder"
          tabIndex={-1}
          ref={recorder}
          data-shortcut-recording="true"
          data-shortcut-recorder
          aria-label={`Recording shortcut for ${commandTitle(recording)}`}
        >
          <strong>Record: {commandTitle(recording)}</strong>
          <p>
            Press a combination, or press keys in sequence. Escape cancels. Tab moves between
            controls.
          </p>
          <output aria-live="polite">
            {captured ? displayBinding(captured) : "Waiting for keys…"}
          </output>
          {captureProblem && <p role="alert">{captureProblem}</p>}
          {conflicts.length > 0 && (
            <p role="alert">
              Conflicts with {conflicts.map(commandTitle).join(", ")}. Reassigning removes the
              conflicting bindings from those commands.
            </p>
          )}
          <div className="shortcut-editor-actions">
            <Button
              variant="outline"
              size="sm"
              disabled={!captured || conflicts.length > 0 || !!captureProblem}
              onClick={() => captureCandidate()}
            >
              Use shortcut
            </Button>
            {conflicts.length > 0 && (
              <Button
                variant="outline"
                size="sm"
                disabled={!!captureProblem}
                onClick={() => captureCandidate(true)}
              >
                Reassign shortcut
              </Button>
            )}
            <Button variant="ghost" size="sm" onClick={() => setStrokes([])}>
              Clear recording
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => {
                setRecording(null);
                setStrokes([]);
              }}
            >
              Cancel
            </Button>
          </div>
        </div>
      )}
      <div className="shortcut-command-list">
        {visible.map((command) => {
          const bindings = effectiveBindings(draft, command.id);
          const customized = Object.hasOwn(draft.overrides[draft.preset], command.id);
          return (
            <div className="shortcut-command" key={command.id}>
              <div className="shortcut-command-heading">
                <div>
                  <strong>{command.title}</strong>
                  <p>
                    {command.contexts.join(" · ")}
                    {customized ? " · Customized" : ""}
                  </p>
                  {command.unavailable && <p>{command.unavailable}</p>}
                </div>
                <div className="shortcut-editor-actions">
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={busy || !!recording || bindings.length >= 8}
                    data-shortcut-recorder
                    onClick={() => {
                      setRecording(command.id);
                      setStrokes([]);
                      setNotice("");
                    }}
                  >
                    Record
                  </Button>
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={!customized || busy || !!recording}
                    onClick={() => changeBinding(command.id, undefined)}
                  >
                    Reset
                  </Button>
                </div>
              </div>
              <div className="shortcut-bindings">
                {bindings.length ? (
                  bindings.map((binding) => (
                    <span className="shortcut-binding" key={binding}>
                      <kbd>{displayBinding(binding)}</kbd>
                      <button
                        type="button"
                        aria-label={`Remove ${displayBinding(binding)} from ${command.title}`}
                        disabled={busy || !!recording}
                        onClick={() =>
                          changeBinding(
                            command.id,
                            bindings.filter((item) => item !== binding),
                          )
                        }
                      >
                        ×
                      </button>
                    </span>
                  ))
                ) : (
                  <span className="muted">No binding</span>
                )}
              </div>
            </div>
          );
        })}
        {!visible.length && <p className="fine-print">No matching commands.</p>}
      </div>
      {errors.length > 0 && (
        <div className="shortcut-editor-errors" role="alert">
          {errors.map((error) => (
            <p key={error}>{error}</p>
          ))}
        </div>
      )}
      {shortcuts.issues.length > 0 && (
        <div className="shortcut-editor-errors" role="alert">
          {shortcuts.issues.map((issue) => (
            <p key={issue}>{issue}</p>
          ))}
        </div>
      )}
      <div className={`shortcut-save ${dirty ? "has-changes" : ""}`}>
        <p className={noticeError && notice ? "shortcut-error" : ""} role="status">
          {notice || statusMessage}
        </p>
        <div className="shortcut-editor-actions">
          <Button
            variant="ghost"
            disabled={!dirty || busy || !!recording}
            onClick={() => {
              setDraft(clone(shortcuts.config));
              setBaseline(clone(shortcuts.config));
              // Removals belong to the changes being discarded; a later save must not apply them.
              removals.current.clear();
              setNotice("Changes discarded.");
            }}
          >
            Discard
          </Button>
          <Button
            disabled={!dirty || busy || errors.length > 0 || !!recording}
            onClick={() => void save()}
          >
            {busy ? "Saving…" : "Save shortcuts"}
          </Button>
        </div>
      </div>
    </div>
  );
}
