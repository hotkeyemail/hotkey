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

/** Preserve typed application failures while sanitizing unknown transport rejections. */
export async function readCommand<T, E>(
  request: Promise<CommandResult<T, E>>,
  describeFailure: (error: E) => string,
): Promise<T> {
  const result = await settleCommand(request);
  if (result.status === "error") {
    throw new DesktopRequestError(describeFailure(result.error));
  }
  return result.data;
}
