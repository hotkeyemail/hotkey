import type { Fragment, Node } from "@tiptap/pm/model";
import type { Selection } from "@tiptap/pm/state";

export const maxImageBytes = 1024 * 1024;
export const maxImagesBytes = 3 * 1024 * 1024;
export const imageTypes = ["image/png", "image/jpeg", "image/gif", "image/webp"] as const;

const embeddedImage = /^data:image\/(?:png|jpeg|gif|webp);base64,[a-z0-9+/]+=*$/i;

export function isEmbeddedImage(source: string): boolean {
  return embeddedImage.test(source);
}

export function webImageUrl(value: string): string | null {
  return URL.canParse(value) && new URL(value).protocol === "https:" ? new URL(value).href : null;
}

export function embeddedBytes(source: string): number {
  if (!isEmbeddedImage(source)) {
    return 0;
  }
  const payload = source.slice(source.indexOf(",") + 1).replace(/=+$/, "");
  return Math.floor((payload.length * 3) / 4);
}

export function embeddedBytesIn(content: Node | Fragment, replaced?: Selection): number {
  let total = 0;
  content.descendants((node, position) => {
    if (node.type.name !== "image") {
      return;
    }
    const removed = replaced?.ranges.some(
      ({ $from, $to }) => position >= $from.pos && position + node.nodeSize <= $to.pos,
    );
    if (!removed) {
      total += embeddedBytes(String(node.attrs.src));
    }
  });
  return total;
}

export function imageRefusal(
  files: readonly Pick<File, "type" | "size">[],
  usedBytes: number,
): string | null {
  if (files.some((file) => !(imageTypes as readonly string[]).includes(file.type))) {
    return "Only PNG, JPEG, GIF and WebP images can go in the message. Attach other files instead.";
  }
  if (files.some((file) => file.size > maxImageBytes)) {
    return "An image in the message can be up to 1 MB. Attach a larger one instead.";
  }
  const total = files.reduce((sum, file) => sum + file.size, usedBytes);
  return total > maxImagesBytes
    ? "Images in the message can total up to 3 MB. Attach the rest instead."
    : null;
}

function readDataUrl(file: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}

type ImageInsert = { type: "image"; attrs: { src: string; alt: string } };

export async function prepareImageInsert(
  files: readonly File[],
  usedBytes: () => number,
  read: (file: File) => Promise<string> = readDataUrl,
): Promise<{ images: ImageInsert[] } | { refusal: string }> {
  const images = await Promise.all(
    files.map(
      async (file): Promise<ImageInsert> => ({
        type: "image",
        attrs: { src: await read(file), alt: file.name },
      }),
    ),
  );
  const refusal = imageRefusal(files, usedBytes());
  return refusal ? { refusal } : { images };
}

export function boundedPastedImages(
  html: string,
  usedBytes: number,
): { html: string; refused: boolean } {
  const fromEditor = html.includes("data-pm-slice");
  const pasted = new DOMParser().parseFromString(html, "text/html");
  const refused = limitPastedImages(pasted.querySelectorAll("img"), usedBytes, fromEditor);
  return { html: pasted.body.innerHTML, refused };
}

export function limitPastedImages(
  images: Iterable<Pick<HTMLImageElement, "getAttribute" | "remove">>,
  usedBytes: number,
  fromEditor: boolean,
): boolean {
  let refused = false;
  let total = usedBytes;
  for (const image of images) {
    const source = image.getAttribute("src") ?? "";
    if (!isEmbeddedImage(source)) {
      if (!fromEditor) {
        image.remove();
      }
      continue;
    }
    const bytes = embeddedBytes(source);
    if (bytes > maxImageBytes || total + bytes > maxImagesBytes) {
      refused = true;
      image.remove();
    } else {
      total += bytes;
    }
  }
  return refused;
}
