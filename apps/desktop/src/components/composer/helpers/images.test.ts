import { describe, expect, test } from "bun:test";
import { Schema } from "@tiptap/pm/model";
import { NodeSelection } from "@tiptap/pm/state";
import {
  embeddedBytes,
  embeddedBytesIn,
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

  test("replacement counts only the images that will remain in the document", () => {
    const schema = new Schema({
      nodes: {
        doc: { content: "image+" },
        image: { attrs: { src: { default: "" } } },
        text: {},
      },
    });
    const first = schema.node("image", { src: "data:image/png;base64,YQ==" });
    const second = schema.node("image", { src: "data:image/png;base64,aGVsbG8=" });
    const document = schema.node("doc", null, [first, second]);
    expect(embeddedBytesIn(document)).toBe(6);
    expect(embeddedBytesIn(document, NodeSelection.create(document, 0))).toBe(5);
  });

  test("refuses unsupported, oversized and over-total images", () => {
    expect(imageRefusal([{ type: "image/png", size: 10 }], 0)).toBeNull();
    expect(imageRefusal([{ type: "image/svg+xml", size: 10 }], 0)).toContain("Only PNG");
    expect(imageRefusal([{ type: "image/png", size: maxImageBytes + 1 }], 0)).toContain("1 MB");
    expect(imageRefusal([{ type: "image/png", size: 10 }], maxImagesBytes)).toContain("3 MB");
  });
});
