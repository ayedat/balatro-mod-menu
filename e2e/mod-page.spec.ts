import { test, expect } from "./fixtures";

async function openModPage(app: import("@playwright/test").Page, title: string) {
  await app.getByRole("heading", { name: title, level: 3 }).getByRole("button").click();
  const dialog = app.getByRole("dialog", { name: title });
  await expect(dialog).toBeVisible();
  return dialog;
}

test("opens with title, author, deps and description", async ({ app }) => {
  const dialog = await openModPage(app, "Sample Jokers");
  await expect(dialog.getByRole("heading", { name: "Sample Jokers" }).first()).toBeVisible();
  await expect(dialog).toContainText("Tester");
  await expect(dialog).toContainText("1.2.0");
  await expect(dialog.getByRole("button", { name: "Steamodded" })).toBeVisible();
  await expect(dialog).toContainText("Adds ten jokers.");
});

test("closes with Escape and with the close button", async ({ app }) => {
  await openModPage(app, "Sample Jokers");
  await app.keyboard.press("Escape");
  await expect(app.getByRole("dialog")).toHaveCount(0);

  const dialog = await openModPage(app, "Quality of Life");
  await dialog.getByRole("button", { name: /^Close/ }).first().click();
  await expect(app.getByRole("dialog")).toHaveCount(0);
});

test("install from the mod page pulls in dependencies", async ({ app }) => {
  const dialog = await openModPage(app, "Sample Jokers");
  await dialog.getByRole("button", { name: "Install Sample Jokers", exact: true }).click();
  const toasts = app.getByRole("region", { name: "Notifications" });
  await expect(toasts).toContainText("Installed Sample Jokers");
  await expect(toasts).toContainText("Steamodded");
});

test("favorite button on the mod page toggles", async ({ app }) => {
  const dialog = await openModPage(app, "Sample Jokers");
  await dialog.getByRole("button", { name: /^favorite /i }).click();
  await expect(dialog.getByRole("button", { name: /remove .*favorites/i })).toBeVisible();
});
