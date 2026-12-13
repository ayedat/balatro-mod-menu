import { test, expect, openTab } from "./fixtures";
import type { Locator, Page } from "@playwright/test";

async function openSampleJoker(app: Page) {
  await openTab(app, "Create");
  const panel = app.getByRole("tabpanel", { name: "Create" });
  await panel.getByRole("listitem").getByRole("button", { name: /Sample Jokers/ }).click();
  await panel.getByRole("tab", { name: /^Jokers/ }).click();
  await panel.getByRole("button", { name: /^Edit / }).first().click();
  await expect(panel.getByRole("region", { name: "Basics" })).toBeVisible();
  return panel;
}

/** Type into a CodeMirror editor (a contenteditable) inside `box`. */
async function typeCode(app: Page, box: Locator, text: string) {
  await expect(box).toHaveAttribute("data-ready", "1");
  const content = box.locator(".cm-content");
  await content.click();
  await app.keyboard.press("ControlOrMeta+a");
  await app.keyboard.press("Delete");
  // closeBrackets would add a second `)`/`]`; insertText skips auto-pairing
  await app.keyboard.insertText(text);
}

test("joker code section shows the lua the blocks make", async ({ app }) => {
  const panel = await openSampleJoker(app);
  const code = panel.getByTestId("item-code");
  await expect(code.getByRole("heading", { name: "Code" })).toBeVisible();
  await expect(code.getByText("blocks", { exact: true })).toBeVisible();
  await code.getByText("See the Lua").click();
  const preview = code.getByTestId("code-preview");
  await expect(preview.locator(".cm-content")).toContainText("SMODS.Joker");
  // syntax colours are on
  await expect(preview.locator(".cm-content span").first()).toBeVisible();
});

test("extra fields and after-code show up in the lua and get checked", async ({ app }) => {
  const panel = await openSampleJoker(app);
  const code = panel.getByTestId("item-code");
  await typeCode(app, code.getByTestId("code-fields"), "in_pool = function(self, args)\n  return true\nend,");
  await expect(code.getByText("blocks + your code")).toBeVisible();

  // a broken after-chunk gets flagged with its line
  await typeCode(app, code.getByTestId("code-after"), "if obj then\n  obj.cost = 1");
  await expect(code.getByTestId("lua-problems-after")).toContainText("line 2");
  await typeCode(app, code.getByTestId("code-after"), "obj.cost = 1");
  await expect(code.getByTestId("lua-problems-after")).toHaveCount(0);

  await code.getByText("See the Lua").click();
  const preview = code.getByTestId("code-preview").locator(".cm-content");
  await expect(preview).toContainText("in_pool = function(self, args)");
  await expect(preview).toContainText("local obj = SMODS.Joker");
  // CodeMirror only draws the lines on screen
  await code.getByTestId("code-preview").locator(".cm-scroller").evaluate((el) => (el.scrollTop = el.scrollHeight));
  await expect(preview).toContainText("obj.cost = 1");

  // the whole-mod view has it too
  await panel.getByRole("button", { name: /^Jokers$/ }).click();
  await panel.getByRole("button", { name: "View code" }).click();
  await expect(app.getByTestId("main-lua").locator(".cm-content")).toContainText("local obj = SMODS.Joker");
});

test("write a joker by hand, then go back to blocks", async ({ app }) => {
  const panel = await openSampleJoker(app);
  const code = panel.getByTestId("item-code");
  await code.getByRole("button", { name: /Write this joker by hand/ }).click();
  await code.getByRole("button", { name: "Write it by hand" }).click();
  await expect(code.getByText("hand-written", { exact: true })).toBeVisible();
  await expect(panel.getByTestId("hand-written-banner")).toBeVisible();
  const editor = code.getByTestId("code-lua");
  await expect(editor.locator(".cm-content")).toContainText("SMODS.Joker");

  await code.getByRole("button", { name: "Go back to blocks" }).click();
  await code.getByRole("button", { name: "Use blocks" }).click();
  await expect(code.getByText("blocks", { exact: true })).toBeVisible();
  await expect(panel.getByTestId("hand-written-banner")).toHaveCount(0);
});

test("mod code section checks lua", async ({ app }) => {
  await openTab(app, "Create");
  const panel = app.getByRole("tabpanel", { name: "Create" });
  await panel.getByRole("listitem").getByRole("button", { name: /Sample Jokers/ }).click();
  const section = panel.getByTestId("mod-code");
  await section.getByRole("heading", { name: /Mod code/ }).click();
  await typeCode(app, section.getByTestId("mod-code-editor"), "local function double(n)\n  return n * 2");
  await expect(section.getByRole("listitem")).toContainText("never closed");
  await typeCode(app, section.getByTestId("mod-code-editor"), "local function double(n)\n  return n * 2\nend");
  await expect(section.getByRole("listitem")).toHaveCount(0);
  await expect(section.getByText("in use")).toBeVisible();
});
