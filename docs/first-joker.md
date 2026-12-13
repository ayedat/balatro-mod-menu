# Make your first joker

This guide walks you through making a custom joker with Balatro Mod Menu's
**Create** tab and playing with it in Balatro. You don't need to write any code,
and it takes about five minutes.

We'll make **Heart Throb**, a common joker that gives **+4 Mult for every Heart
that scores**, and **X1.5 Mult** when you play a Flush.

<p align="center"><img src="first-joker/10-preview.png" width="220" alt="The finished Heart Throb joker card"></p>

## Before you start

You need two things in the game for your joker to show up:

- **Lovely**, the injector that loads mods. If the app's top bar says
  *Install Lovely*, click it.
- **Steamodded**, the modding library your joker is built on. The Create tab
  shows a yellow banner with an **Install Steamodded** button if it's missing.

You can make your joker before installing either one. You only need them when
you want to play.

## 1. Make a mod

A mod is a box that holds your jokers. One mod can hold as many as you like.

Open the **Create** tab and click **New mod**.

![The Create tab with the New mod button](first-joker/01-create-tab.png)

Give it a name and click **Create**. We'll call ours *My First Mod*.

![Naming a new mod](first-joker/02-new-mod.png)

You land on the mod's page. Fill in **Author** with your name, and add a short
**Description** if you want. This is what shows in Steamodded's mod list in
the game.

![The mod page with name, author and description](first-joker/03-mod-screen.png)

A few things you can leave alone for now:

- **Prefix** is a short tag Steamodded puts in front of everything in your mod
  so it doesn't clash with other mods. The default is fine.
- **Badge colour** is the colour of your mod's tag on cards in the game.

Everything saves by itself as you type. You'll see *Saved* in the top right.

## 2. Add a joker

Scroll down to the **Jokers** section and click **New joker**. You can start
from a template (they're great to learn from later), but for now pick
**Blank**.

![The New joker picker, with Blank at the top and templates below](first-joker/04-new-joker.png)

## 3. Name it and pick a rarity

On the left is a live preview of your card. On the right, fill in **Basics**:

- **Name:** `Heart Throb`. This is what players see.
- **Key:** `heart_throb`. This is the joker's id inside the mod. Use
  lowercase letters, numbers and underscores. Try not to change it after
  you've shared your mod, because the game uses it to remember the joker in
  saved runs.
- **Rarity:** Common. Rarer jokers show up less often in the shop.
- **Cost:** `5`. That's the price in the shop (it sells for about half).

![The preview card next to the Basics section](first-joker/05-basics.png)

Leave the **Compatibility** boxes ticked. They let Blueprint and Brainstorm
copy your joker, and let it get the Eternal and Perishable stickers on higher
stakes.

## 4. Give it some art

Under **Art** you can **Upload** a picture (png, jpg, gif or webp), or use a
**Placeholder**: a background colour with a big symbol on it.

For Heart Throb we used a placeholder with background `C8324B`, foreground
`FFF4E6`, and `♥` as the glyph. You can paste any emoji or symbol there.

![The Art section with a red heart placeholder](first-joker/06-art.png)

If you upload your own art, a picture that's 71 × 95 pixels (or a multiple of
that, like 142 × 190) fits the card best. Anything else gets cropped to fill
it. Small pixel art stays crisp.

## 5. Make it do something

This is the fun part. Effects are built out of **rules**, and every rule reads
like a sentence:

> **When** *something happens* **if** *something is true* **give** *a bonus*

Click **Add rule**, then set it up like this:

1. **When:** pick *a card is scored*. The rule now runs once for every card
   that scores in your hand.
2. **If:** open **Add condition**, pick *suit*, then choose *Hearts*.
3. **Give:** pick *+ mult* and type `4`.

![One rule: when a card is scored, if suit is Hearts, give +4 mult](first-joker/07-rule.png)

Look at the preview card. The description wrote itself:

<p align="center"><img src="first-joker/08-preview.png" width="220" alt="The card preview saying +4 Mult for each scored Heart"></p>

Wild cards count as Hearts too, just like with the game's own suit jokers.

### Add a second rule

Let's reward Flushes. Click **Add rule** again and set:

1. **When:** *a hand is scored*. This runs once per hand, after the cards score.
2. **If:** **Add condition** → *hand type*, then *contains* and *Flush*.
3. **Give:** *X mult* and `1.5`.

![Two rules: +4 mult per scored Heart, and X1.5 mult if the hand contains a Flush](first-joker/09-two-rules.png)

"Contains" means it also works for a Straight Flush or Flush House. Pick "is"
if you want exactly a Flush.

The preview now shows both lines:

<p align="center"><img src="first-joker/10-preview.png" width="220" alt="The finished card with both effects"></p>

A few handy things to know about rules:

- All the conditions in one rule must be true for it to fire.
- You can add more than one effect to a rule with **Add effect**, like
  *+ chips* and *+ mult* together.
- The dropdowns only offer things that make sense for the "when" you picked.
  For example, *retrigger* only shows up for *scoring cards can retrigger*.
- Want your own wording? Turn off **Auto** under **Description** and write it
  yourself. There's a cheat sheet for the colour tags.

## 6. Peek at the code (optional)

Click **View code** at the top of the mod page to see the Steamodded mod the app
wrote for you. You never need to touch it, but it's a nice way to learn how
mods work if you want to write Lua someday.

![The generated main.lua and manifest](first-joker/11-view-code.png)

## 7. Install it and play

Click **Install** at the top of the mod page. The app copies your mod into the
game's Mods folder, and the mod gets an *Installed* tag.

![The mod page after installing, with the Installed tag](first-joker/12-installed.png)

Now hit **Play Balatro**. In the main menu, **Mods** should list *My First Mod*,
and Heart Throb shows up in the shop like any other common joker. You can also
find it in **Collection → Jokers**.

Shops are random, so it might take a few rounds to see it. To test faster,
install **DebugPlus** from the **Browse** tab. It's a mod for mod makers that
lets you spawn any joker into your run.

### Changing it later

Go back to the Create tab and edit whatever you like. When the installed copy
is out of date, the mod card says *Needs reinstall*. Click **Reinstall** and
restart the game to see your changes.

## 8. Share it

Click **Export zip**. The app saves a `.zip` of your mod and opens the folder
it's in. Anyone can install that zip like a normal Steamodded mod by unzipping
it into their Mods folder. They don't need Balatro Mod Menu.

## Ideas to try next

- **Start from a template.** *Lucky Charm* shows chance effects ("1 in 4"),
  *Echo* shows retriggers, and *Piggy Bank* pays money at the end of the round.
- **Make it grow.** The *Snowball* template is a scaling joker: it gains
  +1 Mult every hand and keeps it. Look at its rules to see the *grow* and
  *give its* effects working together.
- **Custom rarities.** In the **Rarities** section of your mod you can make
  your own rarity, with its own name, colour and how often it shows up.
- **Custom cards.** The **Cards** section makes Tarot, Planet or Spectral style
  cards that enhance cards, change suits, give money and more.

For the full list of what the creator can do, see the
[joker creator spec](joker-creator.md).

## Something went wrong?

- **My mod isn't in the game's Mods list.** Check that Lovely and Steamodded
  are both installed (look in the **Installed** tab), then restart the game.
- **The game crashed.** After a crash the app shows a banner with the crash
  log and the mod it thinks caused it, with a button to turn that mod off.
  You can also click **Uninstall** on your mod's page to get back in. Then
  [open an issue](https://github.com/ayedat/balatro-mod-menu/issues) with the
  crash text, since the creator should never make a mod that crashes.
- **The joker does nothing.** Make sure it has at least one rule. The editor
  shows a yellow warning when it doesn't.
