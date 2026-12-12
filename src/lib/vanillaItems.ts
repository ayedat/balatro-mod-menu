// Vanilla center keys for the ItemRef picker. Names are typed by hand (no
// game-text dump). A few keys were confirmed in Steamodded `main` on
// 2026-12-12 (`src/utils.lua`): `j_joker`, `j_ring_master` (Showman),
// `j_oops`, `j_four_fingers`, `j_shortcut`, `j_shoot_the_moon`, `j_baron`,
// `j_reserved_parking`, `j_raised_fist`. The rest of the catalog is the
// game's own keys; Steamodded does not list them.
//
// Class prefixes checked in `src/game_object.lua` and
// `src/game_objects/blind.lua`: j, c, v, b, bl, tag, p. SMODS prepends the
// class prefix after the mod prefix, so a mod item's runtime key is
// `<class>_<modprefix>_<key>` (for example `j_demo_cool`).

export type ItemKind = "joker" | "consumable" | "voucher" | "deck" | "blind" | "tag" | "booster";

export interface VanillaItem {
  key: string;
  name: string;
}

/** Class prefix SMODS writes in front of the mod prefix. No trailing underscore. */
export const CLASS_PREFIX: Record<ItemKind, string> = {
  joker: "j",
  consumable: "c",
  voucher: "v",
  deck: "b",
  blind: "bl",
  tag: "tag",
  booster: "p",
};

export const ART_SIZE: Record<"card" | "tag", { px: number; py: number }> = {
  card: { px: 71, py: 95 },
  tag: { px: 34, py: 34 },
};

export function artSize(kind: "joker" | "consumable" | "deck" | "voucher" | "tag"): { px: number; py: number } {
  return kind === "tag" ? ART_SIZE.tag : ART_SIZE.card;
}

const JOKERS: VanillaItem[] = [
  ["j_joker", "Joker"],
  ["j_greedy_joker", "Greedy Joker"],
  ["j_lusty_joker", "Lusty Joker"],
  ["j_wrathful_joker", "Wrathful Joker"],
  ["j_gluttenous_joker", "Gluttonous Joker"],
  ["j_jolly", "Jolly Joker"],
  ["j_zany", "Zany Joker"],
  ["j_mad", "Mad Joker"],
  ["j_crazy", "Crazy Joker"],
  ["j_droll", "Droll Joker"],
  ["j_sly", "Sly Joker"],
  ["j_wily", "Wily Joker"],
  ["j_clever", "Clever Joker"],
  ["j_devious", "Devious Joker"],
  ["j_crafty", "Crafty Joker"],
  ["j_half", "Half Joker"],
  ["j_stencil", "Joker Stencil"],
  ["j_four_fingers", "Four Fingers"],
  ["j_mime", "Mime"],
  ["j_credit_card", "Credit Card"],
  ["j_ceremonial", "Ceremonial Dagger"],
  ["j_banner", "Banner"],
  ["j_mystic_summit", "Mystic Summit"],
  ["j_marble", "Marble Joker"],
  ["j_loyalty_card", "Loyalty Card"],
  ["j_8_ball", "8 Ball"],
  ["j_misprint", "Misprint"],
  ["j_dusk", "Dusk"],
  ["j_raised_fist", "Raised Fist"],
  ["j_chaos", "Chaos the Clown"],
  ["j_fibonacci", "Fibonacci"],
  ["j_steel_joker", "Steel Joker"],
  ["j_scary_face", "Scary Face"],
  ["j_abstract", "Abstract Joker"],
  ["j_delayed_grat", "Delayed Gratification"],
  ["j_hack", "Hack"],
  ["j_pareidolia", "Pareidolia"],
  ["j_gros_michel", "Gros Michel"],
  ["j_even_steven", "Even Steven"],
  ["j_odd_todd", "Odd Todd"],
  ["j_scholar", "Scholar"],
  ["j_business", "Business Card"],
  ["j_supernova", "Supernova"],
  ["j_ride_the_bus", "Ride the Bus"],
  ["j_space", "Space Joker"],
  ["j_egg", "Egg"],
  ["j_burglar", "Burglar"],
  ["j_blackboard", "Blackboard"],
  ["j_runner", "Runner"],
  ["j_ice_cream", "Ice Cream"],
  ["j_dna", "DNA"],
  ["j_splash", "Splash"],
  ["j_blue_joker", "Blue Joker"],
  ["j_sixth_sense", "Sixth Sense"],
  ["j_constellation", "Constellation"],
  ["j_hiker", "Hiker"],
  ["j_faceless", "Faceless Joker"],
  ["j_green_joker", "Green Joker"],
  ["j_superposition", "Superposition"],
  ["j_todo_list", "To Do List"],
  ["j_cavendish", "Cavendish"],
  ["j_card_sharp", "Card Sharp"],
  ["j_red_card", "Red Card"],
  ["j_madness", "Madness"],
  ["j_square", "Square Joker"],
  ["j_seance", "Seance"],
  ["j_riff_raff", "Riff-Raff"],
  ["j_vampire", "Vampire"],
  ["j_shortcut", "Shortcut"],
  ["j_hologram", "Hologram"],
  ["j_vagabond", "Vagabond"],
  ["j_baron", "Baron"],
  ["j_cloud_9", "Cloud 9"],
  ["j_rocket", "Rocket"],
  ["j_obelisk", "Obelisk"],
  ["j_midas_mask", "Midas Mask"],
  ["j_luchador", "Luchador"],
  ["j_photograph", "Photograph"],
  ["j_gift", "Gift Card"],
  ["j_turtle_bean", "Turtle Bean"],
  ["j_erosion", "Erosion"],
  ["j_reserved_parking", "Reserved Parking"],
  ["j_mail", "Mail-In Rebate"],
  ["j_to_the_moon", "To the Moon"],
  ["j_hallucination", "Hallucination"],
  ["j_fortune_teller", "Fortune Teller"],
  ["j_juggler", "Juggler"],
  ["j_drunkard", "Drunkard"],
  ["j_stone", "Stone Joker"],
  ["j_golden", "Golden Joker"],
  ["j_lucky_cat", "Lucky Cat"],
  ["j_baseball", "Baseball Card"],
  ["j_bull", "Bull"],
  ["j_diet_cola", "Diet Cola"],
  ["j_trading", "Trading Card"],
  ["j_flash", "Flash Card"],
  ["j_popcorn", "Popcorn"],
  ["j_trousers", "Spare Trousers"],
  ["j_ancient", "Ancient Joker"],
  ["j_ramen", "Ramen"],
  ["j_walkie_talkie", "Walkie Talkie"],
  ["j_selzer", "Seltzer"],
  ["j_castle", "Castle"],
  ["j_smiley", "Smiley Face"],
  ["j_campfire", "Campfire"],
  ["j_golden_ticket", "Golden Ticket"],
  ["j_mr_bones", "Mr. Bones"],
  ["j_acrobat", "Acrobat"],
  ["j_sock_and_buskin", "Sock and Buskin"],
  ["j_swashbuckler", "Swashbuckler"],
  ["j_troubadour", "Troubadour"],
  ["j_certificate", "Certificate"],
  ["j_smeared", "Smeared Joker"],
  ["j_throwback", "Throwback"],
  ["j_hanging_chad", "Hanging Chad"],
  ["j_rough_gem", "Rough Gem"],
  ["j_bloodstone", "Bloodstone"],
  ["j_arrowhead", "Arrowhead"],
  ["j_onyx_agate", "Onyx Agate"],
  ["j_glass", "Glass Joker"],
  ["j_ring_master", "Showman"],
  ["j_flower_pot", "Flower Pot"],
  ["j_blueprint", "Blueprint"],
  ["j_wee", "Wee Joker"],
  ["j_merry_andy", "Merry Andy"],
  ["j_oops", "Oops! All 6s"],
  ["j_idol", "The Idol"],
  ["j_seeing_double", "Seeing Double"],
  ["j_matador", "Matador"],
  ["j_hit_the_road", "Hit the Road"],
  ["j_duo", "The Duo"],
  ["j_trio", "The Trio"],
  ["j_family", "The Family"],
  ["j_order", "The Order"],
  ["j_tribe", "The Tribe"],
  ["j_stuntman", "Stuntman"],
  ["j_invisible", "Invisible Joker"],
  ["j_brainstorm", "Brainstorm"],
  ["j_satellite", "Satellite"],
  ["j_shoot_the_moon", "Shoot the Moon"],
  ["j_drivers_license", "Driver's License"],
  ["j_cartomancer", "Cartomancer"],
  ["j_astronomer", "Astronomer"],
  ["j_burnt", "Burnt Joker"],
  ["j_bootstraps", "Bootstraps"],
  ["j_caino", "Canio"],
  ["j_triboulet", "Triboulet"],
  ["j_yorick", "Yorick"],
  ["j_chicot", "Chicot"],
  ["j_perkeo", "Perkeo"],
].map(([key, name]) => ({ key, name }));

const CONSUMABLES: VanillaItem[] = [
  ["c_fool", "The Fool"],
  ["c_magician", "The Magician"],
  ["c_high_priestess", "The High Priestess"],
  ["c_empress", "The Empress"],
  ["c_emperor", "The Emperor"],
  ["c_heirophant", "The Hierophant"],
  ["c_lovers", "The Lovers"],
  ["c_chariot", "The Chariot"],
  ["c_justice", "Justice"],
  ["c_hermit", "The Hermit"],
  ["c_wheel_of_fortune", "The Wheel of Fortune"],
  ["c_strength", "Strength"],
  ["c_hanged_man", "The Hanged Man"],
  ["c_death", "Death"],
  ["c_temperance", "Temperance"],
  ["c_devil", "The Devil"],
  ["c_tower", "The Tower"],
  ["c_star", "The Star"],
  ["c_moon", "The Moon"],
  ["c_sun", "The Sun"],
  ["c_judgement", "Judgement"],
  ["c_world", "The World"],
  ["c_mercury", "Mercury"],
  ["c_venus", "Venus"],
  ["c_earth", "Earth"],
  ["c_mars", "Mars"],
  ["c_jupiter", "Jupiter"],
  ["c_saturn", "Saturn"],
  ["c_uranus", "Uranus"],
  ["c_neptune", "Neptune"],
  ["c_pluto", "Pluto"],
  ["c_planet_x", "Planet X"],
  ["c_ceres", "Ceres"],
  ["c_eris", "Eris"],
  ["c_familiar", "Familiar"],
  ["c_grim", "Grim"],
  ["c_incantation", "Incantation"],
  ["c_talisman", "Talisman"],
  ["c_aura", "Aura"],
  ["c_wraith", "Wraith"],
  ["c_sigil", "Sigil"],
  ["c_ouija", "Ouija"],
  ["c_ectoplasm", "Ectoplasm"],
  ["c_immolate", "Immolate"],
  ["c_ankh", "Ankh"],
  ["c_deja_vu", "Deja Vu"],
  ["c_hex", "Hex"],
  ["c_trance", "Trance"],
  ["c_medium", "Medium"],
  ["c_cryptid", "Cryptid"],
  ["c_soul", "The Soul"],
  ["c_black_hole", "Black Hole"],
].map(([key, name]) => ({ key, name }));

const VOUCHERS: VanillaItem[] = [
  ["v_overstock_norm", "Overstock"],
  ["v_overstock_plus", "Overstock Plus"],
  ["v_clearance_sale", "Clearance Sale"],
  ["v_liquidation", "Liquidation"],
  ["v_hone", "Hone"],
  ["v_glow_up", "Glow Up"],
  ["v_reroll_surplus", "Reroll Surplus"],
  ["v_reroll_glut", "Reroll Glut"],
  ["v_crystal_ball", "Crystal Ball"],
  ["v_omen_globe", "Omen Globe"],
  ["v_telescope", "Telescope"],
  ["v_observatory", "Observatory"],
  ["v_grabber", "Grabber"],
  ["v_nacho_tong", "Nacho Tong"],
  ["v_wasteful", "Wasteful"],
  ["v_recyclomancy", "Recyclomancy"],
  ["v_tarot_merchant", "Tarot Merchant"],
  ["v_tarot_tycoon", "Tarot Tycoon"],
  ["v_planet_merchant", "Planet Merchant"],
  ["v_planet_tycoon", "Planet Tycoon"],
  ["v_seed_money", "Seed Money"],
  ["v_money_tree", "Money Tree"],
  ["v_blank", "Blank"],
  ["v_antimatter", "Antimatter"],
  ["v_magic_trick", "Magic Trick"],
  ["v_illusion", "Illusion"],
  ["v_hieroglyph", "Hieroglyph"],
  ["v_petroglyph", "Petroglyph"],
  ["v_directors_cut", "Director's Cut"],
  ["v_retcon", "Retcon"],
  ["v_paint_brush", "Paint Brush"],
  ["v_palette", "Palette"],
].map(([key, name]) => ({ key, name }));

const DECKS: VanillaItem[] = [
  ["b_red", "Red Deck"],
  ["b_blue", "Blue Deck"],
  ["b_yellow", "Yellow Deck"],
  ["b_green", "Green Deck"],
  ["b_black", "Black Deck"],
  ["b_magic", "Magic Deck"],
  ["b_nebula", "Nebula Deck"],
  ["b_ghost", "Ghost Deck"],
  ["b_abandoned", "Abandoned Deck"],
  ["b_checkered", "Checkered Deck"],
  ["b_zodiac", "Zodiac Deck"],
  ["b_painted", "Painted Deck"],
  ["b_anaglyph", "Anaglyph Deck"],
  ["b_plasma", "Plasma Deck"],
  ["b_erratic", "Erratic Deck"],
].map(([key, name]) => ({ key, name }));

const BLINDS: VanillaItem[] = [
  ["bl_small", "Small Blind"],
  ["bl_big", "Big Blind"],
  ["bl_hook", "The Hook"],
  ["bl_ox", "The Ox"],
  ["bl_house", "The House"],
  ["bl_wall", "The Wall"],
  ["bl_wheel", "The Wheel"],
  ["bl_arm", "The Arm"],
  ["bl_club", "The Club"],
  ["bl_fish", "The Fish"],
  ["bl_psychic", "The Psychic"],
  ["bl_goad", "The Goad"],
  ["bl_water", "The Water"],
  ["bl_window", "The Window"],
  ["bl_manacle", "The Manacle"],
  ["bl_eye", "The Eye"],
  ["bl_mouth", "The Mouth"],
  ["bl_plant", "The Plant"],
  ["bl_serpent", "The Serpent"],
  ["bl_pillar", "The Pillar"],
  ["bl_needle", "The Needle"],
  ["bl_head", "The Head"],
  ["bl_tooth", "The Tooth"],
  ["bl_flint", "The Flint"],
  ["bl_mark", "The Mark"],
  ["bl_final_acorn", "Amber Acorn"],
  ["bl_final_leaf", "Verdant Leaf"],
  ["bl_final_vessel", "Violet Vessel"],
  ["bl_final_heart", "Crimson Heart"],
  ["bl_final_bell", "Cerulean Bell"],
].map(([key, name]) => ({ key, name }));

const TAGS: VanillaItem[] = [
  ["tag_uncommon", "Uncommon Tag"],
  ["tag_rare", "Rare Tag"],
  ["tag_negative", "Negative Tag"],
  ["tag_foil", "Foil Tag"],
  ["tag_holo", "Holographic Tag"],
  ["tag_polychrome", "Polychrome Tag"],
  ["tag_investment", "Investment Tag"],
  ["tag_voucher", "Voucher Tag"],
  ["tag_boss", "Boss Tag"],
  ["tag_standard", "Standard Tag"],
  ["tag_charm", "Charm Tag"],
  ["tag_meteor", "Meteor Tag"],
  ["tag_buffoon", "Buffoon Tag"],
  ["tag_handy", "Handy Tag"],
  ["tag_garbage", "Garbage Tag"],
  ["tag_ethereal", "Ethereal Tag"],
  ["tag_coupon", "Coupon Tag"],
  ["tag_double", "Double Tag"],
  ["tag_juggle", "Juggle Tag"],
  ["tag_d_six", "D6 Tag"],
  ["tag_top_up", "Top-up Tag"],
  ["tag_skip", "Speed Tag"],
  ["tag_orbital", "Orbital Tag"],
  ["tag_economy", "Economy Tag"],
].map(([key, name]) => ({ key, name }));

function packs(kind: string, label: string, normal: number, jumbo: number, mega: number): VanillaItem[] {
  const out: VanillaItem[] = [];
  for (let i = 1; i <= normal; i += 1) out.push({ key: `p_${kind}_normal_${i}`, name: `${label} Pack` });
  for (let i = 1; i <= jumbo; i += 1) out.push({ key: `p_${kind}_jumbo_${i}`, name: `Jumbo ${label} Pack` });
  for (let i = 1; i <= mega; i += 1) out.push({ key: `p_${kind}_mega_${i}`, name: `Mega ${label} Pack` });
  return out;
}

const BOOSTERS: VanillaItem[] = [
  ...packs("arcana", "Arcana", 4, 2, 2),
  ...packs("celestial", "Celestial", 4, 2, 2),
  ...packs("spectral", "Spectral", 2, 1, 1),
  ...packs("standard", "Standard", 4, 2, 2),
  ...packs("buffoon", "Buffoon", 2, 1, 1),
];

export const VANILLA_ITEMS: Record<ItemKind, readonly VanillaItem[]> = {
  joker: JOKERS,
  consumable: CONSUMABLES,
  voucher: VOUCHERS,
  deck: DECKS,
  blind: BLINDS,
  tag: TAGS,
  booster: BOOSTERS,
};

const VANILLA_BY_KIND = new Map<ItemKind, Map<string, string>>(
  (Object.keys(VANILLA_ITEMS) as ItemKind[]).map((kind) => [kind, new Map(VANILLA_ITEMS[kind].map((item) => [item.key, item.name]))]),
);

export function vanillaName(kind: ItemKind, key: string): string | null {
  return VANILLA_BY_KIND.get(kind)?.get(key) ?? null;
}

export function isVanillaKey(kind: ItemKind, key: string): boolean {
  return VANILLA_BY_KIND.get(kind)?.has(key) ?? false;
}

export interface PickerRow {
  source: "vanilla" | "mod";
  key: string;
  name: string;
}

/** Mod rows first, then vanilla matches. Caps the vanilla half so 150 jokers stay usable. */
export function pickerRows(
  kind: ItemKind,
  query: string,
  modItems: readonly { key: string; name: string }[],
  limit = 40,
): { rows: PickerRow[]; hidden: number } {
  const q = query.trim().toLowerCase();
  const hit = (key: string, name: string) => !q || key.toLowerCase().includes(q) || name.toLowerCase().includes(q);
  const mod = modItems.filter((item) => hit(item.key, item.name)).map((item) => ({ source: "mod" as const, key: item.key, name: item.name || item.key }));
  const vanilla = VANILLA_ITEMS[kind].filter((item) => hit(item.key, item.name));
  const room = Math.max(0, limit - mod.length);
  return {
    rows: [...mod, ...vanilla.slice(0, room).map((item) => ({ source: "vanilla" as const, key: item.key, name: item.name }))],
    hidden: Math.max(0, vanilla.length - room),
  };
}

/** Rank key SMODS.Rank uses (`v.value` in `initial_deck`). 10 stays "10"; faces are names. */
export function rankObjectKey(rank: number): string {
  if (rank === 11) return "Jack";
  if (rank === 12) return "Queen";
  if (rank === 13) return "King";
  if (rank === 14) return "Ace";
  return String(rank);
}

/** `card_key` on SMODS.Rank. 10 is "T". Used by challenge `yes_ranks`. */
export function rankCardKey(rank: number): string {
  if (rank === 10) return "T";
  if (rank === 11) return "J";
  if (rank === 12) return "Q";
  if (rank === 13) return "K";
  if (rank === 14) return "A";
  return String(rank);
}

const SUIT_CARD: Record<string, string> = { Spades: "S", Hearts: "H", Clubs: "C", Diamonds: "D" };

export function suitCardKey(suit: string): string {
  return SUIT_CARD[suit] ?? suit;
}
