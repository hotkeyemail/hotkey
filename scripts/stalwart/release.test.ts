import { describe, expect, test } from "bun:test";
import { assetFor, downloadUrl, STALWART_VERSION, verifySha256 } from "./release";

describe("stalwart release pins", () => {
  test("selects the pinned build for each supported platform", () => {
    expect(assetFor("darwin", "arm64").target).toBe("aarch64-apple-darwin");
    expect(assetFor("linux", "x64").target).toBe("x86_64-unknown-linux-gnu");
  });

  test("refuses a platform without a pinned build", () => {
    expect(() => assetFor("win32", "x64")).toThrow("No pinned Stalwart");
  });

  test("downloads from the tagged GitHub release", () => {
    expect(downloadUrl(assetFor("linux", "x64"))).toBe(
      `https://github.com/stalwartlabs/stalwart/releases/download/v${STALWART_VERSION}/stalwart-x86_64-unknown-linux-gnu.tar.gz`,
    );
  });

  test("rejects an archive whose checksum differs", () => {
    expect(() => verifySha256(new TextEncoder().encode("tampered"), "0".repeat(64))).toThrow(
      "checksum mismatch",
    );
  });

  test("accepts a matching checksum", () => {
    const bytes = new TextEncoder().encode("abc");
    const expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    expect(() => verifySha256(bytes, expected)).not.toThrow();
  });
});
