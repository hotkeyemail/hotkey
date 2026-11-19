import { type InvokeArgs, type InvokeOptions, invoke } from "@tauri-apps/api/core";
import { ipcMeasurements } from "../diagnostics";

/** The generated command boundary. Only names, timings and outcome counts are measured. */
export async function measuredInvoke<T>(
  command: string,
  args?: InvokeArgs,
  options?: InvokeOptions,
): Promise<T> {
  const finish = ipcMeasurements.begin(command);
  try {
    const result = await invoke<T>(command, args, options);
    finish(false);
    return result;
  } catch (error) {
    finish(true);
    throw error;
  }
}
