import { describe, expect, test } from "bun:test";
import {
  embeddedBytes,
  imageRefusal,
  isEmbeddedImage,
  maxImageBytes,
  maxImagesBytes,
  webImageUrl,
} from "./images";

describe("composer images", () => {
  test("embeds only raster data URLs", () => {
    expect(isEmbeddedImage("data:image/png;base64,aGVsbG8=")).toBe(true);
    expect(isEmbeddedImage("data:image/svg+xml;base64,aGVsbG8=")).toBe(false);
    expect(isEmbeddedImage("https://example.test/a.png")).toBe(false);
    expect(embeddedBytes("data:image/png;base64,aGVsbG8=")).toBe(5);
  });

  test("links only HTTPS web images", () => {
    expect(webImageUrl("https://example.test/a.png")).toBe("https://example.test/a.png");
    expect(webImageUrl("http://example.test/a.png")).toBeNull();
    expect(webImageUrl("javascript:alert(1)")).toBeNull();
    expect(webImageUrl("not a link")).toBeNull();
  });

  test("refuses unsupported, oversized and over-total images", () => {
    expect(imageRefusal([{ type: "image/png", size: 10 }], 0)).toBeNull();
    expect(imageRefusal([{ type: "image/svg+xml", size: 10 }], 0)).toContain("Only PNG");
    expect(imageRefusal([{ type: "image/png", size: maxImageBytes + 1 }], 0)).toContain("1 MB");
    expect(imageRefusal([{ type: "image/png", size: 10 }], maxImagesBytes)).toContain("3 MB");
  });
});
