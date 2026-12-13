import { test, expect, flip, openTab, installFromBrowse } from "./fixtures";

test("empty before installing anything", async ({ app }) => {
  await openTab(app, "Installed");
  await expect(app.getByRole("tabpanel", { name: "Installed" }).getByRole("switch")).toHaveCount(0);
});

test("installed mods can be disabled, filtered and removed", async ({ app }) => {
  await installFromBrowse(app, "Sample Jokers");
  await openTab(app, "Installed");
  const panel = app.getByRole("tabpanel", { name: "Installed" });

  // The dependency came along.
  await expect(panel.getByRole("switch", { name: "Enable Steamodded" })).toBeChecked();
  const toggle = panel.getByRole("switch", { name: "Enable Sample Jokers" });
  await expect(toggle).toBeChecked();

  await flip(toggle);
  await expect(toggle).not.toBeChecked();
  await panel.getByRole("group", { name: "Filter installed mods" }).getByRole("button", { name: /^Disabled/ }).click();
  await expect(panel.getByRole("listitem")).toHaveCount(1);
  await expect(panel.getByRole("listitem")).toContainText("Sample Jokers");
  await panel.getByRole("group", { name: "Filter installed mods" }).getByRole("button", { name: /^All/ }).click();

  await panel.getByRole("button", { name: "Remove Sample Jokers" }).click();
  // Remove asks to confirm in place.
  await panel.getByRole("button", { name: "Confirm remove" }).click();
  await expect(panel.getByRole("switch", { name: "Enable Sample Jokers" })).toHaveCount(0);
  await expect(panel.getByRole("listitem")).toHaveCount(1);
  await expect(panel.getByRole("switch", { name: "Enable Steamodded" })).toBeChecked();
});

test("remove can be cancelled", async ({ app }) => {
  await installFromBrowse(app, "Sample Jokers");
  await openTab(app, "Installed");
  const panel = app.getByRole("tabpanel", { name: "Installed" });
  await panel.getByRole("button", { name: "Remove Sample Jokers" }).click();
  await panel.getByRole("button", { name: "Cancel" }).click();
  await expect(panel.getByRole("button", { name: "Remove Sample Jokers" })).toBeVisible();
  await expect(panel.getByRole("listitem")).toHaveCount(2);
});

test("search filters the installed list", async ({ app }) => {
  await installFromBrowse(app, "Sample Jokers");
  await openTab(app, "Installed");
  const panel = app.getByRole("tabpanel", { name: "Installed" });
  await panel.getByRole("textbox", { name: "Search installed mods" }).fill("steam");
  await expect(panel.getByRole("switch")).toHaveCount(1);
});

test("install-from-link box enables Add for a URL", async ({ app }) => {
  await openTab(app, "Installed");
  const panel = app.getByRole("tabpanel", { name: "Installed" });
  const add = panel.getByRole("button", { name: "Add", exact: true });
  await expect(add).toBeDisabled();
  await panel.getByRole("textbox", { name: "Install from link" }).fill("https://github.com/example/sample-jokers");
  await expect(add).toBeEnabled();
});

test("health check runs", async ({ app }) => {
  await openTab(app, "Installed");
  await app.getByRole("button", { name: "Check health" }).click();
  await expect(app.getByRole("dialog")).toBeVisible();
  await app.keyboard.press("Escape");
  await expect(app.getByRole("dialog")).toHaveCount(0);
});
