import { type ReactNode, type RefObject, useCallback, useId } from "react";
import { CloseIcon } from "../../icons/close";
import { Button } from "../button";

export type DialogProps = {
  open: boolean;
  dialogRef?: RefObject<HTMLDialogElement | null>;
  title: string;
  titleIcon?: ReactNode;
  hideHeader?: boolean;
  closeHint?: ReactNode;
  onClose: () => void;
  className?: string;
  children: ReactNode;
};

/** Native modal with focus containment/return, dismissal, and initial input focus. */
export function Dialog({
  open,
  dialogRef,
  title,
  titleIcon,
  hideHeader = false,
  closeHint,
  onClose,
  className = "",
  children,
}: DialogProps) {
  const titleId = useId();
  const attachDialog = useCallback(
    (dialog: HTMLDialogElement | null) => {
      if (!dialog) {
        return;
      }
      if (dialogRef) {
        dialogRef.current = dialog;
      }
      if (open) {
        const autofocus = dialog.querySelector<HTMLElement>("[autofocus]");
        const input = autofocus
          ? null
          : dialog.querySelector<HTMLInputElement>("input:not(:disabled)");
        input?.setAttribute("autofocus", "");
        try {
          dialog.showModal();
        } finally {
          input?.removeAttribute("autofocus");
        }
      }
      return () => {
        dialog.close();
        if (dialogRef) {
          dialogRef.current = null;
        }
      };
    },
    [dialogRef, open],
  );

  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: Keyboard dismissal is handled by the native dialog cancel event or the focused listbox owner.
    <dialog
      ref={attachDialog}
      data-slot="dialog-content"
      aria-labelledby={hideHeader ? undefined : titleId}
      aria-label={hideHeader ? title : undefined}
      className={`app-dialog ${className}`}
      onCancel={(event) => {
        // The controller may need to finish or reject an asynchronous close, so the
        // browser does not close the dialog itself. There is deliberately no native
        // `close` listener: closing is driven by `open`, and the owner already knows
        // when it flipped it, so a `close` handler would only report `onClose` twice.
        event.preventDefault();
        onClose();
      }}
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      {!hideHeader && (
        <div className="dialog-top" data-slot="dialog-header">
          <span id={titleId} className={titleIcon ? "dialog-title-with-icon" : undefined}>
            {titleIcon}
            {title}
          </span>
          <Button
            variant="ghost"
            size={closeHint ? "sm" : "icon-sm"}
            aria-label="Close dialog"
            onClick={onClose}
          >
            {closeHint ?? <CloseIcon />}
          </Button>
        </div>
      )}
      {children}
    </dialog>
  );
}
