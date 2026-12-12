import { test, expect, openTab } from "./fixtures";

test("every main tab opens", async ({ app }) => {
  for (const name of ["Installed", "Modpacks", "Create", "Settings", "Browse"] as const) {
    await openTab(app, name);
    await expect(app.getByRole("tab", { name, exact: true })).toHaveAttribute("aria-selected", "true");
  }
});

test("header shows play, profile and refresh controls", async ({ app }) => {
  await expect(app.getByRole("button", { name: "Play Balatro" })).toBeVisible();
  await expect(app.getByRole("button", { name: /^Profile:/ })).toBeVisible();
  await app.getByRole("button", { name: "Refresh mod list" }).click();
  await expect(app.getByRole("tabpanel", { name: "Browse" }).getByRole("article").first()).toBeVisible();
});

test("lovely warning offers an install", async ({ app }) => {
  await expect(app.getByRole("button", { name: "Install Lovely" }).first()).toBeVisible();
});
