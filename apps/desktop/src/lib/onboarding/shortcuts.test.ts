import { expect, test } from "bun:test";
import { defaults } from "../shortcuts/core";
import { shortcutConfigForChoices } from ".";

test("displayed Gmail is saved after a focus reload activates Outlook", () => {
  const reloaded = { ...structuredClone(defaults), preset: "outlook" as const };
  reloaded.overrides.gmail.reply = ["Mod+r"];
  const save = shortcutConfigForChoices(reloaded, { preset: "gmail", singleKeys: true });
  expect(save?.preset).toBe("gmail");
  expect(save?.overrides.gmail.reply).toEqual(["Mod+r"]);
});

test("deliberate choices survive a reload and matching current choices skip saving", () => {
  const reloaded = { ...structuredClone(defaults), preset: "gmail" as const };
  expect(
    shortcutConfigForChoices(reloaded, { preset: "superhuman", singleKeys: false }),
  ).toMatchObject({ preset: "superhuman", singleKeys: false });
  expect(shortcutConfigForChoices(reloaded, { preset: "gmail", singleKeys: true })).toBeNull();
});
