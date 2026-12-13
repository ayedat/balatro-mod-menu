--- balatro mod menu: one-click test run.
---
--- The app writes plan.lua next to this file right before it starts Balatro,
--- and deletes this whole folder the next time you press Play. The plan is
--- read once, deleted straight away, and ignored when it is more than ten
--- minutes old, so a leftover copy of this mod does nothing.
---
--- While a test run is open the game does not save. Runs, unlocks, stats and
--- settings from this session are dropped, so your real saves stay as they
--- were.
---
--- Checked against Steamodded main (2026-12-13): SMODS.load_file,
--- SMODS.add_card, add_tag, SMODS.get_new_blind (newer) / get_new_boss
--- (older), args.deck_choice / stake_choice in Game:start_run, and
--- CardArea:change_size.

local BMM = { frozen = false, started = false, applied = false, shop_done = false }
local mod_path = (SMODS.current_mod and SMODS.current_mod.path) or ""

local function log(msg)
    if sendInfoMessage then
        pcall(sendInfoMessage, msg, "bmm-test-run")
    else
        print("[bmm-test-run] " .. msg)
    end
end

local function read_plan()
    local ok, chunk = pcall(SMODS.load_file, "plan.lua")
    if not ok or type(chunk) ~= "function" then
        return nil
    end
    local ok2, plan = pcall(chunk)
    local fs = SMODS.NFS or NFS
    if fs and fs.remove then
        pcall(fs.remove, mod_path .. "plan.lua")
    end
    if not ok2 or type(plan) ~= "table" then
        return nil
    end
    if type(plan.created) ~= "number" or math.abs(os.time() - plan.created) > 600 then
        log("plan.lua is stale, ignoring it")
        return nil
    end
    return plan
end

local plan = read_plan()
if not plan then
    return
end
BMM.plan = plan
log("test run plan loaded")

-- ---------------------------------------------------------------- saves --

-- Profile files live in "<n>/" (save.jkr, profile.jkr, meta.jkr) and the
-- game settings in settings.jkr. Mod configs and lovely logs are left alone.
local function blocked_path(path)
    return type(path) == "string" and (path:match("^%d+/") ~= nil or path == "settings.jkr")
end

local function freeze_saves()
    if BMM.frozen or not (G and G.SAVE_MANAGER and G.SAVE_MANAGER.channel) then
        return
    end
    local real = G.SAVE_MANAGER.channel
    -- Every save goes through this channel to the save thread. Only "kill"
    -- (used by restarts and the crash screen) still gets through.
    G.SAVE_MANAGER.channel = setmetatable({
        push = function(_, msg)
            if type(msg) == "table" and msg.type == "kill" then
                return real:push(msg)
            end
        end,
    }, {
        __index = function(_, k)
            local v = real[k]
            if type(v) == "function" then
                return function(_, ...)
                    return v(real, ...)
                end
            end
            return v
        end,
    })
    BMM.frozen = true
    log("saving is paused for this test run")
end

if love and love.filesystem then
    for _, name in ipairs({ "write", "append", "remove" }) do
        local ref = love.filesystem[name]
        if type(ref) == "function" then
            love.filesystem[name] = function(path, ...)
                if blocked_path(path) then
                    return true
                end
                return ref(path, ...)
            end
        end
    end
end

if type(compress_and_save) == "function" then
    local ref = compress_and_save
    function compress_and_save(path, ...)
        if blocked_path(path) then
            return
        end
        return ref(path, ...)
    end
end

if type(remove_save) == "function" then
    function remove_save() end
end

freeze_saves()

-- ---------------------------------------------------------- boss blind --

local function take_boss()
    local key = BMM.force_boss
    if key and G.P_BLINDS and G.P_BLINDS[key] then
        BMM.force_boss = nil
        return key
    end
end

if SMODS.get_new_blind then
    local ref = SMODS.get_new_blind
    SMODS.get_new_blind = function(kind, ...)
        if kind == "boss" then
            local key = take_boss()
            if key then
                return key
            end
        end
        return ref(kind, ...)
    end
end

if type(get_new_boss) == "function" then
    local ref = get_new_boss
    function get_new_boss(...)
        local key = take_boss()
        if key then
            return key
        end
        return ref(...)
    end
end

-- ------------------------------------------------------------ the run --

local function center(key)
    return key and G.P_CENTERS and G.P_CENTERS[key] or nil
end

local function find_challenge(key)
    if not key then
        return nil
    end
    if SMODS.Challenges and SMODS.Challenges[key] then
        return SMODS.Challenges[key]
    end
    for _, c in ipairs(G.CHALLENGES or {}) do
        if c.id == key or c.key == key then
            return c
        end
    end
end

local function start_test_run()
    freeze_saves()
    local stake = tonumber(plan.stake) or 1
    local args = { stake = stake, stake_choice = stake }
    local challenge = find_challenge(plan.challenge)
    if challenge then
        args.challenge = challenge
        args.stake = 1
        args.stake_choice = 1
    elseif plan.challenge then
        log("challenge " .. tostring(plan.challenge) .. " not found")
    end
    local deck = center(plan.deck)
    if deck and not challenge then
        args.deck_choice = { name = deck.name }
        if Back then
            G.GAME.viewed_back = Back(deck)
        end
    end
    BMM.force_boss = plan.blind
    log("starting the test run")
    G.FUNCS.start_run(nil, args)
end

local function make_room(area, n)
    if not area or not area.config or n <= 0 then
        return
    end
    local need = #area.cards + n - (area.config.card_limit or 0)
    if need > 0 then
        if area.change_size then
            area:change_size(need)
        else
            area.config.card_limit = (area.config.card_limit or 0) + need
        end
    end
end

local function each_known(keys, f)
    for _, key in ipairs(keys or {}) do
        local ok, err = pcall(f, key)
        if not ok then
            log("couldn't add " .. tostring(key) .. ": " .. tostring(err))
        end
    end
end

local function open_booster(key)
    local card = Card(
        G.play.T.x + G.play.T.w / 2 - G.CARD_W * 1.27 / 2,
        G.play.T.y + G.play.T.h / 2 - G.CARD_H * 1.27 / 2,
        G.CARD_W * 1.27,
        G.CARD_H * 1.27,
        G.P_CARDS.empty,
        G.P_CENTERS[key],
        { bypass_discovery_center = true, bypass_discovery_ui = true }
    )
    card.cost = 0
    card.from_tag = true
    G.FUNCS.use_card({ config = { ref_table = card } })
    card:start_materialize()
end

-- Half the deck: every second card, taking turns between the picks.
local function apply_card_mods(mods)
    if not mods or #mods == 0 or not G.playing_cards then
        return
    end
    local n = 0
    for i, card in ipairs(G.playing_cards) do
        if i % 2 == 0 then
            n = n + 1
            local m = mods[(n - 1) % #mods + 1]
            local ok, err = pcall(function()
                if m.kind == "enhancement" and center(m.key) then
                    card:set_ability(G.P_CENTERS[m.key], nil, true)
                elseif m.kind == "seal" then
                    card:set_seal(m.key, true, true)
                elseif m.kind == "edition" then
                    card:set_edition(m.key, true, true)
                end
            end)
            if not ok then
                log("couldn't apply " .. tostring(m.key) .. ": " .. tostring(err))
            end
        end
    end
end

local function apply_plan()
    if (tonumber(plan.dollars) or 0) > 0 and ease_dollars then
        ease_dollars(tonumber(plan.dollars), true)
    end
    each_known(plan.vouchers, function(key)
        if center(key) then
            G.GAME.used_vouchers[key] = true
            Card.apply_to_run(nil, G.P_CENTERS[key])
        end
    end)
    make_room(G.jokers, #(plan.jokers or {}))
    each_known(plan.jokers, function(key)
        if center(key) then
            SMODS.add_card({ key = key })
        end
    end)
    make_room(G.consumeables, #(plan.consumables or {}))
    each_known(plan.consumables, function(key)
        if center(key) then
            SMODS.add_card({ key = key })
        end
    end)
    each_known(plan.tags, function(key)
        if G.P_TAGS and G.P_TAGS[key] then
            local tag = Tag(key)
            add_tag(tag)
            tag:apply_to_run({ type = "immediate" })
        end
    end)
    apply_card_mods(plan.card_mods)
    local first = plan.boosters and plan.boosters[1]
    if first and center(first) then
        G.E_MANAGER:add_event(Event({
            trigger = "after",
            delay = 0.5,
            func = function()
                local ok, err = pcall(open_booster, first)
                if not ok then
                    log("couldn't open " .. first .. ": " .. tostring(err))
                end
                return true
            end,
        }))
    end
    log("test run is ready")
end

local main_menu_ref = Game.main_menu
function Game:main_menu(change_context)
    local ret = main_menu_ref(self, change_context)
    freeze_saves()
    if not BMM.started then
        BMM.started = true
        if not plan.menu_only then
            G.E_MANAGER:add_event(Event({
                trigger = "after",
                delay = 1,
                blocking = false,
                blockable = false,
                func = function()
                    start_test_run()
                    return true
                end,
            }))
        end
    end
    return ret
end

local update_ref = Game.update
function Game:update(dt)
    update_ref(self, dt)
    if not BMM.started or plan.menu_only then
        return
    end
    if not BMM.applied
        and G.STAGE == G.STAGES.RUN
        and G.STATE == G.STATES.BLIND_SELECT
        and G.blind_select
        and G.jokers
        and G.consumeables
    then
        BMM.applied = true
        G.E_MANAGER:add_event(Event({
            func = function()
                apply_plan()
                return true
            end,
        }))
    end
    -- Packs after the first one go in the first shop.
    if BMM.applied and not BMM.shop_done and G.STATE == G.STATES.SHOP and G.shop_booster then
        BMM.shop_done = true
        for i = 2, #(plan.boosters or {}) do
            local key = plan.boosters[i]
            if center(key) and SMODS.add_booster_to_shop then
                pcall(SMODS.add_booster_to_shop, key)
            end
        end
    end
end

BMM_TEST_RUN = BMM
