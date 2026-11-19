import { DesktopRequestError, DesktopTransportError, describeTransportError } from "../error";

type CommandResult<T, E> = { status: "ok"; data: T } | { status: "error"; error: E };

/**
 * Waits for a command and keeps its typed result, for callers that handle one specific
 * failure themselves. Unknown transport rejections are sanitized like in `readCommand`.
 */
export async function settleCommand<T, E>(
  request: Promise<CommandResult<T, E>>,
): Promise<CommandResult<T, E>> {
  try {
    return await request;
  } catch {
    throw new DesktopTransportError(describeTransportError());
  }
}

/** Every generated error is a tagged value; the tag is the only part kept besides the message. */
function failureKind(error: unknown): string | undefined {
  if (typeof error === "object" && error !== null && "kind" in error) {
    return typeof error.kind === "string" ? error.kind : undefined;
  }
  return undefined;
}

/** Preserve typed application failures while sanitizing unknown transport rejections. */
export async function readCommand<T, E>(
  request: Promise<CommandResult<T, E>>,
  describeFailure: (error: E) => string,
): Promise<T> {
  const result = await settleCommand(request);
  if (result.status === "error") {
    throw new DesktopRequestError(describeFailure(result.error), failureKind(result.error));
  }
  return result.data;
}
