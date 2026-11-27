export function ComposerPaperclipIcon() {
  return (
    <svg
      width="16"
      height="16"
      viewBox="0 0 16 16"
      aria-hidden="true"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.35"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d="m6 9.7 4.5-4.5a1.4 1.4 0 0 1 2 2l-5.3 5.3a2.65 2.65 0 0 1-3.75-3.75l5.4-5.4" />
    </svg>
  );
}

export function ComposerLinkIcon() {
  return (
    <svg
      width="16"
      height="16"
      viewBox="0 0 16 16"
      aria-hidden="true"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.35"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d="m6.1 9.9 3.8-3.8M6.4 11.4l-1 1a2.3 2.3 0 0 1-3.3-3.3l2.5-2.5a2.3 2.3 0 0 1 3.3 0m1.7-2 1-1a2.3 2.3 0 0 1 3.3 3.3l-2.5 2.5a2.3 2.3 0 0 1-3.3 0" />
    </svg>
  );
}

const glyphs = {
  codeBlock: "M2.5 3h11v10h-11zM6.2 6 4.5 8l1.7 2M9.8 6l1.7 2-1.7 2",
  divider: "M2 8h12M5 4h6M5 12h6",
  table: "M2.5 3h11v10h-11zM2.5 6.5h11M2.5 9.8h11M6.2 6.5V13M9.8 6.5V13",
  image: "M2.5 3h11v10h-11zM2.5 11l3.2-3.2 2.6 2.6 2-2 3.2 3.2M10.5 5.8h.01",
  webImage:
    "M8 2.2a5.8 5.8 0 1 0 0 11.6A5.8 5.8 0 0 0 8 2.2M2.4 8h11.2M8 2.3c-3.2 3.4-3.2 8 0 11.4m0-11.4c3.2 3.4 3.2 8 0 11.4",
  alignLeft: "M2.5 4h11M2.5 8h7M2.5 12h9",
  alignCenter: "M2.5 4h11M4.5 8h7M3.5 12h9",
  alignRight: "M2.5 4h11M6.5 8h7M4.5 12h9",
  textColor: "M4.5 10.5 8 2.5l3.5 8M5.8 7.8h4.4",
  fill: "m3 8.5 4.8-4.8 4.5 4.5-4.8 4.8zM6 2l1.8 1.8M13.2 10.5v.8",
  clear: "M4 3.5h9M9.5 3.5l-3 9M3 9.5l4 4m0-4-4 4",
  chevron: "m4.5 6.5 3.5 3.5 3.5-3.5",
  rowAbove: "M2.5 8.5h11v5h-11zM2.5 11h11M8 1.8v4.4M5.8 4h4.4",
  rowBelow: "M2.5 2.5h11v5h-11zM2.5 5h11M8 9.8v4.4M5.8 12h4.4",
  columnLeft: "M8.5 2.5h5v11h-5zM11 2.5v11M1.8 8h4.4M4 5.8v4.4",
  columnRight: "M2.5 2.5h5v11h-5zM5 2.5v11M9.8 8h4.4M12 5.8v4.4",
  deleteRow: "M2.5 3h11v4.5h-11zM6 10l4 4m0-4-4 4",
  deleteColumn: "M3 2.5h4.5v11H3zM10 6l4 4m0-4-4 4",
  headerRow: "M2.5 3h11v10h-11zM2.5 6.5h11M4.5 4.8h7",
  deleteTable: "M3 4.5h10M6 4.5V3h4v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5M6.8 7v3.5M9.2 7v3.5",
} as const;

export type ComposerGlyph = keyof typeof glyphs;

export function ComposerIcon({ name }: { name: ComposerGlyph }) {
  return (
    <svg
      width="16"
      height="16"
      viewBox="0 0 16 16"
      aria-hidden="true"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.35"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d={glyphs[name]} />
    </svg>
  );
}
