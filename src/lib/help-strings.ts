// Strings for the welcome guide, keyboard shortcuts and the Help section.
//
// They're kept in one flat table with the same key style and {placeholders}
// as the i18n setup (src/lib/i18n/locales/en.ts), so moving them over is
// copy this table into en.ts and swap `h(` for `t(`.
const strings = {
  // welcome guide
  "welcome.dialog": "Welcome guide",
  "welcome.stepOf": "Step {n} of {total}",
  "welcome.next": "Next",
  "welcome.back": "Back",
  "welcome.skip": "Skip setup",
  "welcome.skipStep": "Skip this step",
  "welcome.finish": "Let's go",
  "welcome.close": "Close the welcome guide",
  "welcome.step.hello": "Welcome",
  "welcome.step.game": "Find Balatro",
  "welcome.step.loader": "Mod loader",
  "welcome.step.starter": "Starter mods",
  "welcome.step.tour": "Quick tour",

  "welcome.hello.title": "Let's get Balatro ready for mods",
  "welcome.hello.body":
    "This takes about a minute. We'll find your game, set up the two things mods need to load, and pick a few good mods to start with.",
  "welcome.hello.safe": "Nothing here touches your saves, and you can undo every step from Settings later.",
  "welcome.hello.point1": "Find your Balatro install",
  "welcome.hello.point2": "Install Lovely and Steamodded",
  "welcome.hello.point3": "Pick some starter mods (optional)",
  "welcome.hello.point4": "A quick look around the app",

  "welcome.game.title": "Where's Balatro?",
  "welcome.game.found": "Found it",
  "welcome.game.foundBody": "Your game is here. If that's the wrong copy, paste the right folder below.",
  "welcome.game.missing": "We couldn't find Balatro by ourselves",
  "welcome.game.missingBody":
    "Paste the folder that has Balatro in it. In Steam: right-click Balatro, then Manage, then Browse local files, and copy that folder's path.",
  "welcome.game.hint.windows": "Usually C:\\Program Files (x86)\\Steam\\steamapps\\common\\Balatro",
  "welcome.game.hint.macos": "Usually ~/Library/Application Support/Steam/steamapps/common/Balatro",
  "welcome.game.hint.linux": "Usually ~/.local/share/Steam/steamapps/common/Balatro",
  "welcome.game.field": "Game folder",
  "welcome.game.useThis": "Use this folder",
  "welcome.game.checking": "Checking...",
  "welcome.game.stillMissing": "Still no Balatro in that folder. Check the path and try again.",
  "welcome.game.saved": "Got it, Balatro found.",
  "welcome.game.reset": "Go back to auto-detect",

  "welcome.loader.title": "The two things mods need",
  "welcome.loader.body":
    "Balatro doesn't load mods by itself. Almost every mod needs these two, and both install in one click.",
  "welcome.loader.lovely": "Lovely",
  "welcome.loader.lovelyWhat": "A small injector that lets Balatro load mods at all. It goes in your game folder.",
  "welcome.loader.smods": "Steamodded",
  "welcome.loader.smodsWhat": "The mod loader most mods are built on. It goes in your Mods folder like any other mod.",
  "welcome.loader.installed": "Installed",
  "welcome.loader.installedVersion": "Installed ({version})",
  "welcome.loader.install": "Install",
  "welcome.loader.installing": "Installing...",
  "welcome.loader.needGame": "Find Balatro first (previous step).",
  "welcome.loader.notInIndex": "The mod list is still loading. Try again in a moment.",
  "welcome.loader.launchOption": "One more thing for {platform}: add this to Balatro's launch options in Steam.",
  "welcome.loader.launchHow": "Steam > right-click Balatro > Properties > Launch options",
  "welcome.loader.copy": "Copy",
  "welcome.loader.copied": "Copied",
  "welcome.loader.allSet": "You're all set. Mods will load next time you start Balatro.",

  "welcome.starter.title": "Want a few mods to start with?",
  "welcome.starter.body": "These are popular, play nice with each other, and keep the game feeling like Balatro. Pick any, or skip this.",
  "welcome.starter.group.qol": "Quality of life",
  "welcome.starter.group.content": "More stuff to play with",
  "welcome.starter.installed": "Installed",
  "welcome.starter.installSelected_one": "Install {count} mod",
  "welcome.starter.installSelected_other": "Install {count} mods",
  "welcome.starter.pickSome": "Pick some mods",
  "welcome.starter.installing": "Installing {current} of {total}...",
  "welcome.starter.done_one": "Installed {count} mod.",
  "welcome.starter.done_other": "Installed {count} mods.",
  "welcome.starter.loading": "Loading the mod list...",
  "welcome.starter.empty": "The mod list didn't load, so no picks right now. You can find mods in Browse later.",
  "welcome.starter.needsSmods": "These need Steamodded, so it gets installed too.",

  "welcome.tour.title": "A quick look around",
  "welcome.tour.body": "Here's what each tab does. You can open this guide again from Settings.",
  "welcome.tour.browse": "Find mods from the mod index and Thunderstore. Click one to see screenshots, the readme, and versions.",
  "welcome.tour.installed": "Turn mods on and off, update them, and check your setup if the game crashes.",
  "welcome.tour.modpacks": "Save the mods you have on as a pack, share it as a code, or switch between setups.",
  "welcome.tour.create": "Make your own jokers and cards without writing code.",
  "welcome.tour.settings": "Game folders, Lovely, backups, performance tweaks, and this guide.",
  "welcome.tour.play": "When you're ready, hit Play in the top right. It starts Balatro with your mods.",
  "welcome.tour.keys": "Press {key} any time to see keyboard shortcuts.",

  // keyboard shortcuts
  "keys.title": "Keyboard shortcuts",
  "keys.close": "Close shortcuts",
  "keys.group.nav": "Getting around",
  "keys.group.actions": "Actions",
  "keys.group.dialogs": "Dialogs and lists",
  "keys.search": "Search mods",
  "keys.searchSlash": "Search mods (when you're not typing)",
  "keys.tab": "Go to {tab}",
  "keys.tabArrows": "Next or previous tab (when the tabs have focus)",
  "keys.refresh": "Refresh the mod list",
  "keys.play": "Play Balatro with mods",
  "keys.help": "Show this list",
  "keys.escape": "Close a dialog or menu, or clear the search",
  "keys.tabKey": "Move between buttons and fields",
  "keys.enter": "Open the focused mod or press the focused button",
  "keys.skip": "First Tab press on a page: skip to the main content",
  "keys.or": "or",
  "keys.footer": "On a Mac, use Cmd where it says Ctrl.",

  // settings > help
  "help.title": "Help",
  "help.welcome": "Welcome guide",
  "help.welcomeBody": "Walks through finding Balatro, installing Lovely and Steamodded, and picking starter mods.",
  "help.welcomeOpen": "Open guide",
  "help.keys": "Keyboard shortcuts",
  "help.keysBody": "Search, switch tabs, and refresh without the mouse.",
  "help.keysOpen": "Show shortcuts",
  "help.header": "Help and shortcuts",
} as const;

export type HelpKey = keyof typeof strings | PluralBase;

type PluralBase = {
  [K in keyof typeof strings]: K extends `${infer B}_other` ? B : never;
}[keyof typeof strings];

const plural = new Intl.PluralRules("en");

/** Look up a help string and fill in {placeholders}. Plural keys use {count}. */
export function h(key: HelpKey, params?: Record<string, string | number>): string {
  const table = strings as Record<string, string>;
  let s = table[key];
  if (s === undefined && params && typeof params.count === "number") {
    s = table[`${key}_${plural.select(params.count)}`] ?? table[`${key}_other`];
  }
  if (s === undefined) return key;
  if (!params) return s;
  return s.replace(/\{(\w+)\}/g, (m, name: string) => (name in params ? String(params[name]) : m));
}
