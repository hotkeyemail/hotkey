import { type ReactNode, type RefObject, useEffect, useId, useRef } from "react";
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
  const ownedRef = useRef<HTMLDialogElement>(null);
  const ref = dialogRef ?? ownedRef;
  const titleId = useId();
  const returnFocus = useRef<HTMLElement | null>(null);

  useEffect(() => {
    return () => {
      if (returnFocus.current?.isConnected) {
        returnFocus.current.focus();
      }
    };
  }, []);

  // biome-ignore lint/correctness/useExhaustiveDependencies: This dependency intentionally triggers a reset or reload when the owning UI context changes.
  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) {
      return;
    }
    if (open) {
      if (!dialog.open) {
        returnFocus.current =
          document.activeElement instanceof HTMLElement ? document.activeElement : null;
        dialog.showModal();
      }
      dialog.querySelector<HTMLInputElement>("input")?.focus();
    } else {
      dialog.close();
    }
  }, [open, title]);

  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: Keyboard dismissal is handled by the native dialog cancel event or the focused listbox owner.
    <dialog
      ref={ref}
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
