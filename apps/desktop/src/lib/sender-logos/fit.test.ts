import { expect, test } from "bun:test";
import { fitLogo } from "./fit";

type Pixel = [number, number, number, number];

/** A `size` by `size` image where `paint(x, y)` gives each pixel. */
function image(size: number, paint: (x: number, y: number) => Pixel) {
  const rgba = new Uint8ClampedArray(size * size * 4);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      rgba.set(paint(x, y), (y * size + x) * 4);
    }
  }
  return rgba;
}

const clear: Pixel = [0, 0, 0, 0];

test("a rounded dark square fills the tile and lends it its colour, so corners show no gap", () => {
  const dark: Pixel = [28, 28, 30, 255];
  const rgba = image(128, (x, y) => {
    const corner = Math.min(x, 127 - x) < 20 && Math.min(y, 127 - y) < 20;
    const rounded = corner && Math.hypot(Math.min(x, 127 - x) - 20, Math.min(y, 127 - y) - 20) > 20;
    return rounded ? clear : dark;
  });
  const fit = fitLogo(rgba, 128, 128);
  expect(fit?.background).toBe("#1c1c1e");
  expect(fit?.padding).toBe(0);
  expect(fit?.crop).toEqual({ x: 0, y: 0, width: 128, height: 128 });
});

test("transparent margins are cropped away", () => {
  const navy: Pixel = [35, 47, 62, 255];
  const rgba = image(128, (x, y) => (x >= 30 && x < 98 && y >= 40 && y < 88 ? navy : clear));
  const fit = fitLogo(rgba, 128, 128);
  expect(fit?.crop).toEqual({ x: 30, y: 40, width: 68, height: 48 });
  expect(fit?.background).toBe("#232f3e");
});

test("a dark mark on transparency is centred with a margin on a light tile", () => {
  const red: Pixel = [229, 9, 20, 255];
  // A narrow bar, nowhere near a full tile: its edge row is solid only where it is drawn.
  const rgba = image(128, (x, y) =>
    x >= 50 && x < 78 && y >= 20 && y < 108 && (x - 50) % 9 < 2 ? red : clear,
  );
  const fit = fitLogo(rgba, 128, 128);
  expect(fit?.background).toBe("#ffffff");
  expect(fit?.padding).toBeGreaterThan(0);
  expect(fit?.crop.height).toBe(88);
});

test("a mark with solid bars on both edges, like an N, is still a mark and not a full tile", () => {
  const red: Pixel = [229, 9, 20, 255];
  const rgba = image(128, (x, y) => {
    const inside = x >= 40 && x < 88 && y >= 20 && y < 108;
    const bar = x < 52 || x >= 76;
    const diagonal = Math.abs((x - 40) * (88 / 48) - (y - 20)) < 8;
    return inside && (bar || diagonal) ? red : clear;
  });
  const fit = fitLogo(rgba, 128, 128);
  expect(fit?.background).toBe("#ffffff");
  expect(fit?.padding).toBeGreaterThan(0);
});

test("a light mark on transparency gets a dark tile so it is not lost on white", () => {
  const white: Pixel = [255, 255, 255, 255];
  const rgba = image(128, (x, y) =>
    Math.hypot(x - 64, y - 64) < 30 && Math.hypot(x - 64, y - 64) > 20 ? white : clear,
  );
  expect(fitLogo(rgba, 128, 128)?.background).toBe("#1c1c1e");
});

test("an empty image has nothing to fit", () => {
  expect(
    fitLogo(
      image(16, () => clear),
      16,
      16,
    ),
  ).toBeNull();
  expect(
    fitLogo(
      image(16, () => [0, 0, 0, 10]),
      16,
      16,
    ),
  ).toBeNull();
});
