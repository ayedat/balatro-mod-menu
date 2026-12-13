# Test in game

The **Test in game** button in the Create tab installs your mod and starts
Balatro straight into a fresh run with your stuff already in play, so you can
try a new joker in one click instead of hunting for it in the shop.

## What you can start with

| Made in Create | In the test run |
| --- | --- |
| Jokers | In your joker slots (slots grow if you pick more than fit) |
| Cards (tarot / planet / spectral / your own types) | In your consumable slots |
| Vouchers | Already redeemed |
| Tags | Added at the start (their "immediate" effect fires straight away) |
| Booster packs | The first one opens right away, the rest show up in the first shop |
| Enhancements, seals, editions | Put on half of your starting deck, so a few land in your first hand |
| Decks | Run starts with that deck (vanilla decks work too) |
| Challenges | Run starts as that challenge |
| Boss blinds | Becomes the ante 1 boss (skip small and big blind to get there) |

You can also set the stake and add extra money. If the editor is open on one
item when you press the button, just that item is picked. From the mod page,
all jokers and cards are picked.

Mods with nothing to hand out (only sounds, music, texture packs, suits or
ranks) are installed and the game opens to the main menu.

## How it works

Next to your mod, the app writes a tiny helper mod into `Mods/bmm-test-run/`
with a `plan.lua` that lists what to hand out, then launches the game through
Steam. The helper:

1. reads `plan.lua` once at boot and deletes it (a plan older than ten minutes
   is ignored, so a leftover copy does nothing),
2. starts a new run from the main menu with the chosen deck, stake or
   challenge,
3. hands out the items once the blind select screen is up.

**Your saves aren't touched.** For that whole game session the helper drops
every save (run, profile, unlocks, stats and settings), so whatever you do in
the test run is thrown away when you close the game, and your real run and
profile stay as they were.

The helper is hidden from the Installed list. The app removes it the next time
you press **Play**.

Needs Steamodded, same as anything made in the Create tab.
