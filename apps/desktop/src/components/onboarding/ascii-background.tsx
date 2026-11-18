import { useEffect, useRef } from "react";
import { ASCII_RAMP, rampIndex, sampleField, smoothstep } from "../../lib/ascii-field";
import { motionAllowed } from "../../lib/motion";

const FONT_SIZE = 13;
const CELL_WIDTH = 8;
const CELL_HEIGHT = 16;
const FRAMES_PER_SECOND = 24;
/** Distance in pixels over which the pattern fades out toward each window edge. */
const EDGE_FADE_PX = 160;
/** Fraction of the field kept at the window center, where the content sits. */
const CENTER_DIMMING = 0.3;
/** Keeps the densest glyphs rare so the pattern stays a quiet gradient. */
const FIELD_STRENGTH = 0.8;
/**
 * The pattern is rebuilt only once the canvas has stopped changing size for this
 * long. While the window grows open it resizes on every frame, and rebuilding the
 * grid each time made both the animation and the window stutter. Waiting also holds
 * the pattern back until the window has settled, and it then fades in.
 */
const RESIZE_SETTLE_MS = 150;

/**
 * Animated ASCII gradient behind the onboarding content. Glyphs are drawn from a
 * pre-rendered atlas so each frame is plain `drawImage` calls, and the loop stops
 * entirely when motion is reduced or disabled in preferences. It is purely
 * decorative and ignores the pointer.
 */
export function AsciiBackground() {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    const context = canvas?.getContext("2d");
    if (!canvas || !context) {
      return;
    }

    const root = document.documentElement;
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
    const darkScheme = window.matchMedia("(prefers-color-scheme: dark)");

    let columns = 0;
    let rows = 0;
    let pixelRatio = 1;
    let centerMask = new Float32Array(0);
    let glyphAtlas: HTMLCanvasElement | null = null;
    let frameHandle = 0;
    let resizeTimer = 0;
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
      // The canvas inherits `color` from the theme, so glyphs follow light/dark.
      atlasContext.fillStyle = getComputedStyle(canvas).color;
      [...ASCII_RAMP].forEach((glyph, index) => {
        atlasContext.fillText(glyph, index * CELL_WIDTH + CELL_WIDTH / 2, CELL_HEIGHT / 2 + 1);
      });
      return atlas;
    };

    /**
     * Dims the middle of the window so text stays legible over the pattern, and
     * fades the pattern out toward the window borders.
     */
    const buildCenterMask = () => {
      const mask = new Float32Array(columns * rows);
      for (let row = 0; row < rows; row += 1) {
        for (let column = 0; column < columns; column += 1) {
          const horizontalOffset = (column / columns - 0.5) * 1.6;
          const verticalOffset = row / rows - 0.5;
          const distanceFromCenter = Math.hypot(horizontalOffset, verticalOffset);
          const centerDimming =
            CENTER_DIMMING + (1 - CENTER_DIMMING) * smoothstep(0.12, 0.62, distanceFromCenter);
          const distanceFromEdge = Math.min(
            column * CELL_WIDTH,
            (columns - 1 - column) * CELL_WIDTH,
            row * CELL_HEIGHT,
            (rows - 1 - row) * CELL_HEIGHT,
          );
          const edgeFade = smoothstep(0, EDGE_FADE_PX, distanceFromEdge);
          mask[row * columns + column] = centerDimming * edgeFade;
        }
      }
      return mask;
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
          const intensity = field * centerMask[row * columns + column] * FIELD_STRENGTH;
          const index = rampIndex(intensity, ASCII_RAMP.length);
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

    /** Starts or stops the loop to match the current motion preference. */
    const syncLoop = () => {
      cancelAnimationFrame(frameHandle);
      frameHandle = 0;
      if (motionAllowed()) {
        frameHandle = requestAnimationFrame(tick);
      } else {
        drawCurrentTime();
      }
    };

    const resize = () => {
      pixelRatio = window.devicePixelRatio || 1;
      const { clientWidth, clientHeight } = canvas;
      columns = Math.ceil(clientWidth / CELL_WIDTH);
      rows = Math.ceil(clientHeight / CELL_HEIGHT);
      canvas.width = columns * CELL_WIDTH * pixelRatio;
      canvas.height = rows * CELL_HEIGHT * pixelRatio;
      context.setTransform(pixelRatio, 0, 0, pixelRatio, 0, 0);
      centerMask = buildCenterMask();
      glyphAtlas = buildGlyphAtlas();
      syncLoop();
      canvas.dataset.ready = "true";
    };

    const resizeWhenSettled = () => {
      window.clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(resize, RESIZE_SETTLE_MS);
    };

    const refreshColors = () => {
      glyphAtlas = buildGlyphAtlas();
      syncLoop();
    };

    const sizeObserver = new ResizeObserver(resizeWhenSettled);
    sizeObserver.observe(canvas);
    // Theme and animation preferences are applied as root classes/attributes.
    const preferenceObserver = new MutationObserver(refreshColors);
    preferenceObserver.observe(root, {
      attributes: true,
      attributeFilter: ["class", "data-motion"],
    });
    darkScheme.addEventListener("change", refreshColors);
    reducedMotion.addEventListener("change", syncLoop);

    return () => {
      cancelAnimationFrame(frameHandle);
      window.clearTimeout(resizeTimer);
      sizeObserver.disconnect();
      preferenceObserver.disconnect();
      darkScheme.removeEventListener("change", refreshColors);
      reducedMotion.removeEventListener("change", syncLoop);
    };
  }, []);

  return (
    <div className="ascii-background" aria-hidden="true">
      <canvas ref={canvasRef} />
    </div>
  );
}
