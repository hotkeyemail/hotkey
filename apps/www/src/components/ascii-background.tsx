import { ASCII_RAMP, rampIndex, sampleField, smoothstep } from "@hotkey/ui/ascii-field";

const columns = 160;
const rows = 60;
const cellWidth = 8;
const cellHeight = 16;
const edgeFadePixels = 160;
const centerDimming = 0.05;
const fieldStrength = 0.7;
const glyphWidthEm = 0.6;
const lineHeightEm = 1.2;

const artwork = Array.from({ length: rows }, (_, row) =>
  Array.from({ length: columns }, (_, column) => {
    const center = Math.hypot((column / columns - 0.5) * 1.6, row / rows - 0.5);
    const edge = Math.min(
      column * cellWidth,
      (columns - 1 - column) * cellWidth,
      row * cellHeight,
      (rows - 1 - row) * cellHeight,
    );
    const mask =
      (centerDimming + (1 - centerDimming) * smoothstep(0.1, 0.75, center)) *
      smoothstep(0, edgeFadePixels, edge);
    return ASCII_RAMP[
      rampIndex(
        sampleField(column * cellWidth, row * cellHeight, 0) * mask * fieldStrength,
        ASCII_RAMP.length,
      )
    ];
  }).join(""),
).join("\n");

const coverFontSize = `max(calc(100cqw / ${columns * glyphWidthEm}), calc(100cqh / ${rows * lineHeightEm}))`;

export function AsciiBackground() {
  return (
    <div
      className="absolute inset-0 grid place-items-center overflow-hidden text-muted-foreground opacity-70 [container-type:size]"
      aria-hidden="true"
    >
      <pre
        className="m-0 font-mono motion-safe:animate-[www-ascii-reveal_850ms_ease-out_both]"
        style={{ fontSize: coverFontSize, lineHeight: lineHeightEm }}
      >
        {artwork}
      </pre>
    </div>
  );
}
