import { expect, spyOn, test } from "bun:test";
import { Menu } from "@tauri-apps/api/menu";
import { popUpMenu } from "./index";

class TestMenu extends Menu {
  closed = false;
  shown = Promise.withResolvers<void>();
  dismissed = Promise.withResolvers<void>();

  constructor(rid: number) {
    super(rid, String(rid));
  }

  override popup(): Promise<void> {
    this.shown.resolve();
    return this.dismissed.promise;
  }

  override async close(): Promise<void> {
    this.closed = true;
  }
}

test("a popup retains its resource and replacement tolerates failed cleanup", async () => {
  const first = new TestMenu(1);
  const second = new TestMenu(2);
  const third = new TestMenu(3);
  const create = spyOn(Menu, "new")
    .mockResolvedValueOnce(first)
    .mockResolvedValueOnce(second)
    .mockResolvedValueOnce(third);
  try {
    const firstPopup = popUpMenu([]);
    await first.shown.promise;
    await popUpMenu([]);
    expect(create).toHaveBeenCalledTimes(1);

    first.dismissed.resolve();
    await firstPopup;
    expect(first.closed).toBe(false);

    second.dismissed.resolve();
    await popUpMenu([]);
    expect(first.closed).toBe(true);
    expect(second.closed).toBe(false);

    spyOn(second, "close").mockRejectedValueOnce(new Error("Resource already released"));
    third.dismissed.resolve();
    await popUpMenu([]);
    expect(create).toHaveBeenCalledTimes(3);
    expect(third.closed).toBe(false);
  } finally {
    create.mockRestore();
  }
});
