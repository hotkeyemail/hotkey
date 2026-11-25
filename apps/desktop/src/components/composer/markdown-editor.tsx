import { Compartment, EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { useEffect, useRef, useState } from "react";
import {
  type FormattingCommandId,
  formattingCommandIds,
  formattingCommands,
  markdownEditorExtensions,
} from "../../lib/markdown-editor";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";

type MarkdownEditorProps = {
  /** The text the editor starts with. Later changes to this prop are ignored. */
  initialSource: string;
  disabled: boolean;
  onChange: (source: string) => void;
};

/**
 * Markdown source editor for the composer. The editor owns its text while it is open
 * and reports every edit; the caller's copy is an unacknowledged buffer, as before.
 */
export function MarkdownEditor({ initialSource, disabled, onChange }: MarkdownEditorProps) {
  const { register } = useShortcuts();
  const host = useRef<HTMLDivElement>(null);
  const [view, setView] = useState<EditorView | null>(null);
  const [editability] = useState(() => new Compartment());
  // Snapshot so a changed prop can never rebuild the editor and discard what was typed.
  const [startingSource] = useState(initialSource);
  // The editor is created once; this keeps it calling the latest handler.
  const latestOnChange = useRef(onChange);
  latestOnChange.current = onChange;

  useEffect(() => {
    if (!host.current) {
      return;
    }
    const editorView = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: startingSource,
        extensions: [
          markdownEditorExtensions({
            label: "Message body",
            placeholderText: "Write something thoughtful…",
            onChange: (source) => latestOnChange.current(source),
          }),
          editability.of([]),
        ],
      }),
    });
    setView(editorView);
    return () => {
      editorView.destroy();
      setView(null);
    };
  }, [startingSource, editability]);

  useEffect(() => {
    view?.dispatch({ effects: editability.reconfigure(EditorView.editable.of(!disabled)) });
  }, [view, disabled, editability]);

  useEffect(() => {
    if (!view) {
      return;
    }
    const unregisterCommands = formattingCommandIds.map((id) =>
      register(id, { run: () => runFormattingCommand(view, id) }),
    );
    return () => {
      for (const unregister of unregisterCommands) {
        unregister();
      }
    };
  }, [view, register]);

  return <div ref={host} className="compose-editor" />;
}

function runFormattingCommand(view: EditorView, id: FormattingCommandId): void {
  formattingCommands[id](view);
  view.focus();
}
