import { test, expect, openTab, installFromBrowse } from "./fixtures";

test("apply the recommended tweaks, then undo", async ({ app }) => {
  await openTab(app, "Settings");
  const perf = app.getByRole("region", { name: "Performance" });
  await expect(perf.getByRole("checkbox").first()).toBeVisible();

  const apply = perf.getByRole("button", { name: /^Apply/ });
  await expect(apply).toBeEnabled();
  await apply.click();
  await expect(app.getByRole("region", { name: "Notifications" })).toContainText(/Changed \d+ game option/);

  const undo = perf.getByRole("button", { name: /^Undo/ });
  await expect(undo).toBeVisible();
  await undo.click();
  await expect(perf.getByRole("button", { name: /^Apply/ })).toBeEnabled();
});

test("picking extra tweaks changes the apply count", async ({ app }) => {
  await openTab(app, "Settings");
  const perf = app.getByRole("region", { name: "Performance" });
  const apply = perf.getByRole("button", { name: /^Apply/ });
  const before = Number((await apply.innerText()).match(/\d+/)?.[0]);
  await perf.getByRole("checkbox", { name: /Reduced motion/ }).check();
  await expect(apply).toContainText(String(before + 1));
});

test("heavy mod tip on Installed jumps to the performance section", async ({ app }) => {
  await installFromBrowse(app, "Big Content");
  await openTab(app, "Installed");
  const panel = app.getByRole("tabpanel", { name: "Installed" });
  await expect(panel.getByText(/is a heavy mod/)).toBeVisible();
  await panel.getByRole("button", { name: "Speed it up" }).click();
  await expect(app.getByRole("tab", { name: "Settings", exact: true })).toHaveAttribute("aria-selected", "true");
  await expect(app.getByRole("region", { name: "Performance" })).toBeInViewport();
});
