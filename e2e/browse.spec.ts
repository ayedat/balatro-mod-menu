import { test, expect, modCards, installFromBrowse } from "./fixtures";

test("lists mods from the index", async ({ app }) => {
  await expect(modCards(app)).toHaveCount(3);
  await expect(modCards(app).filter({ hasText: "Sample Jokers" })).toBeVisible();
  await expect(modCards(app).filter({ hasText: "Big Content" })).toBeVisible();
  await expect(modCards(app).filter({ hasText: "Quality of Life" })).toBeVisible();
});

test("search narrows the list", async ({ app }) => {
  await app.getByRole("searchbox", { name: "Search mods" }).fill("silly");
  await expect(modCards(app)).toHaveCount(1);
  await expect(modCards(app).first()).toContainText("Sample Jokers");
  await app.getByRole("searchbox", { name: "Search mods" }).fill("nothing matches this");
  await expect(modCards(app)).toHaveCount(0);
});

test("source and category filters work", async ({ app }) => {
  await app.getByRole("combobox", { name: "Filter by source" }).selectOption({ label: "Thunderstore" });
  await expect(modCards(app)).toHaveCount(1);
  await expect(modCards(app).first()).toContainText("Quality of Life");
  await app.getByRole("combobox", { name: "Filter by source" }).selectOption({ label: "All sources" });
  await expect(modCards(app)).toHaveCount(3);

  await app.getByRole("group", { name: "categories" }).getByRole("button", { name: "joker" }).click();
  await expect(modCards(app)).toHaveCount(1);
  await expect(modCards(app).first()).toContainText("Sample Jokers");
});

test("sort by name puts mods in A-Z order", async ({ app }) => {
  await app.getByRole("combobox", { name: "Sort mods" }).selectOption({ label: "Name (A–Z)" });
  await expect(modCards(app).first()).toContainText("Big Content");
  await expect(modCards(app).last()).toContainText("Sample Jokers");
});

test("favorites view shows only starred mods", async ({ app }) => {
  await app.getByRole("button", { name: "Favorite Sample Jokers" }).click();
  await app.getByRole("group", { name: "Quick views" }).getByRole("button", { name: "Favorites" }).click();
  await expect(modCards(app)).toHaveCount(1);
  await expect(modCards(app).first()).toContainText("Sample Jokers");
});

test("installing marks the card installed and fills the status filter", async ({ app }) => {
  await installFromBrowse(app, "Sample Jokers");
  await expect(app.getByRole("button", { name: "Install Sample Jokers", exact: true })).toHaveCount(0);
  await app.getByRole("group", { name: "install status" }).getByRole("button", { name: "Installed", exact: true }).click();
  await expect(modCards(app)).toHaveCount(1);
  await app.getByRole("group", { name: "install status" }).getByRole("button", { name: "Not installed", exact: true }).click();
  await expect(modCards(app)).toHaveCount(2);
  await expect(modCards(app).filter({ hasText: "Sample Jokers" })).toHaveCount(0);
});

test("community creations view shows only mods made in the app", async ({ app }) => {
  await app.evaluate(() => {
    sessionStorage.setItem("e2e.creations", "1");
    localStorage.removeItem("bmm.mock.noCreations");
  });
  await app.reload();
  await app.getByRole("button", { name: /Community creations/ }).click();
  const cards = modCards(app);
  await expect(cards.first()).toBeVisible();
  const n = await cards.count();
  expect(n).toBeGreaterThan(0);
  for (let i = 0; i < n; i++) await expect(cards.nth(i)).toContainText("Creation");
});
