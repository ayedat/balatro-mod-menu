import { test, expect, flip, openTab } from "./fixtures";

test("main sections render", async ({ app }) => {
  await openTab(app, "Settings");
  const panel = app.getByRole("tabpanel", { name: "Settings" });
  for (const name of ["Lovely injector", "Detected installation", "Performance", "Updates", "Save backups"]) {
    await expect(panel.getByRole("region", { name })).toBeVisible();
  }
  await expect(panel.getByRole("heading", { name: "Folders & mod sources" })).toBeVisible();
});

test("thunderstore toggle can be saved", async ({ app }) => {
  await openTab(app, "Settings");
  const panel = app.getByRole("tabpanel", { name: "Settings" });
  const ts = panel.getByRole("switch", { name: "Include Thunderstore mods" });
  await expect(ts).toBeChecked();
  await flip(ts);
  await expect(ts).not.toBeChecked();
  const save = panel.getByRole("button", { name: "Save changes" });
  await expect(save).toBeEnabled();
  await save.click();
  await expect(save).toBeDisabled();
});

test("back up now adds a backup", async ({ app }) => {
  await openTab(app, "Settings");
  const backups = app.getByRole("region", { name: "Save backups" });
  // The list loads after the tab opens; the fake backend starts with two backups.
  await expect(backups.getByRole("listitem")).toHaveCount(2);
  const before = 2;
  await backups.getByRole("button", { name: "Back up now" }).click();
  await expect(backups.getByRole("listitem")).toHaveCount(before + 1);
});

test("game-folder override enables save", async ({ app }) => {
  await openTab(app, "Settings");
  const panel = app.getByRole("tabpanel", { name: "Settings" });
  await panel.getByRole("textbox", { name: /^Game folder/ }).fill("/games/Balatro");
  await expect(panel.getByRole("button", { name: "Save changes" })).toBeEnabled();
});
