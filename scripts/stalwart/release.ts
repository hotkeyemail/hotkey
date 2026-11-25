import { createHash } from "node:crypto";

export const STALWART_VERSION = "1.2.0";

export interface StalwartAsset {
  readonly target: string;
  readonly sha256: string;
}

const ASSETS: Readonly<Record<string, StalwartAsset>> = {
  "darwin-arm64": {
    target: "aarch64-apple-darwin",
    sha256: "7c06bbdff6d3e9ee83d31a2d9ceb21f6dd69173970c57a84870740b326491b26",
  },
  "darwin-x64": {
    target: "x86_64-apple-darwin",
    sha256: "80f9013e4fb21ace5137a002fead5663c03c22308d1a1c7db3e44eddd4a89c0e",
  },
  "linux-arm64": {
    target: "aarch64-unknown-linux-gnu",
    sha256: "51729601c4e3957045ec2abb556f58b418df152923065d96d13324cee5f6dd02",
  },
  "linux-x64": {
    target: "x86_64-unknown-linux-gnu",
    sha256: "ee79b1552acc3c89e4354405c7a716874826e4db7537a4b32c7b1677e08688c8",
  },
};

export function assetFor(platform: string, arch: string): StalwartAsset {
  const asset = ASSETS[`${platform}-${arch}`];
  if (asset === undefined) {
    throw new Error(`No pinned Stalwart ${STALWART_VERSION} build for ${platform}-${arch}`);
  }
  return asset;
}

export function downloadUrl(asset: StalwartAsset): string {
  return `https://github.com/stalwartlabs/stalwart/releases/download/v${STALWART_VERSION}/stalwart-${asset.target}.tar.gz`;
}

export function verifySha256(bytes: Uint8Array, expected: string): void {
  const actual = createHash("sha256").update(bytes).digest("hex");
  if (actual !== expected) {
    throw new Error(`Stalwart archive checksum mismatch: expected ${expected}, got ${actual}`);
  }
}
