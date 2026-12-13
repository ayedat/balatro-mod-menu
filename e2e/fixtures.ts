import { test as base, expect, type Locator, type Page } from "@playwright/test";
import { fileURLToPath } from "node:url";

const INDEX = fileURLToPath(new URL("./fixtures/index.json", import.meta.url));

/**
 * Every test gets a page that:
 * - serves a small, fixed mod list in place of /dev-index.json (the fake backend loads it),
 * - blocks requests to other sites, so tests never depend on GitHub or Thunderstore,
 * - fails the test if the page throws an uncaught error,
 * - has the welcome guide marked as seen.
 */
export const test = base.extend<{ app: Page }>({
  app: async ({ page }, use) => {
    const errors: string[] = [];
    page.on("pageerror", (e) => errors.push(e.message));
    await page.route("**/dev-index.json", (r) => r.fulfill({ path: INDEX, contentType: "application/json" }));
    await page.route(/^https?:\/\/(?!127\.0\.0\.1|localhost)/, (r) => r.abort());
    // Skip the first-run welcome guide; welcome.spec.ts covers it on its own.
    // The fake backend's sample community creations are off too, so mod counts stay exact.
    await page.addInitScript(() => {
      localStorage.setItem("bmm.welcomeDone", "1");
      if (!sessionStorage.getItem("e2e.creations")) localStorage.setItem("bmm.mock.noCreations", "1");
    });
    await page.goto("/");
    await expect(page.getByRole("tab", { name: "Browse" })).toBeVisible();
    await use(page);
    expect(errors, "uncaught errors in the page").toEqual([]);
  },
});

export { expect };

export async function openTab(page: Page, name: "Browse" | "Installed" | "Modpacks" | "Create" | "Settings") {
  await page.getByRole("tab", { name, exact: true }).click();
  await expect(page.getByRole("tabpanel", { name })).toBeVisible();
}

/** Mod cards in the Browse list. */
export function modCards(page: Page) {
  return page.getByRole("tabpanel", { name: "Browse" }).getByRole("article");
}

/** Install a mod from its Browse card and wait for the toast. */
export async function installFromBrowse(page: Page, title: string) {
  await page.getByRole("button", { name: `Install ${title}`, exact: true }).click();
  await expect(page.getByRole("region", { name: "Notifications" })).toContainText(`Installed ${title}`);
}

/** Switches are a hidden checkbox inside a styled label, so click the label. */
export async function flip(sw: Locator) {
  await sw.locator("xpath=ancestor::label[1]").click();
}
