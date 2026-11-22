import { fitLogo } from "./fit";

/** The tile is drawn at twice its 32 by 34 CSS pixels so it stays sharp on dense screens. */
const TILE_WIDTH = 64;
const TILE_HEIGHT = 68;

/** A logo laid out for the avatar tile. */
export type FittedLogo = {
  /** A `data:image/png` URL of the finished tile image. */
  url: string;
  /** The tile colour, so the tile behind the image matches. */
  background: string;
};

/**
 * Draws `source` (a PNG data URL) into the tile: cropped to what is visible and placed as
 * [`fitLogo`] decides. Needs a browser; throws where there is no canvas.
 */
export async function renderFittedLogo(source: string): Promise<FittedLogo> {
  const image = new Image();
  image.src = source;
  await image.decode();
  const measure = document.createElement("canvas");
  measure.width = image.naturalWidth;
  measure.height = image.naturalHeight;
  const measureContext = measure.getContext("2d", { willReadFrequently: true });
  if (!measureContext) {
    throw new Error("no canvas");
  }
  measureContext.drawImage(image, 0, 0);
  const pixels = measureContext.getImageData(0, 0, measure.width, measure.height);
  const fit = fitLogo(pixels.data, pixels.width, pixels.height);
  if (fit === null) {
    throw new Error("empty logo");
  }

  const tile = document.createElement("canvas");
  tile.width = TILE_WIDTH;
  tile.height = TILE_HEIGHT;
  const context = tile.getContext("2d");
  if (!context) {
    throw new Error("no canvas");
  }
  context.fillStyle = fit.background;
  context.fillRect(0, 0, TILE_WIDTH, TILE_HEIGHT);
  const margin = Math.round(Math.min(TILE_WIDTH, TILE_HEIGHT) * fit.padding);
  const room = { width: TILE_WIDTH - 2 * margin, height: TILE_HEIGHT - 2 * margin };
  const scale = Math.min(room.width / fit.crop.width, room.height / fit.crop.height);
  const width = fit.crop.width * scale;
  const height = fit.crop.height * scale;
  context.imageSmoothingQuality = "high";
  context.drawImage(
    image,
    fit.crop.x,
    fit.crop.y,
    fit.crop.width,
    fit.crop.height,
    (TILE_WIDTH - width) / 2,
    (TILE_HEIGHT - height) / 2,
    width,
    height,
  );
  return { url: tile.toDataURL("image/png"), background: fit.background };
}
