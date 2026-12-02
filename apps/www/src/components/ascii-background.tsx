import { ASCII_RAMP, rampIndex, sampleField, smoothstep } from "@hotkey/ui/ascii-field";
import { useEffect, useRef } from "react";

const FONT_SIZE = 13;
const CELL_WIDTH = 8;
const CELL_HEIGHT = 16;
const FRAMES_PER_SECOND = 24;
const EDGE_FADE_PX = 160;
const CENTER_DIMMING = 0.05;
const FIELD_STRENGTH = 0.7;

export function AsciiBackground() {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    const context = canvas?.getContext("2d");
    if (!canvas || !context) {
      return;
    }

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
    const darkScheme = window.matchMedia("(prefers-color-scheme: dark)");

    let columns = 0;
    let rows = 0;
    let pixelRatio = 1;
    let mask = new Float32Array(0);
    let glyphAtlas: HTMLCanvasElement | null = null;
    let frameHandle = 0;
    let lastFrameTime = 0;
    const startTime = performance.now();

    const buildGlyphAtlas = () => {
      const atlas = document.createElement("canvas");
      atlas.width = ASCII_RAMP.length * CELL_WIDTH * pixelRatio;
      atlas.height = CELL_HEIGHT * pixelRatio;
      const atlasContext = atlas.getContext("2d");
      if (!atlasContext) {
        return null;
      }
      atlasContext.scale(pixelRatio, pixelRatio);
      atlasContext.font = `500 ${FONT_SIZE}px CommitMono, Menlo, monospace`;
      atlasContext.textAlign = "center";
      atlasContext.textBaseline = "middle";
      atlasContext.fillStyle = getComputedStyle(canvas).color;
      [...ASCII_RAMP].forEach((glyph, index) => {
        atlasContext.fillText(glyph, index * CELL_WIDTH + CELL_WIDTH / 2, CELL_HEIGHT / 2 + 1);
      });
      return atlas;
    };

    const buildMask = () => {
      const next = new Float32Array(columns * rows);
      for (let row = 0; row < rows; row += 1) {
        for (let column = 0; column < columns; column += 1) {
          const distanceFromCenter = Math.hypot((column / columns - 0.5) * 1.6, row / rows - 0.5);
          const centerDimming =
            CENTER_DIMMING + (1 - CENTER_DIMMING) * smoothstep(0.1, 0.75, distanceFromCenter);
          const distanceFromEdge = Math.min(
            column * CELL_WIDTH,
            (columns - 1 - column) * CELL_WIDTH,
            row * CELL_HEIGHT,
            (rows - 1 - row) * CELL_HEIGHT,
          );
          next[row * columns + column] =
            centerDimming * smoothstep(0, EDGE_FADE_PX, distanceFromEdge);
        }
      }
      return next;
    };

    const drawFrame = (seconds: number) => {
      if (!glyphAtlas) {
        return;
      }
      context.clearRect(0, 0, columns * CELL_WIDTH, rows * CELL_HEIGHT);
      const glyphWidth = CELL_WIDTH * pixelRatio;
      const glyphHeight = CELL_HEIGHT * pixelRatio;
      for (let row = 0; row < rows; row += 1) {
        for (let column = 0; column < columns; column += 1) {
          const field = sampleField(column * CELL_WIDTH, row * CELL_HEIGHT, seconds);
          const index = rampIndex(
            field * mask[row * columns + column] * FIELD_STRENGTH,
            ASCII_RAMP.length,
          );
          if (index === 0) {
            continue;
          }
          context.globalAlpha = 0.18 + 0.82 * (index / (ASCII_RAMP.length - 1));
          context.drawImage(
            glyphAtlas,
            index * glyphWidth,
            0,
            glyphWidth,
            glyphHeight,
            column * CELL_WIDTH,
            row * CELL_HEIGHT,
            CELL_WIDTH,
            CELL_HEIGHT,
          );
        }
      }
      context.globalAlpha = 1;
    };

    const drawCurrentTime = () => drawFrame((performance.now() - startTime) / 1000);

    const tick = (now: number) => {
      frameHandle = requestAnimationFrame(tick);
      if (now - lastFrameTime < 1000 / FRAMES_PER_SECOND) {
        return;
      }
      lastFrameTime = now;
      drawCurrentTime();
    };

    const syncLoop = () => {
      cancelAnimationFrame(frameHandle);
      frameHandle = 0;
      if (reducedMotion.matches) {
        drawCurrentTime();
      } else {
        frameHandle = requestAnimationFrame(tick);
      }
    };

    const resize = () => {
      pixelRatio = window.devicePixelRatio || 1;
      columns = Math.ceil(canvas.clientWidth / CELL_WIDTH);
      rows = Math.ceil(canvas.clientHeight / CELL_HEIGHT);
      canvas.width = columns * CELL_WIDTH * pixelRatio;
      canvas.height = rows * CELL_HEIGHT * pixelRatio;
      context.setTransform(pixelRatio, 0, 0, pixelRatio, 0, 0);
      mask = buildMask();
      glyphAtlas = buildGlyphAtlas();
      drawCurrentTime();
      syncLoop();
      canvas.dataset.ready = "true";
    };

    const refreshColors = () => {
      glyphAtlas = buildGlyphAtlas();
      syncLoop();
    };

    const sizeObserver = new ResizeObserver(resize);
    sizeObserver.observe(canvas);
    darkScheme.addEventListener("change", refreshColors);
    reducedMotion.addEventListener("change", syncLoop);

    return () => {
      cancelAnimationFrame(frameHandle);
      sizeObserver.disconnect();
      darkScheme.removeEventListener("change", refreshColors);
      reducedMotion.removeEventListener("change", syncLoop);
    };
  }, []);

  return (
    <div className="absolute inset-0 text-muted-foreground opacity-70" aria-hidden="true">
      <canvas
        ref={canvasRef}
        className="block size-full opacity-0 transition-opacity duration-700 data-[ready=true]:opacity-100"
      />
    </div>
  );
}
