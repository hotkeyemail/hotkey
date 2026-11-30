import { ASCII_RAMP, rampIndex, sampleField, smoothstep } from "@hotkey/ui/ascii-field";

const columns = 84;
const rows = 42;
const artwork = Array.from({ length: rows }, (_, row) =>
  Array.from({ length: columns }, (_, column) => {
    const center = Math.hypot((column / columns - 0.5) * 1.6, row / rows - 0.5);
    const edge = Math.min(column * 8, (columns - 1 - column) * 8, row * 16, (rows - 1 - row) * 16);
    const mask = (0.3 + 0.7 * smoothstep(0.12, 0.62, center)) * smoothstep(0, 160, edge);
    return ASCII_RAMP[
      rampIndex(sampleField(column * 8, row * 16, 0) * mask * 0.8, ASCII_RAMP.length)
    ];
  }).join(""),
).join("\n");

export function AsciiBackground() {
  return (
    <div
      className="grid h-40 place-items-center overflow-hidden bg-muted text-muted-foreground md:h-auto"
      aria-hidden="true"
    >
      <pre className="m-0 text-[7px] leading-[1.2] md:text-[clamp(5px,0.87vw,14px)] motion-safe:animate-[console-ascii-reveal_850ms_ease-out_both]">
        {artwork}
      </pre>
    </div>
  );
}
