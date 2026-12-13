import { test, expect, openTab } from "./fixtures";

test("starts empty", async ({ app }) => {
  await openTab(app, "Modpacks");
  await expect(app.getByRole("heading", { name: "No modpacks yet" })).toBeVisible();
});

test("make a modpack from the index and save it", async ({ app }) => {
  await openTab(app, "Modpacks");
  const panel = app.getByRole("tabpanel", { name: "Modpacks" });
  await panel.getByRole("button", { name: "New modpack" }).first().click();

  const save = panel.getByRole("button", { name: "Save modpack" });
  await expect(save).toBeDisabled();
  await panel.getByRole("textbox", { name: /^Name/ }).fill("Test run");
  await panel.getByRole("combobox", { name: "Add a mod" }).fill("sample");
  await panel.getByRole("option", { name: /Sample Jokers/ }).click();
  await expect(panel.getByRole("heading", { name: /Included mods \(1\)/ })).toBeVisible();

  await expect(save).toBeEnabled();
  await save.click();
  await expect(panel.getByText("Test run").first()).toBeVisible();
  await expect(app.getByRole("heading", { name: "No modpacks yet" })).toHaveCount(0);
});

test("cancel leaves the list alone", async ({ app }) => {
  await openTab(app, "Modpacks");
  const panel = app.getByRole("tabpanel", { name: "Modpacks" });
  await panel.getByRole("button", { name: "New modpack" }).first().click();
  await panel.getByRole("button", { name: "Cancel" }).click();
  await expect(app.getByRole("heading", { name: "No modpacks yet" })).toBeVisible();
});

test("import pack opens", async ({ app }) => {
  await openTab(app, "Modpacks");
  await app.getByRole("tabpanel", { name: "Modpacks" }).getByRole("button", { name: "Import pack" }).first().click();
  const panel = app.getByRole("tabpanel", { name: "Modpacks" });
  await expect(panel.getByRole("heading", { name: "Import a modpack" })).toBeVisible();
  await expect(panel.getByRole("textbox", { name: "Share code" })).toBeVisible();
});
