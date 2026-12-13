import { test, expect, openTab, installFromBrowse } from "./fixtures";

test("crash helper names the mod, explains it and offers a fix", async ({ app }) => {
  await installFromBrowse(app, "Sample Jokers");
  // The fake backend reports a crash while the URL hash is #crash; coming back
  // to the window is when the app looks for a fresh one.
  await app.evaluate(() => {
    location.hash = "#crash";
    window.dispatchEvent(new Event("focus"));
  });
  const banner = app.getByRole("alert").filter({ hasText: "Balatro crashed on its last run" });
  await expect(banner).toBeVisible();
  await expect(banner).toContainText("Sample Jokers hit an error in its own code");
  await expect(banner).toContainText("attempt to index field 'ability' (a nil value)");
  await expect(banner).toContainText("named in the error");
  await expect(banner).toContainText("in the stack trace");

  // No update is out, so only "turn off" is offered, plus the report.
  await expect(banner.getByRole("button", { name: /^Update / })).toHaveCount(0);
  await expect(banner.getByRole("button", { name: "Copy report" })).toBeVisible();

  await banner.getByRole("button", { name: "Show error log" }).click();
  await expect(banner).toContainText("Steamodded 1.0.0~BETA-0711a");
  await expect(banner).toContainText("Lovely 0.7.1");

  await banner.getByRole("button", { name: "Turn off Sample Jokers" }).click();
  await expect(app.getByRole("region", { name: "Notifications" })).toContainText("Turned off Sample Jokers.");
  await expect(banner).toHaveCount(0);
  await openTab(app, "Installed");
  await expect(app.getByRole("switch", { name: "Enable Sample Jokers" })).not.toBeChecked();
});

test("mod page warns before installing a mod that clashes with one you have", async ({ app }) => {
  await installFromBrowse(app, "Sample Jokers");
  await app.evaluate(() => {
    location.hash = "#clash";
  });
  await app.getByRole("heading", { name: "Quality of Life", level: 3 }).getByRole("button").click();
  const dialog = app.getByRole("dialog", { name: "Quality of Life" });
  await expect(dialog.getByRole("alert")).toContainText("Doesn't work with Sample Jokers");
});
