# Code view

The Create tab makes Steamodded Lua from blocks. The code view lets you see that
Lua and add your own when the blocks aren't enough.

## Where it is

- **Each item** (joker, card, card type, rarity, deck, voucher, challenge, tag,
  blind, booster, enhancement, seal, edition, suit) has a **Code** section under
  its editor.
- **Mod code** sits under the mod's own fields, on the mod page.
- **View code** on the mod page shows the whole `main.lua`.

Ranks, sounds and texture patches don't have their own code section. Use Mod
code for those.

## Three ways to add code

### 1. Extra fields

Lines that go inside the item's `SMODS.X { ... }` table, written like table
fields:

```lua
in_pool = function(self, args)
  return G.GAME.round_resets.ante >= 2
end,
add_to_deck = function(self, card, from_debuff)
  G.hand:change_size(1)
end,
```

If you write a field the blocks already make (`calculate`, `config`,
`loc_vars`, `cost`, ...), yours replaces it. `key` can't be replaced.

### 2. Run after it's made

Statements that run once, right after Steamodded registers the item. `obj` is
the item. The usual trick is to wrap a function the blocks made:

```lua
local from_blocks = obj.calculate
obj.calculate = function(self, card, context)
  local ret = from_blocks and from_blocks(self, card, context)
  if context.joker_main and #G.jokers.cards == 1 then
    return { xmult = 2 }
  end
  return ret
end
```

**Add to calculate** drops that template in.

Both of these stay when you change the blocks, so you can keep using the blocks
for the simple parts.

### 3. Write it by hand

**Write this … by hand** copies the item's full Lua into an editor. From then on
that text ships as-is and the item's blocks are ignored (a banner says so). Art
still ships with it, under the item's key, so keep the key the same.

**Go back to blocks** throws your hand-written code away and uses the blocks
again.

## Mod code

Runs before every item, so it's the place for helper functions and hooks:

```lua
local function count_suit(suit)
  local n = 0
  for _, c in ipairs(G.playing_cards or {}) do
    if c:is_suit(suit) then n = n + 1 end
  end
  return n
end
```

A `local` here is visible to the items' code below it, since it's all one
`main.lua`.

## Error checking

Every editor checks Lua syntax as you type (Lua 5.1 with LuaJIT extras like
`goto`, which is what Balatro runs). Errors show as a red underline and a list
under the editor. Install, export and share refuse to run while any code has an
error, and take you to it.

This only checks syntax. Code that names something that doesn't exist will
still fail in game, so test it in a run.

## Tips

- Your mod's prefix can change (a remix gets a new one). Use
  `SMODS.current_mod.prefix` instead of typing it. On remix, the app does
  rewrite `oldprefix_` to `newprefix_` in your code where it starts a word.
- Code is saved in the project, so it goes along with share, remix and
  `balatro-mod-menu.json`.
- Remixed projects can carry someone else's code. Installing any mod runs its
  Lua, so read it if you don't trust where it came from.

## How it's built

`crates/mm-core/src/creator/code.rs`. Items without hand-written code produce
exactly the Lua they did before, so installed mods don't show "needs
reinstall". Syntax checks use [full_moon](https://github.com/Kampfkarren/full-moon).
The editor is CodeMirror 6, loaded only when a code editor is first shown.
