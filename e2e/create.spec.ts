import { test, expect, openTab } from "./fixtures";

test("lists the sample project and opens it", async ({ app }) => {
  await openTab(app, "Create");
  const panel = app.getByRole("tabpanel", { name: "Create" });
  await panel.getByRole("listitem").getByRole("button", { name: /Sample Jokers/ }).click();
  await expect(panel.getByRole("heading", { name: "Sample Jokers", level: 2 })).toBeVisible();
  await expect(panel.getByRole("textbox", { name: "Name", exact: true })).toHaveValue("Sample Jokers");
  await expect(panel.getByRole("tablist", { name: "Mod sections" })).toBeVisible();
  await panel.getByRole("button", { name: "Mods", exact: true }).click();
  await expect(panel.getByRole("heading", { name: "Your mods" })).toBeVisible();
});

test("make a new mod and add a joker", async ({ app }) => {
  await openTab(app, "Create");
  const panel = app.getByRole("tabpanel", { name: "Create" });
  await panel.getByRole("button", { name: "New mod" }).first().click();
  const dialog = app.getByRole("dialog", { name: "New mod" });
  await dialog.getByRole("textbox").fill("Test Pack");
  await dialog.getByRole("button", { name: "Create" }).click();
  await expect(dialog).toHaveCount(0);

  await expect(panel.getByRole("heading", { name: "Test Pack", level: 2 })).toBeVisible();
  await panel.getByRole("tab", { name: /^Jokers/ }).click();
  await panel.getByRole("button", { name: "New joker" }).click();
  const picker = app.getByRole("dialog", { name: "New joker" });
  await picker.getByRole("button", { name: /^Blank/ }).click();
  await expect(picker).toHaveCount(0);

  // The joker editor opens. Rename it, then go back to the list.
  await expect(panel.getByRole("region", { name: "Basics" })).toBeVisible();
  await panel.getByRole("region", { name: "Basics" }).getByRole("textbox", { name: "Name", exact: true }).fill("Test Joker");
  await expect(panel.getByRole("heading", { name: "Test Joker", level: 3 })).toBeVisible();
  await panel.getByRole("button", { name: "Jokers", exact: true }).click();
  await expect(panel.getByRole("tab", { name: /^Jokers\s*1/ })).toBeVisible();
  await expect(panel.getByRole("button", { name: "Edit Test Joker" })).toBeVisible();
});

test("tabs inside a mod switch sections", async ({ app }) => {
  await openTab(app, "Create");
  const panel = app.getByRole("tabpanel", { name: "Create" });
  await panel.getByRole("listitem").getByRole("button", { name: /Sample Jokers/ }).click();
  const tabs = panel.getByRole("tablist", { name: "Mod sections" }).getByRole("tab");
  const n = await tabs.count();
  expect(n).toBeGreaterThanOrEqual(2);
  for (let i = 0; i < n; i++) {
    await tabs.nth(i).click();
    await expect(tabs.nth(i)).toHaveAttribute("aria-selected", "true");
  }
});

test("view code shows generated lua", async ({ app }) => {
  await openTab(app, "Create");
  const panel = app.getByRole("tabpanel", { name: "Create" });
  await panel.getByRole("listitem").getByRole("button", { name: /Sample Jokers/ }).click();
  await panel.getByRole("button", { name: "View code" }).click();
  await expect(app.getByText(/SMODS\./).first()).toBeVisible();
});

test("install puts the mod in the installed list", async ({ app }) => {
  await openTab(app, "Create");
  const panel = app.getByRole("tabpanel", { name: "Create" });
  await panel.getByRole("listitem").getByRole("button", { name: /Sample Jokers/ }).click();
  await panel.getByRole("button", { name: "Install", exact: true }).click();
  await expect(panel.getByRole("button", { name: "Uninstall" })).toBeEnabled();
  await openTab(app, "Installed");
  await expect(app.getByRole("tabpanel", { name: "Installed" })).toContainText("Sample Jokers");
});

// A brand-new blank joker used to show "jokerKey: no item with that key" under its
// art, because the art was saved before the project was.
test("new blank joker shows no art error", async ({ app }) => {
  await openTab(app, "Create");
  const panel = app.getByRole("tabpanel", { name: "Create" });
  await panel.getByRole("listitem").getByRole("button", { name: /Sample Jokers/ }).click();
  await panel.getByRole("button", { name: "New joker" }).click();
  await app.getByRole("dialog", { name: "New joker" }).getByRole("button", { name: /^Blank/ }).click();
  await expect(panel.getByRole("region", { name: "Art" })).toBeVisible();
  await app.waitForTimeout(1000);
  await expect(panel.getByRole("region", { name: "Art" }).getByRole("alert")).toHaveCount(0, { timeout: 1000 });
});

test("the Create tab follows the app language", async ({ app }) => {
  await app.evaluate(() => localStorage.setItem("bmm.locale", "de"));
  await app.reload();
  await app.getByRole("tab", { name: "Erstellen", exact: true }).click();
  const panel = app.getByRole("tabpanel", { name: "Erstellen" });
  await expect(panel.getByRole("heading", { name: "Deine Mods" })).toBeVisible();
  await panel.getByRole("listitem").getByRole("button", { name: /Sample Jokers/ }).click();
  await expect(panel.getByRole("tablist", { name: "Mod-Bereiche" })).toBeVisible();
  await panel.getByRole("tab", { name: /^Joker/ }).click();
  await expect(panel.getByRole("button", { name: "Neuer Joker" })).toBeVisible();
});
