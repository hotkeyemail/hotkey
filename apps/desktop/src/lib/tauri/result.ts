import { DesktopRequestError, DesktopTransportError, describeTransportError } from "../error";

/** Preserve typed application failures while sanitizing unknown transport rejections. */
export async function readCommand<T, E>(
  request: Promise<{ status: "ok"; data: T } | { status: "error"; error: E }>,
  describeFailure: (error: E) => string,
): Promise<T> {
  let result: Awaited<typeof request>;
  try {
    result = await request;
  } catch {
    throw new DesktopTransportError(describeTransportError());
  }
  if (result.status === "error") {
    throw new DesktopRequestError(describeFailure(result.error));
  }
  return result.data;
}
