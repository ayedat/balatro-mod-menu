-- Fake just enough of Balatro + Steamodded to drive testrun.lua end to end.
-- Run as: lua testrun_harness.lua <dir>  (dir holds main.lua and plan.lua)
local dir = arg[1] .. "/"
local calls = {}
local function note(s) calls[#calls + 1] = s end

local function read(path)
    local f = io.open(path, "r")
    if not f then return nil end
    local s = f:read("*a")
    f:close()
    return s
end

NFS = { remove = function(p) note("remove " .. p:sub(#dir + 1)); os.remove(p) end }
SMODS = {
    current_mod = { path = dir },
    NFS = NFS,
    load_file = function(name)
        local src = read(dir .. name)
        if not src then return nil, "missing" end
        return (loadstring or load)(src)
    end,
    Challenges = { c_demo_hard = { id = "c_demo_hard" } },
    get_new_blind = function(kind) return "bl_vanilla_" .. kind end,
    add_card = function(t) note("add_card " .. t.key) end,
    add_booster_to_shop = function(key) note("shop booster " .. key) end,
}
function sendInfoMessage() end

local pushed = {}
local channel = { push = function(_, msg) pushed[#pushed + 1] = msg.type end }
local written = {}
love = { filesystem = {
    write = function(p) written[#written + 1] = p; return true end,
    append = function() return true end,
    remove = function(p) written[#written + 1] = "rm " .. p; return true end,
} }
function compress_and_save(p) written[#written + 1] = "cs " .. p end
function remove_save() written[#written + 1] = "remove_save" end

local events = {}
Event = function(t) return t end
G = {
    SAVE_MANAGER = { channel = channel },
    E_MANAGER = { add_event = function(_, e) events[#events + 1] = e end },
    P_CENTERS = {
        j_demo_snow = { name = "Snow" }, c_demo_gild = { name = "Gild" },
        v_demo_v = {}, b_blue = { name = "Blue Deck" }, p_demo_pack = {}, p_demo_pack2 = {},
        m_demo_glass = {},
    },
    P_BLINDS = { bl_demo_wall = {} },
    P_TAGS = { tag_demo_t = {} },
    P_CARDS = { empty = {} },
    CHALLENGES = {},
    GAME = { used_vouchers = {} },
    STAGES = { RUN = 2 }, STATES = { BLIND_SELECT = 7, SHOP = 5 },
    FUNCS = {
        start_run = function(_, args)
            note("start_run deck=" .. tostring(args.deck_choice and args.deck_choice.name)
                .. " stake=" .. tostring(args.stake)
                .. " challenge=" .. tostring(args.challenge and args.challenge.id))
            note("boss " .. SMODS.get_new_blind("boss"))
            note("next boss " .. SMODS.get_new_blind("boss"))
        end,
        use_card = function(e) note("open " .. e.config.ref_table.key) end,
    },
    play = { T = { x = 0, y = 0, w = 1, h = 1 } }, CARD_W = 1, CARD_H = 1,
    jokers = { cards = {}, config = { card_limit = 0 }, change_size = function(self, d) note("jokers +" .. d) end },
    consumeables = { cards = {}, config = { card_limit = 2 }, change_size = function(self, d) note("consumeables +" .. d) end },
}
G.playing_cards = {}
for i = 1, 6 do
    G.playing_cards[i] = {
        set_ability = function(_, c) note("card" .. i .. " enh") end,
        set_seal = function(_, k) note("card" .. i .. " seal " .. k) end,
        set_edition = function(_, k) note("card" .. i .. " edition " .. k) end,
    }
end
Back = function(c) return { name = c.name } end
Card = setmetatable({
    apply_to_run = function(_, c) note("redeem voucher") end,
}, { __call = function(_, x, y, w, h, front, center)
    for k, v in pairs(G.P_CENTERS) do if v == center then return { key = k, start_materialize = function() end } end end
end })
Tag = function(key) return { key = key, apply_to_run = function(self, ctx) note("tag " .. key .. " " .. ctx.type) end } end
function add_tag(t) note("add_tag " .. t.key) end
function ease_dollars(n) note("dollars " .. n) end

Game = { main_menu = function() note("menu") end, update = function() end }

dofile(dir .. "main.lua")

local function run_events()
    while #events > 0 do
        local e = table.remove(events, 1)
        e.func()
    end
end

-- saves blocked from load on
G.SAVE_MANAGER.channel:push({ type = "save_run" })
G.SAVE_MANAGER.channel:push({ type = "kill" })
love.filesystem.write("1/save.jkr", "x")
love.filesystem.write("settings.jkr", "x")
love.filesystem.write("config/foo.jkr", "x")
compress_and_save("2/profile.jkr")
remove_save()

Game:main_menu()
run_events()
G.STAGE = G.STAGES.RUN
G.STATE = G.STATES.BLIND_SELECT
G.blind_select = {}
Game:update(0)
run_events()
Game:update(0)
run_events()
G.STATE = G.STATES.SHOP
G.shop_booster = {}
Game:update(0)
Game:update(0)
Game:main_menu()
run_events()

print("pushed=" .. table.concat(pushed, ","))
print("written=" .. table.concat(written, ","))
print("plan_left=" .. tostring(read(dir .. "plan.lua") ~= nil))
for _, c in ipairs(calls) do print(c) end
