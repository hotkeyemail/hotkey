import { describe, expect, mock, test } from "bun:test";
import { Schema } from "@tiptap/pm/model";
import { NodeSelection } from "@tiptap/pm/state";
import {
  embeddedBytes,
  embeddedBytesIn,
  imageRefusal,
  isEmbeddedImage,
  limitPastedImages,
  maxImageBytes,
  maxImagesBytes,
  prepareImageInsert,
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

  test("HTML paste removes images that exceed either limit and keeps those that fit", () => {
    function pastedImage(source: string) {
      return { getAttribute: () => source, remove: mock(() => {}) };
    }
    const oversizedPayload = "AAAA".repeat(Math.floor(maxImageBytes / 3) + 1);
    const tooLarge = pastedImage(`data:image/png;base64,${oversizedPayload}`);
    const first = pastedImage("data:image/png;base64,aGk=");
    const overTotal = pastedImage("data:image/png;base64,aGVsbG8=");
    const last = pastedImage("data:image/png;base64,YQ==");

    expect(limitPastedImages([tooLarge], 0, false)).toBe(true);
    expect(limitPastedImages([first, overTotal, last], maxImagesBytes - 3, false)).toBe(true);
    expect(tooLarge.remove).toHaveBeenCalledTimes(1);
    expect(first.remove).not.toHaveBeenCalled();
    expect(overTotal.remove).toHaveBeenCalledTimes(1);
    expect(last.remove).not.toHaveBeenCalled();
  });

  test("an image read rechecks the budget before insertion", async () => {
    const file = new File(["a"], "photo.png", { type: "image/png" });
    const read = Promise.withResolvers<string>();
    let usedBytes = maxImagesBytes - file.size;
    expect(imageRefusal([file], usedBytes)).toBeNull();

    const prepared = prepareImageInsert(
      [file],
      () => usedBytes,
      () => read.promise,
    );
    usedBytes = maxImagesBytes;
    read.resolve("data:image/png;base64,YQ==");

    expect(await prepared).toEqual({ refusal: imageRefusal([file], maxImagesBytes) });
  });
});
