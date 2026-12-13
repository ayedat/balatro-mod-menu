import { test as base, expect } from "@playwright/test";
import { test } from "./fixtures";

base("first run opens the welcome guide, and closing it sticks", async ({ page }) => {
  await page.route(/^https?:\/\/(?!127\.0\.0\.1|localhost)/, (r) => r.abort());
  await page.goto("/");
  const guide = page.getByRole("dialog", { name: "Welcome guide" });
  await expect(guide).toBeVisible();
  await guide.getByRole("button", { name: "Close the welcome guide" }).click();
  await expect(guide).toBeHidden();
  await page.reload();
  await expect(page.getByRole("tab", { name: "Browse" })).toBeVisible();
  await expect(guide).toBeHidden();
});

test("? opens the keyboard shortcuts list", async ({ app }) => {
  await app.getByRole("tab", { name: "Browse", exact: true }).focus();
  await app.keyboard.press("Shift+Slash");
  const keys = app.getByRole("dialog", { name: "Keyboard shortcuts" });
  await expect(keys).toBeVisible();
  await app.keyboard.press("Escape");
  await expect(keys).toBeHidden();
});
