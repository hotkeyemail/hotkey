import { eventStroke, isMac } from "../../../lib/shortcuts";
import type { KeyPress } from "./command-runtime";

const menu = "[data-slot=select-trigger],[data-slot=select-content]";
const field =
  'input,textarea,select,[contenteditable]:not([contenteditable="false"]),[role="textbox"]';
const control = 'button,a,select,input,textarea,[role="button"]';

function elementOf({ target }: Event): HTMLElement | null {
  return target instanceof HTMLElement ? target : null;
}

function areaOf(element: HTMLElement | null): KeyPress["area"] {
  if (element?.closest(".inbox-list")) {
    return "list";
  }
  return element?.closest(".reader") ? "reader" : null;
}

function claimOf(event: KeyboardEvent, element: HTMLElement | null): KeyPress["claimedBy"] {
  if (event.defaultPrevented) {
    return "handled";
  }
  if (event.isComposing || event.keyCode === 229) {
    return "composition";
  }
  if (document.querySelector('[data-shortcut-recording="true"]')) {
    return "recording";
  }
  if (element?.closest(menu)) {
    return "menu";
  }
  const modified = event.metaKey || event.ctrlKey || event.altKey || event.shiftKey;
  return event.key === "Enter" && !modified && element?.closest(control) ? "control" : null;
}

/** The part of the mail screen that took focus, or null for a dialog and anywhere else. */
export function focusedArea(event: FocusEvent): KeyPress["area"] {
  const element = elementOf(event);
  return element?.closest("dialog") ? null : areaOf(element);
}

export function readKeyPress(event: KeyboardEvent): KeyPress {
  const element = elementOf(event);
  return {
    stroke: eventStroke(event, isMac()),
    modifier: ["Shift", "Control", "Meta", "Alt"].includes(event.key),
    repeat: event.repeat,
    area: areaOf(element),
    inDialog: !!element?.closest("dialog[open]"),
    editing: !!element?.closest(field),
    claimedBy: claimOf(event, element),
  };
}
