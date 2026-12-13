<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { blurbOf } from "./creatorLabels";
  import { onDestroy, untrack } from "svelte";
  import { api, errText } from "./api";
  import { backdropClose, modal } from "./modal";
  import { app } from "./state.svelte";
  import Icon from "./Icon.svelte";
  import BlindCard from "./BlindCard.svelte";
  import BlindEditor from "./BlindEditor.svelte";
  import BoosterCard from "./BoosterCard.svelte";
  import BoosterEditor from "./BoosterEditor.svelte";
  import CardTypeEditor from "./CardTypeEditor.svelte";
  import ChallengeCard from "./ChallengeCard.svelte";
  import ChallengeEditor from "./ChallengeEditor.svelte";
  import ConsumableCard from "./ConsumableCard.svelte";
  import ConsumableEditor from "./ConsumableEditor.svelte";
  import DeckCard from "./DeckCard.svelte";
  import DeckEditor from "./DeckEditor.svelte";
  import EditionCard from "./EditionCard.svelte";
  import EditionEditor from "./EditionEditor.svelte";
  import RankCard from "./RankCard.svelte";
  import RankEditor from "./RankEditor.svelte";
  import SoundCard from "./SoundCard.svelte";
  import SoundEditor from "./SoundEditor.svelte";
  import SuitCard from "./SuitCard.svelte";
  import SuitEditor from "./SuitEditor.svelte";
  import TextureCard from "./TextureCard.svelte";
  import TextureEditor from "./TextureEditor.svelte";
  import EnhancementCard from "./EnhancementCard.svelte";
  import EnhancementEditor from "./EnhancementEditor.svelte";
  import JokerCard from "./JokerCard.svelte";
  import JokerEditor from "./JokerEditor.svelte";
  import ItemCodePanel from "./ItemCodePanel.svelte";
  import CodeEditor from "./CodeEditor.svelte";
  import RarityEditor from "./RarityEditor.svelte";
  import SealCard from "./SealCard.svelte";
  import SealEditor from "./SealEditor.svelte";
  import TagCard from "./TagCard.svelte";
  import TagEditor from "./TagEditor.svelte";
  import VoucherCard from "./VoucherCard.svelte";
  import VoucherEditor from "./VoucherEditor.svelte";
  import ShareDialog from "./ShareDialog.svelte";
  import TestRunDialog, { type TestFocus } from "./TestRunDialog.svelte";
  import {
    blankBlind,
    blankBooster,
    blankChallenge,
    blankConsumable,
    blankConsumableType,
    blankDeck,
    blankEdition,
    blankEnhancement,
    blankJoker,
    blankRarity,
    blankRank,
    blankSeal,
    blankSound,
    blankSuit,
    blankTag,
    blankTexture,
    blankVoucher,
    blindTemplateChoices,
    boosterTemplateChoices,
    cardTemplateChoices,
    challengeTemplateChoices,
    consumableFromTemplate,
    cssHex,
    deckTemplateChoices,
    describeBlind,
    describeBooster,
    describeConsumable,
    describeDeck,
    describeEdition,
    describeEnhancement,
    describeJoker,
    describeSeal,
    describeTag,
    describeVoucher,
    editionTemplateChoices,
    enhancementTemplateChoices,
    jokerFromTemplate,
    newBlindFromTemplate,
    newBoosterFromTemplate,
    newChallengeFromTemplate,
    newDeckFromTemplate,
    newEditionFromTemplate,
    newEnhancementFromTemplate,
    newRankFromTemplate,
    newSealFromTemplate,
    newSuitFromTemplate,
    newTagFromTemplate,
    newVoucherFromTemplate,
    parseSaveError,
    rankTemplateChoices,
    sealTemplateChoices,
    suitTemplateChoices,
    tagTemplateChoices,
    takenChallengeKeys,
    takenItemKeys,
    templateChoices,
    voucherTemplateChoices,
    withCreatorDefaults,
    type FieldError,
  } from "./creator";
  import type { CodeList, CreatorBuild, CreatorMod, CreatorStatus, ItemCode, LuaProblem } from "./types";

  interface Props {
    mod: CreatorMod;
    status: CreatorStatus | null;
    onback: () => void;
    onsaved: (mod: CreatorMod) => void;
    onstatus: (status: CreatorStatus) => void;
    ondeleted: () => void;
  }

  let { mod, status, onback, onsaved, onstatus, ondeleted }: Props = $props();

  let draft = $state(untrack(() => withCreatorDefaults(structuredClone($state.snapshot(mod)) as CreatorMod)));
  let section = $state<"jokers" | "cards" | "types" | "rarities" | "decks" | "vouchers" | "challenges" | "tags" | "blinds" | "boosters" | "enhancements" | "seals" | "editions" | "suits" | "sounds" | "textures">("jokers");
  let jokerIndex = $state<number | null>(null);
  let cardIndex = $state<number | null>(null);
  let typeIndex = $state<number | null>(null);
  let rarityIndex = $state<number | null>(null);
  let deckIndex = $state<number | null>(null);
  let voucherIndex = $state<number | null>(null);
  let challengeIndex = $state<number | null>(null);
  let tagIndex = $state<number | null>(null);
  let blindIndex = $state<number | null>(null);
  let boosterIndex = $state<number | null>(null);
  let enhancementIndex = $state<number | null>(null);
  let sealIndex = $state<number | null>(null);
  let editionIndex = $state<number | null>(null);
  let suitIndex = $state<number | null>(null);
  let rankIndex = $state<number | null>(null);
  let soundIndex = $state<number | null>(null);
  let textureIndex = $state<number | null>(null);
  let fieldError = $state<FieldError | null>(null);
  let saveState = $state<"idle" | "pending" | "saving" | "saved" | "error">("idle");
  let busy = $state<string | null>(null);
  let confirmingDelete = $state(false);
  let picking = $state(false);
  let pickingCards = $state(false);
  let pickingDecks = $state(false);
  let pickingVouchers = $state(false);
  let pickingChallenges = $state(false);
  let pickingTags = $state(false);
  let pickingBlinds = $state(false);
  let pickingBoosters = $state(false);
  let pickingEnhancements = $state(false);
  let pickingSeals = $state(false);
  let pickingEditions = $state(false);
  let pickingSuits = $state(false);
  let pickingRanks = $state(false);
  let codeOpen = $state(false);
  let codeBusy = $state(false);
  let code = $state<CreatorBuild | null>(null);
  let art = $state<Record<string, string | null>>({});
  let artMirror: Record<string, string | null> = {};
  let generation = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const templates = templateChoices();
  const cardTemplates = cardTemplateChoices();
  const deckTemplates = deckTemplateChoices();
  const voucherTemplates = voucherTemplateChoices();
  const challengeTemplates = challengeTemplateChoices();
  const tagTemplates = tagTemplateChoices();
  const blindTemplates = blindTemplateChoices();
  const boosterTemplates = boosterTemplateChoices();
  const enhancementTemplates = enhancementTemplateChoices();
  const sealTemplates = sealTemplateChoices();
  const editionTemplates = editionTemplateChoices();
  const suitTemplates = suitTemplateChoices();
  const rankTemplates = rankTemplateChoices();

  const editing = $derived(jokerIndex !== null ? draft.jokers[jokerIndex] : null);
  const editingCard = $derived(cardIndex !== null ? draft.consumables[cardIndex] : null);
  const editingType = $derived(typeIndex !== null ? draft.consumable_types[typeIndex] : null);
  const editingRarity = $derived(rarityIndex !== null ? draft.rarities[rarityIndex] : null);
  const editingDeck = $derived(deckIndex !== null ? draft.decks[deckIndex] : null);
  const editingVoucher = $derived(voucherIndex !== null ? draft.vouchers[voucherIndex] : null);
  const editingChallenge = $derived(challengeIndex !== null ? draft.challenges[challengeIndex] : null);
  const editingTag = $derived(tagIndex !== null ? draft.tags[tagIndex] : null);
  const editingBlind = $derived(blindIndex !== null ? draft.blinds[blindIndex] : null);
  const editingBooster = $derived(boosterIndex !== null ? draft.boosters[boosterIndex] : null);
  const editingEnhancement = $derived(enhancementIndex !== null ? draft.enhancements[enhancementIndex] : null);
  const editingSeal = $derived(sealIndex !== null ? draft.seals[sealIndex] : null);
  const editingEdition = $derived(editionIndex !== null ? draft.editions[editionIndex] : null);
  const editingSuit = $derived(suitIndex !== null ? draft.suits[suitIndex] : null);
  const editingRank = $derived(rankIndex !== null ? draft.ranks[rankIndex] : null);
  const editingSound = $derived(soundIndex !== null ? draft.sounds[soundIndex] : null);
  const editingTexture = $derived(textureIndex !== null ? draft.textures[textureIndex] : null);

  // the item on screen, when its kind can carry hand-written Lua
  type CodeTarget = { list: CodeList; index: number; kind: string; item: { key: string; name?: string; code?: ItemCode } };
  const codeTarget = $derived.by((): CodeTarget | null => {
    const pick = (list: CodeList, index: number | null, kind: string): CodeTarget | null => {
      if (index === null) return null;
      const item = (draft[list] as { key: string; name?: string; code?: ItemCode }[])[index];
      return item ? { list, index, kind, item } : null;
    };
    return (
      pick("jokers", jokerIndex, "joker") ??
      pick("consumables", cardIndex, "card") ??
      pick("consumable_types", typeIndex, "card type") ??
      pick("rarities", rarityIndex, "rarity") ??
      pick("decks", deckIndex, "deck") ??
      pick("vouchers", voucherIndex, "voucher") ??
      pick("challenges", challengeIndex, "challenge") ??
      pick("tags", tagIndex, "tag") ??
      pick("blinds", blindIndex, "blind") ??
      pick("boosters", boosterIndex, "pack") ??
      pick("enhancements", enhancementIndex, "enhancement") ??
      pick("seals", sealIndex, "seal") ??
      pick("editions", editionIndex, "edition") ??
      pick("suits", suitIndex, "suit")
    );
  });

  const CODE_LIST_KIND: Record<CodeList, Parameters<typeof focusItem>[0]> = {
    jokers: "joker",
    consumables: "card",
    consumable_types: "type",
    rarities: "rarity",
    decks: "deck",
    vouchers: "voucher",
    challenges: "challenge",
    tags: "tag",
    blinds: "blind",
    boosters: "booster",
    enhancements: "enhancement",
    seals: "seal",
    editions: "edition",
    suits: "suit",
  };

  // install/export/share refuse broken hand-written Lua; take the person to it
  function showCodeError(e: unknown): boolean {
    const fe = parseSaveError(errText(e));
    if (fe.field === "custom_lua") {
      fieldError = fe;
      focusItem("joker", null);
      modCodeOpen = true;
      app.toast("Fix the Lua in your mod code first", { tone: "err", detail: fe.message });
      return true;
    }
    const m = fe.field.match(/^([a-z_]+)\[(\d+)\]\.code\./);
    if (m && m[1] in CODE_LIST_KIND) {
      fieldError = fe;
      focusItem(CODE_LIST_KIND[m[1] as CodeList], Number(m[2]));
      app.toast("Fix the Lua first", { tone: "err", detail: fe.message });
      setTimeout(() => document.getElementById("item-code")?.scrollIntoView({ block: "start", behavior: "smooth" }), 50);
      return true;
    }
    return false;
  }

  let modCodeOpen = $state(false);
  let modCodeProblems = $state<LuaProblem[]>([]);
  const installed = $derived(!!status?.installed);
  const outdated = $derived(!!status?.installed && !!status?.outdated);

  function currentPayload(): CreatorMod {
    const payload = structuredClone($state.snapshot(draft)) as CreatorMod;
    for (const joker of payload.jokers) {
      if (joker.description_auto) joker.description = describeJoker(joker);
    }
    for (const card of payload.consumables ?? []) {
      if (card.description_auto) card.description = describeConsumable(card, payload);
    }
    for (const deck of payload.decks ?? []) {
      if (deck.description_auto) deck.description = describeDeck(deck, payload);
    }
    for (const voucher of payload.vouchers ?? []) {
      if (voucher.description_auto) voucher.description = describeVoucher(voucher, payload);
    }
    for (const tag of payload.tags ?? []) {
      if (tag.description_auto) tag.description = describeTag(tag, payload);
    }
    for (const blind of payload.blinds ?? []) {
      if (blind.description_auto) blind.description = describeBlind(blind);
    }
    for (const booster of payload.boosters ?? []) {
      if (booster.description_auto) booster.description = describeBooster(booster, payload);
    }
    for (const card of payload.enhancements ?? []) {
      if (card.description_auto) card.description = describeEnhancement(card);
    }
    for (const seal of payload.seals ?? []) {
      if (seal.description_auto) seal.description = describeSeal(seal);
    }
    for (const edition of payload.editions ?? []) {
      if (edition.description_auto) edition.description = describeEdition(edition);
    }
    return payload;
  }

  function setArt(key: string, url: string | null) {
    artMirror = { ...artMirror, [key]: url };
    art = artMirror;
  }

  function renameArt(from: string, to: string) {
    if (!from || from === to || !artMirror[from] || artMirror[to]) return;
    setArt(to, artMirror[from]);
  }

  async function persist(): Promise<boolean> {
    if (timer) {
      clearTimeout(timer);
      timer = undefined;
    }
    const gen = generation;
    const payload = currentPayload();
    saveState = "saving";
    try {
      const saved = await api.creatorSave(payload);
      if (generation !== gen) return persist();
      draft.updated_at = saved.updated_at;
      draft.created_at = saved.created_at;
      draft.badge_colour = saved.badge_colour;
      saved.jokers.forEach((remote, i) => {
        const local = draft.jokers[i];
        if (!local || local.key !== remote.key) return;
        local.has_art = remote.has_art;
        local.placeholder = remote.placeholder;
        if (remote.stored) local.stored = remote.stored;
        if (local.description_auto) local.description = remote.description;
      });
      saved.consumables?.forEach((remote, i) => {
        const local = draft.consumables[i];
        if (!local || local.key !== remote.key) return;
        local.has_art = remote.has_art;
        local.placeholder = remote.placeholder;
        if (local.description_auto) local.description = remote.description;
      });
      saved.rarities?.forEach((remote, i) => {
        const local = draft.rarities[i];
        if (!local || local.key !== remote.key) return;
        local.badge_colour = remote.badge_colour;
        local.weight = remote.weight;
      });
      saved.consumable_types?.forEach((remote, i) => {
        const local = draft.consumable_types[i];
        if (!local || local.key !== remote.key) return;
        local.primary_colour = remote.primary_colour;
        local.secondary_colour = remote.secondary_colour;
        local.shop_rate = remote.shop_rate;
      });
      saved.decks?.forEach((remote, i) => {
        const local = draft.decks[i];
        if (!local || local.key !== remote.key) return;
        local.has_art = remote.has_art;
        local.placeholder = remote.placeholder;
        if (local.description_auto) local.description = remote.description;
      });
      saved.vouchers?.forEach((remote, i) => {
        const local = draft.vouchers[i];
        if (!local || local.key !== remote.key) return;
        local.has_art = remote.has_art;
        local.placeholder = remote.placeholder;
        if (local.description_auto) local.description = remote.description;
      });
      saved.tags?.forEach((remote, i) => {
        const local = draft.tags[i];
        if (!local || local.key !== remote.key) return;
        local.has_art = remote.has_art;
        local.placeholder = remote.placeholder;
        if (local.description_auto) local.description = remote.description;
      });
      saved.blinds?.forEach((remote, i) => {
        const local = draft.blinds[i];
        if (!local || local.key !== remote.key) return;
        local.has_art = remote.has_art;
        local.placeholder = remote.placeholder;
        if (local.description_auto) local.description = remote.description;
      });
      saved.boosters?.forEach((remote, i) => {
        const local = draft.boosters[i];
        if (!local || local.key !== remote.key) return;
        local.has_art = remote.has_art;
        local.placeholder = remote.placeholder;
        if (local.description_auto) local.description = remote.description;
      });
      saved.enhancements?.forEach((remote, i) => {
        const local = draft.enhancements[i];
        if (!local || local.key !== remote.key) return;
        local.has_art = remote.has_art;
        local.placeholder = remote.placeholder;
        if (local.description_auto) local.description = remote.description;
      });
      saved.seals?.forEach((remote, i) => {
        const local = draft.seals[i];
        if (!local || local.key !== remote.key) return;
        local.has_art = remote.has_art;
        local.placeholder = remote.placeholder;
        if (local.description_auto) local.description = remote.description;
      });
      saved.editions?.forEach((remote, i) => {
        const local = draft.editions[i];
        if (!local || local.key !== remote.key) return;
        if (local.description_auto) local.description = remote.description;
      });
      saved.suits?.forEach((remote, i) => {
        const local = draft.suits[i];
        if (!local || local.key !== remote.key) return;
        local.has_icon = remote.has_icon;
        local.lc_colour = remote.lc_colour;
        local.hc_colour = remote.hc_colour;
      });
      saved.ranks?.forEach((remote, i) => {
        const local = draft.ranks[i];
        if (!local || local.key !== remote.key) return;
        local.after = remote.after;
        local.nominal = remote.nominal;
      });
      saved.sounds?.forEach((remote, i) => {
        const local = draft.sounds[i];
        if (!local || local.key !== remote.key) return;
        local.has_file = remote.has_file;
        local.volume = remote.volume;
        local.pitch = remote.pitch;
      });
      saved.textures?.forEach((remote, i) => {
        const local = draft.textures[i];
        if (!local || local.key !== remote.key) return;
        local.has_art = remote.has_art;
        local.x = remote.x;
        local.y = remote.y;
      });
      fieldError = null;
      saveState = "saved";
      onsaved(structuredClone($state.snapshot(draft)) as CreatorMod);
      try {
        const next = await api.creatorStatus(saved.id);
        if (generation === gen) onstatus(next);
      } catch {
        // The project saved; the badge can catch up on the next install.
      }
      if (generation !== gen) return persist();
      return true;
    } catch (e) {
      if (generation !== gen) return persist();
      fieldError = parseSaveError(errText(e));
      saveState = "error";
      return false;
    }
  }

  function markDirty() {
    generation += 1;
    saveState = "pending";
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => {
      void persist();
    }, 450);
  }

  async function flush(): Promise<boolean> {
    return persist();
  }

  onDestroy(() => {
    if (!timer) return;
    clearTimeout(timer);
    timer = undefined;
    const payload = currentPayload();
    void api.creatorSave(payload).then((saved) => onsaved(saved)).catch(() => {});
  });

  $effect(() => {
    const id = draft.id;
    const wanted = [
      ...draft.jokers.map((joker) => ({ key: joker.key, has: joker.has_art })),
      ...(draft.consumables ?? []).map((card) => ({ key: card.key, has: card.has_art })),
      ...(draft.decks ?? []).map((deck) => ({ key: deck.key, has: deck.has_art })),
      ...(draft.vouchers ?? []).map((voucher) => ({ key: voucher.key, has: voucher.has_art })),
      ...(draft.tags ?? []).map((tag) => ({ key: tag.key, has: tag.has_art })),
      ...(draft.blinds ?? []).map((blind) => ({ key: blind.key, has: blind.has_art })),
      ...(draft.boosters ?? []).map((booster) => ({ key: booster.key, has: booster.has_art })),
      ...(draft.enhancements ?? []).map((card) => ({ key: card.key, has: card.has_art })),
      ...(draft.seals ?? []).map((seal) => ({ key: seal.key, has: seal.has_art })),
      ...(draft.suits ?? []).map((suit) => ({ key: suit.key, has: suit.has_icon })),
      ...(draft.textures ?? []).map((patch) => ({ key: patch.key, has: patch.has_art })),
    ];
    const signature = wanted.map((item) => `${item.key}:${item.has ? 1 : 0}`).join("|");
    void signature;
    let cancelled = false;
    void (async () => {
      const entries = await Promise.all(
        wanted.map(async (item) => {
          if (!item.has) return [item.key, null] as const;
          try {
            return [item.key, await api.creatorGetArt(id, item.key)] as const;
          } catch {
            return [item.key, null] as const;
          }
        }),
      );
      if (cancelled) return;
      const next: Record<string, string | null> = {};
      for (const [key, url] of entries) next[key] = url ?? artMirror[key] ?? null;
      artMirror = next;
      art = next;
    })();
    return () => {
      cancelled = true;
    };
  });

  function messageFor(field: string): string | null {
    if (!fieldError || fieldError.field !== field) return null;
    return fieldError.message;
  }

  function itemError(prefix: string, index: number): string | null {
    if (!fieldError?.field.startsWith(`${prefix}[${index}]`)) return null;
    return fieldError.message;
  }

  const bannerError = $derived.by(() => {
    if (!fieldError?.message) return null;
    if (!fieldError.field) return fieldError.message;
    if (["name", "author", "description", "version", "prefix", "badge_colour"].includes(fieldError.field)) return null;
    if (/^(jokers|consumables|rarities|consumable_types|decks|vouchers|challenges|tags|blinds|boosters|enhancements|seals|editions|suits|ranks|sounds|textures)\[\d+\]/.test(fieldError.field)) return null;
    return fieldError.message;
  });

  function focusItem(
    kind: "joker" | "card" | "type" | "rarity" | "deck" | "voucher" | "challenge" | "tag" | "blind" | "booster" | "enhancement" | "seal" | "edition" | "suit" | "rank" | "sound" | "texture",
    index: number | null,
  ) {
    jokerIndex = kind === "joker" ? index : null;
    cardIndex = kind === "card" ? index : null;
    typeIndex = kind === "type" ? index : null;
    rarityIndex = kind === "rarity" ? index : null;
    deckIndex = kind === "deck" ? index : null;
    voucherIndex = kind === "voucher" ? index : null;
    challengeIndex = kind === "challenge" ? index : null;
    tagIndex = kind === "tag" ? index : null;
    blindIndex = kind === "blind" ? index : null;
    boosterIndex = kind === "booster" ? index : null;
    enhancementIndex = kind === "enhancement" ? index : null;
    sealIndex = kind === "seal" ? index : null;
    editionIndex = kind === "edition" ? index : null;
    suitIndex = kind === "suit" ? index : null;
    rankIndex = kind === "rank" ? index : null;
    soundIndex = kind === "sound" ? index : null;
    textureIndex = kind === "texture" ? index : null;
  }

  function addJoker(templateId: string | null) {
    const joker = templateId ? jokerFromTemplate(templateId, takenItemKeys(draft)) : blankJoker(takenItemKeys(draft));
    if (!joker) return;
    draft.jokers = [...draft.jokers, joker];
    focusItem("joker", draft.jokers.length - 1);
    picking = false;
    markDirty();
  }

  function addCard(templateId: string | null) {
    const card = templateId ? consumableFromTemplate(templateId, takenItemKeys(draft)) : blankConsumable(takenItemKeys(draft));
    if (!card) return;
    draft.consumables = [...(draft.consumables ?? []), card];
    focusItem("card", draft.consumables.length - 1);
    pickingCards = false;
    markDirty();
  }

  function addType() {
    const taken = new Set((draft.consumable_types ?? []).map((type) => type.key));
    draft.consumable_types = [...(draft.consumable_types ?? []), blankConsumableType(taken)];
    focusItem("type", draft.consumable_types.length - 1);
    markDirty();
  }

  function addRarity() {
    const taken = new Set((draft.rarities ?? []).map((rarity) => rarity.key));
    draft.rarities = [...(draft.rarities ?? []), blankRarity(taken)];
    focusItem("rarity", draft.rarities.length - 1);
    markDirty();
  }

  function removeCard(index: number) {
    draft.consumables = draft.consumables.filter((_, i) => i !== index);
    cardIndex = null;
    markDirty();
  }

  function removeType(index: number) {
    draft.consumable_types = draft.consumable_types.filter((_, i) => i !== index);
    typeIndex = null;
    markDirty();
  }

  function removeRarity(index: number) {
    draft.rarities = draft.rarities.filter((_, i) => i !== index);
    rarityIndex = null;
    markDirty();
  }

  function removeJoker(index: number) {
    draft.jokers = draft.jokers.filter((_, i) => i !== index);
    jokerIndex = null;
    markDirty();
  }

  function addDeck(templateId: string | null) {
    const deck = templateId ? newDeckFromTemplate(templateId, takenItemKeys(draft)) : blankDeck(takenItemKeys(draft));
    if (!deck) return;
    draft.decks = [...(draft.decks ?? []), deck];
    focusItem("deck", draft.decks.length - 1);
    pickingDecks = false;
    markDirty();
  }

  function addVoucher(templateId: string | null) {
    const voucher = templateId ? newVoucherFromTemplate(templateId, takenItemKeys(draft)) : blankVoucher(takenItemKeys(draft));
    if (!voucher) return;
    draft.vouchers = [...(draft.vouchers ?? []), voucher];
    focusItem("voucher", draft.vouchers.length - 1);
    pickingVouchers = false;
    markDirty();
  }

  function addChallenge(templateId: string | null) {
    const challenge = templateId ? newChallengeFromTemplate(templateId, takenChallengeKeys(draft)) : blankChallenge(takenChallengeKeys(draft));
    if (!challenge) return;
    draft.challenges = [...(draft.challenges ?? []), challenge];
    focusItem("challenge", draft.challenges.length - 1);
    pickingChallenges = false;
    markDirty();
  }

  function addTag(templateId: string | null) {
    const tag = templateId ? newTagFromTemplate(templateId, takenItemKeys(draft)) : blankTag(takenItemKeys(draft));
    if (!tag) return;
    draft.tags = [...(draft.tags ?? []), tag];
    focusItem("tag", draft.tags.length - 1);
    pickingTags = false;
    markDirty();
  }

  function removeDeck(index: number) {
    draft.decks = draft.decks.filter((_, i) => i !== index);
    deckIndex = null;
    markDirty();
  }

  function removeVoucher(index: number) {
    draft.vouchers = draft.vouchers.filter((_, i) => i !== index);
    voucherIndex = null;
    markDirty();
  }

  function removeChallenge(index: number) {
    draft.challenges = draft.challenges.filter((_, i) => i !== index);
    challengeIndex = null;
    markDirty();
  }

  function removeTag(index: number) {
    draft.tags = draft.tags.filter((_, i) => i !== index);
    tagIndex = null;
    markDirty();
  }

  function addBlind(templateId: string | null) {
    const blind = templateId ? newBlindFromTemplate(templateId, takenItemKeys(draft)) : blankBlind(takenItemKeys(draft));
    if (!blind) return;
    draft.blinds = [...(draft.blinds ?? []), blind];
    focusItem("blind", draft.blinds.length - 1);
    pickingBlinds = false;
    markDirty();
  }

  function addBooster(templateId: string | null) {
    const booster = templateId ? newBoosterFromTemplate(templateId, takenItemKeys(draft)) : blankBooster(takenItemKeys(draft));
    if (!booster) return;
    draft.boosters = [...(draft.boosters ?? []), booster];
    focusItem("booster", draft.boosters.length - 1);
    pickingBoosters = false;
    markDirty();
  }

  function addEnhancement(templateId: string | null) {
    const card = templateId ? newEnhancementFromTemplate(templateId, takenItemKeys(draft)) : blankEnhancement(takenItemKeys(draft));
    if (!card) return;
    draft.enhancements = [...(draft.enhancements ?? []), card];
    focusItem("enhancement", draft.enhancements.length - 1);
    pickingEnhancements = false;
    markDirty();
  }

  function addSeal(templateId: string | null) {
    const seal = templateId ? newSealFromTemplate(templateId, takenItemKeys(draft)) : blankSeal(takenItemKeys(draft));
    if (!seal) return;
    draft.seals = [...(draft.seals ?? []), seal];
    focusItem("seal", draft.seals.length - 1);
    pickingSeals = false;
    markDirty();
  }

  function addSuit(templateId: string | null) {
    const suit = templateId ? newSuitFromTemplate(templateId, takenItemKeys(draft)) : blankSuit(takenItemKeys(draft));
    if (!suit) return;
    draft.suits = [...(draft.suits ?? []), suit];
    section = "suits";
    focusItem("suit", draft.suits.length - 1);
    pickingSuits = false;
    markDirty();
  }

  function addRank(templateId: string | null) {
    const rank = templateId ? newRankFromTemplate(templateId, takenItemKeys(draft)) : blankRank(takenItemKeys(draft));
    if (!rank) return;
    draft.ranks = [...(draft.ranks ?? []), rank];
    section = "suits";
    focusItem("rank", draft.ranks.length - 1);
    pickingRanks = false;
    markDirty();
  }

  function addSound() {
    const sound = blankSound(takenItemKeys(draft));
    draft.sounds = [...(draft.sounds ?? []), sound];
    section = "sounds";
    focusItem("sound", draft.sounds.length - 1);
    markDirty();
  }

  function addTexture() {
    const patch = blankTexture(takenItemKeys(draft));
    draft.textures = [...(draft.textures ?? []), patch];
    section = "textures";
    focusItem("texture", draft.textures.length - 1);
    markDirty();
  }

  function addEdition(templateId: string | null) {
    const edition = templateId ? newEditionFromTemplate(templateId, takenItemKeys(draft)) : blankEdition(takenItemKeys(draft));
    if (!edition) return;
    draft.editions = [...(draft.editions ?? []), edition];
    focusItem("edition", draft.editions.length - 1);
    pickingEditions = false;
    markDirty();
  }

  function removeBlind(index: number) {
    draft.blinds = draft.blinds.filter((_, i) => i !== index);
    blindIndex = null;
    markDirty();
  }

  function removeBooster(index: number) {
    draft.boosters = draft.boosters.filter((_, i) => i !== index);
    boosterIndex = null;
    markDirty();
  }

  function removeEnhancement(index: number) {
    draft.enhancements = draft.enhancements.filter((_, i) => i !== index);
    enhancementIndex = null;
    markDirty();
  }

  function removeSeal(index: number) {
    draft.seals = draft.seals.filter((_, i) => i !== index);
    sealIndex = null;
    markDirty();
  }

  function removeEdition(index: number) {
    draft.editions = draft.editions.filter((_, i) => i !== index);
    editionIndex = null;
    markDirty();
  }

  function removeSuit(index: number) {
    draft.suits = draft.suits.filter((_, i) => i !== index);
    suitIndex = null;
    markDirty();
  }

  function removeRank(index: number) {
    draft.ranks = draft.ranks.filter((_, i) => i !== index);
    rankIndex = null;
    markDirty();
  }

  function removeSound(index: number) {
    draft.sounds = draft.sounds.filter((_, i) => i !== index);
    soundIndex = null;
    markDirty();
  }

  function removeTexture(index: number) {
    draft.textures = draft.textures.filter((_, i) => i !== index);
    textureIndex = null;
    markDirty();
  }

  async function leave() {
    if (!(await flush())) return;
    onback();
  }

  async function install() {
    if (busy) return;
    if (!(await flush())) return;
    busy = "install";
    try {
      const result = await api.creatorInstall(draft.id);
      await app.refreshInstalled();
      const next = await api.creatorStatus(draft.id);
      onstatus(next);
      app.toast(t("cr.toast.installed", { name: draft.name }), { tone: "ok", detail: result.folder });
    } catch (e) {
      if (!showCodeError(e)) app.toastError(e, t("cr.toast.couldntInstall"));
    } finally {
      busy = null;
    }
  }

  async function uninstall() {
    if (busy) return;
    busy = "uninstall";
    try {
      await api.creatorUninstall(draft.id);
      await app.refreshInstalled();
      const next = await api.creatorStatus(draft.id);
      onstatus(next);
      app.toast(t("cr.toast.uninstalled", { name: draft.name }), "info");
    } catch (e) {
      app.toastError(e, t("cr.toast.couldntUninstall"));
    } finally {
      busy = null;
    }
  }

  async function exportZip() {
    if (busy) return;
    if (!(await flush())) return;
    busy = "export";
    try {
      const result = await api.creatorExport(draft.id);
      app.toast(t("cr.toast.exported", { name: draft.name }), { tone: "ok", detail: result.path });
    } catch (e) {
      if (!showCodeError(e)) app.toastError(e, t("cr.toast.couldntExport"));
    } finally {
      busy = null;
    }
  }

  let sharing = $state(false);
  let testing = $state<{ focus: TestFocus } | null>(null);

  function currentFocus(): TestFocus {
    const pick = (kind: string, index: number | null, list: { key: string }[]) =>
      index !== null && list[index] ? { kind, key: list[index].key } : null;
    return (
      pick("joker", jokerIndex, draft.jokers) ??
      pick("card", cardIndex, draft.consumables) ??
      pick("voucher", voucherIndex, draft.vouchers) ??
      pick("tag", tagIndex, draft.tags) ??
      pick("booster", boosterIndex, draft.boosters) ??
      pick("enhancement", enhancementIndex, draft.enhancements) ??
      pick("seal", sealIndex, draft.seals) ??
      pick("edition", editionIndex, draft.editions) ??
      pick("deck", deckIndex, draft.decks) ??
      pick("challenge", challengeIndex, draft.challenges) ??
      pick("blind", blindIndex, draft.blinds)
    );
  }

  async function openTest() {
    if (busy) return;
    if (!(await flush())) return;
    testing = { focus: currentFocus() };
  }

  async function afterTest() {
    try {
      onstatus(await api.creatorStatus(draft.id));
    } catch {
      // The badge catches up on the next status check.
    }
  }

  async function openShare() {
    if (busy) return;
    if (!(await flush())) return;
    sharing = true;
  }

  async function viewCode() {
    codeOpen = true;
    codeBusy = true;
    code = null;
    try {
      code = await api.creatorBuild(currentPayload());
    } catch (e) {
      codeOpen = false;
      app.toastError(e, t("cr.toast.couldntPreview"));
    } finally {
      codeBusy = false;
    }
  }

  async function copyText(text: string, label: string) {
    try {
      await navigator.clipboard.writeText(text);
      app.toast(t("cr.toast.copied", { name: label }), "ok");
    } catch {
      app.toast(t("cr.toast.couldntCopy"), "err");
    }
  }

  async function removeMod() {
    if (busy) return;
    confirmingDelete = false;
    busy = "delete";
    try {
      await api.creatorDelete(draft.id);
      await app.refreshInstalled();
      app.toast(t("cr.toast.deleted", { name: draft.name }), "info");
      ondeleted();
    } catch (e) {
      app.toastError(e, t("cr.toast.couldntDelete"));
      busy = null;
    }
  }
</script>

<div class="mod">
  <header class="sub-header">
    <button type="button" class="btn ghost sm" onclick={() => void leave()}>
      <Icon name="chevron-left" size={16} /> {t("cr.creatorMod.mods")}
    </button>
    <div class="title-block">
      <h2>{draft.name || t("cr.creator.newMod")}</h2>
      <p class="id">{t("cr.creatorMod.projectIdId", { id: draft.id })}</p>
    </div>
    {#if installed}
      <span class="pill {outdated ? 'warn' : 'ok'}">{outdated ? t("cr.status.needsReinstall") : t("common.installed")}</span>
    {/if}
    <p class="save" role="status">
      {#if saveState === "pending" || saveState === "saving"}
        {t("cr.creatorMod.saving")}
      {:else if saveState === "saved"}
        {t("cr.creatorMod.saved")}
      {:else if saveState === "error"}
        {t("cr.creatorMod.notSaved")}
      {/if}
    </p>
  </header>

  {#if bannerError}
    <p class="banner err" role="alert">{bannerError}</p>
  {/if}

  {#if !app.status?.paths.mods_dir}
    <p class="banner warn">{t("cr.creatorMod.setTheModsFolderIn")}</p>
  {/if}

  <div class="actions">
    <button type="button" class="btn red" disabled={!!busy} onclick={() => void install()}>
      {#if busy === "install"}<span class="spinner" aria-hidden="true"></span>{/if}
      <Icon name="download" size={16} />
      {installed ? t("cr.creatorMod.reinstall") : t("common.install")}
    </button>
    <button type="button" class="btn gold" disabled={!!busy} onclick={() => void openTest()}>
      <Icon name="play" size={16} /> Test in game
    </button>
    <button type="button" class="btn ghost" disabled={!installed || !!busy} onclick={() => void uninstall()}>
      {t("cr.creatorMod.uninstall")}
    </button>
    <button type="button" class="btn ghost" disabled={!!busy} onclick={() => void exportZip()}>
      <Icon name="upload" size={16} /> {t("cr.creatorMod.exportZip")}
    </button>
    <button type="button" class="btn blue" disabled={!!busy} onclick={() => void openShare()}>
      <Icon name="globe" size={16} /> {t("cr.creatorMod.share")}
    </button>
    <button type="button" class="btn ghost" disabled={!!busy} onclick={() => void viewCode()}>
      <Icon name="copy" size={16} /> {t("cr.creatorMod.viewCode")}
    </button>
    {#if confirmingDelete}
      <div class="confirm" role="alertdialog" aria-label={t("cr.creatorMod.confirmDeletingName", { name: draft.name })}>
        <span>{t("cr.creatorMod.deleteNameThisUninstallsIt", { name: draft.name })}</span>
        <div class="row">
          <button type="button" class="btn danger sm" disabled={!!busy} onclick={() => void removeMod()}>{t("cr.creatorMod.delete")}</button>
          <button type="button" class="btn ghost sm" onclick={() => (confirmingDelete = false)}>{t("cr.cardType.cancel")}</button>
        </div>
      </div>
    {:else}
      <button type="button" class="btn danger" disabled={!!busy} onclick={() => (confirmingDelete = true)}>
        <Icon name="trash" size={16} /> {t("cr.creatorMod.delete")}
      </button>
    {/if}
  </div>

  {#if codeTarget?.item.code?.lua != null}
    <p class="banner warn hand-banner" data-testid="hand-written-banner">
      <Icon name="code" size={16} />
      <span>This {codeTarget.kind} uses hand-written code, so changing its blocks won't do anything in the game.</span>
      <a href="#item-code">Go to code</a>
    </p>
  {/if}

  {#if editing && jokerIndex !== null}
    <JokerEditor
      modId={draft.id}
      index={jokerIndex}
      joker={editing}
      rarities={draft.rarities}
      artUrl={art[editing.key] ?? null}
      {fieldError}
      ondirty={markDirty}
      onart={(url) => setArt(editing.key, url)}
      onsave={flush}
      onrename={renameArt}
      onremove={() => removeJoker(jokerIndex ?? 0)}
      onback={() => (jokerIndex = null)}
    />
  {:else if editingCard && cardIndex !== null}
    <ConsumableEditor
      mod={draft}
      modId={draft.id}
      index={cardIndex}
      card={editingCard}
      types={draft.consumable_types}
      artUrl={art[editingCard.key] ?? null}
      {fieldError}
      ondirty={markDirty}
      onart={(url) => setArt(editingCard.key, url)}
      onsave={flush}
      onrename={renameArt}
      onremove={() => removeCard(cardIndex ?? 0)}
      onback={() => (cardIndex = null)}
    />
  {:else if editingType && typeIndex !== null}
    <CardTypeEditor
      index={typeIndex}
      type={editingType}
      cards={draft.consumables}
      {fieldError}
      ondirty={markDirty}
      onremove={() => removeType(typeIndex ?? 0)}
      onback={() => (typeIndex = null)}
    />
  {:else if editingRarity && rarityIndex !== null}
    <RarityEditor
      index={rarityIndex}
      rarity={editingRarity}
      jokers={draft.jokers}
      {fieldError}
      ondirty={markDirty}
      onremove={() => removeRarity(rarityIndex ?? 0)}
      onback={() => (rarityIndex = null)}
    />
  {:else if editingDeck && deckIndex !== null}
    <DeckEditor
      mod={draft}
      modId={draft.id}
      index={deckIndex}
      deck={editingDeck}
      artUrl={art[editingDeck.key] ?? null}
      {fieldError}
      ondirty={markDirty}
      onart={(url) => setArt(editingDeck.key, url)}
      onsave={flush}
      onrename={renameArt}
      onremove={() => removeDeck(deckIndex ?? 0)}
      onback={() => (deckIndex = null)}
    />
  {:else if editingVoucher && voucherIndex !== null}
    <VoucherEditor
      mod={draft}
      modId={draft.id}
      index={voucherIndex}
      voucher={editingVoucher}
      artUrl={art[editingVoucher.key] ?? null}
      {fieldError}
      ondirty={markDirty}
      onart={(url) => setArt(editingVoucher.key, url)}
      onsave={flush}
      onrename={renameArt}
      onremove={() => removeVoucher(voucherIndex ?? 0)}
      onback={() => (voucherIndex = null)}
    />
  {:else if editingChallenge && challengeIndex !== null}
    <ChallengeEditor
      mod={draft}
      index={challengeIndex}
      challenge={editingChallenge}
      {fieldError}
      ondirty={markDirty}
      onremove={() => removeChallenge(challengeIndex ?? 0)}
      onback={() => (challengeIndex = null)}
    />
  {:else if editingTag && tagIndex !== null}
    <TagEditor
      mod={draft}
      modId={draft.id}
      index={tagIndex}
      tag={editingTag}
      artUrl={art[editingTag.key] ?? null}
      {fieldError}
      ondirty={markDirty}
      onart={(url) => setArt(editingTag.key, url)}
      onsave={flush}
      onrename={renameArt}
      onremove={() => removeTag(tagIndex ?? 0)}
      onback={() => (tagIndex = null)}
    />
  {:else if editingBlind && blindIndex !== null}
    <BlindEditor
      modId={draft.id}
      index={blindIndex}
      blind={editingBlind}
      artUrl={art[editingBlind.key] ?? null}
      {fieldError}
      ondirty={markDirty}
      onart={(url) => setArt(editingBlind.key, url)}
      onsave={flush}
      onrename={renameArt}
      onremove={() => removeBlind(blindIndex ?? 0)}
      onback={() => (blindIndex = null)}
    />
  {:else if editingBooster && boosterIndex !== null}
    <BoosterEditor
      mod={draft}
      modId={draft.id}
      index={boosterIndex}
      booster={editingBooster}
      artUrl={art[editingBooster.key] ?? null}
      {fieldError}
      ondirty={markDirty}
      onart={(url) => setArt(editingBooster.key, url)}
      onsave={flush}
      onrename={renameArt}
      onremove={() => removeBooster(boosterIndex ?? 0)}
      onback={() => (boosterIndex = null)}
    />
  {:else if editingEnhancement && enhancementIndex !== null}
    <EnhancementEditor
      modId={draft.id}
      index={enhancementIndex}
      card={editingEnhancement}
      artUrl={art[editingEnhancement.key] ?? null}
      {fieldError}
      ondirty={markDirty}
      onart={(url) => setArt(editingEnhancement.key, url)}
      onsave={flush}
      onrename={renameArt}
      onremove={() => removeEnhancement(enhancementIndex ?? 0)}
      onback={() => (enhancementIndex = null)}
    />
  {:else if editingSeal && sealIndex !== null}
    <SealEditor
      modId={draft.id}
      index={sealIndex}
      seal={editingSeal}
      artUrl={art[editingSeal.key] ?? null}
      {fieldError}
      ondirty={markDirty}
      onart={(url) => setArt(editingSeal.key, url)}
      onsave={flush}
      onrename={renameArt}
      onremove={() => removeSeal(sealIndex ?? 0)}
      onback={() => (sealIndex = null)}
    />
  {:else if editingEdition && editionIndex !== null}
    <EditionEditor
      index={editionIndex}
      edition={editingEdition}
      {fieldError}
      ondirty={markDirty}
      onrename={renameArt}
      onremove={() => removeEdition(editionIndex ?? 0)}
      onback={() => (editionIndex = null)}
    />
  {:else if editingSuit && suitIndex !== null}
    <SuitEditor
      modId={draft.id}
      index={suitIndex}
      suit={editingSuit}
      artUrl={art[editingSuit.key] ?? null}
      {fieldError}
      ondirty={markDirty}
      onart={(url) => setArt(editingSuit.key, url)}
      onsave={flush}
      onrename={renameArt}
      onremove={() => removeSuit(suitIndex ?? 0)}
      onback={() => (suitIndex = null)}
    />
  {:else if editingRank && rankIndex !== null}
    <RankEditor
      mod={draft}
      index={rankIndex}
      rank={editingRank}
      {fieldError}
      ondirty={markDirty}
      onrename={renameArt}
      onremove={() => removeRank(rankIndex ?? 0)}
      onback={() => (rankIndex = null)}
    />
  {:else if editingSound && soundIndex !== null}
    <SoundEditor
      modId={draft.id}
      index={soundIndex}
      sound={editingSound}
      {fieldError}
      ondirty={markDirty}
      onrename={renameArt}
      onsave={flush}
      onremove={() => removeSound(soundIndex ?? 0)}
      onback={() => (soundIndex = null)}
    />
  {:else if editingTexture && textureIndex !== null}
    <TextureEditor
      modId={draft.id}
      index={textureIndex}
      patch={editingTexture}
      artUrl={art[editingTexture.key] ?? null}
      {fieldError}
      ondirty={markDirty}
      onart={(url) => setArt(editingTexture.key, url)}
      onsave={flush}
      onrename={renameArt}
      onremove={() => removeTexture(textureIndex ?? 0)}
      onback={() => (textureIndex = null)}
    />
  {:else}
    <section class="section-card" aria-labelledby="mod-fields">
      <h3 id="mod-fields" class="section-title">{t("cr.creatorMod.mod")}</h3>
      <div class="grid">
        <label class="field">
          <span class="field-label">{t("cr.blind.name")}</span>
          <input
            value={draft.name}
            aria-invalid={messageFor("name") ? true : undefined}
            aria-describedby={messageFor("name") ? "mod-name-error" : undefined}
            oninput={(e) => {
              draft.name = e.currentTarget.value;
              markDirty();
            }}
          />
          {#if messageFor("name")}<span class="field-error" id="mod-name-error" role="alert">{messageFor("name")}</span>{/if}
        </label>
        <label class="field">
          <span class="field-label">{t("cr.creatorMod.author")}</span>
          <input
            value={draft.author}
            aria-invalid={messageFor("author") ? true : undefined}
            aria-describedby={messageFor("author") ? "mod-author-error" : undefined}
            oninput={(e) => {
              draft.author = e.currentTarget.value;
              markDirty();
            }}
          />
          {#if messageFor("author")}<span class="field-error" id="mod-author-error" role="alert">{messageFor("author")}</span>{/if}
        </label>
        <label class="field">
          <span class="field-label">{t("cr.creatorMod.version")}</span>
          <input
            value={draft.version}
            aria-invalid={messageFor("version") ? true : undefined}
            aria-describedby={messageFor("version") ? "mod-version-error" : undefined}
            oninput={(e) => {
              draft.version = e.currentTarget.value;
              markDirty();
            }}
          />
          {#if messageFor("version")}<span class="field-error" id="mod-version-error" role="alert">{messageFor("version")}</span>{/if}
        </label>
        <label class="field">
          <span class="field-label">{t("cr.creatorMod.prefix")}</span>
          <input
            value={draft.prefix}
            spellcheck="false"
            autocapitalize="off"
            aria-invalid={messageFor("prefix") ? true : undefined}
            aria-describedby={messageFor("prefix") ? "mod-prefix-error" : "mod-prefix-hint"}
            oninput={(e) => {
              draft.prefix = e.currentTarget.value.toLowerCase();
              markDirty();
            }}
          />
          <span class="hint" id="mod-prefix-hint">{t("cr.creatorMod.210LowercaseLettersOr")}</span>
          {#if messageFor("prefix")}<span class="field-error" id="mod-prefix-error" role="alert">{messageFor("prefix")}</span>{/if}
        </label>
        <label class="field wide">
          <span class="field-label">{t("cr.creatorMod.badgeColour")}</span>
          <span class="hex">
            <input
              type="color"
              aria-label={t("cr.creatorMod.badgeColour")}
              value={cssHex(draft.badge_colour, "E5484D")}
              oninput={(e) => {
                draft.badge_colour = e.currentTarget.value.slice(1).toUpperCase();
                markDirty();
              }}
            />
            <input
              value={draft.badge_colour}
              maxlength="6"
              spellcheck="false"
              autocapitalize="characters"
              aria-label={t("cr.creatorMod.badgeColourHex")}
              aria-invalid={messageFor("badge_colour") ? true : undefined}
              aria-describedby={messageFor("badge_colour") ? "mod-badge-error" : undefined}
              oninput={(e) => {
                draft.badge_colour = e.currentTarget.value.replace(/[^0-9a-fA-F]/g, "").slice(0, 6).toUpperCase();
                markDirty();
              }}
            />
          </span>
          {#if messageFor("badge_colour")}<span class="field-error" id="mod-badge-error" role="alert">{messageFor("badge_colour")}</span>{/if}
        </label>
        <label class="field wide">
          <span class="field-label">{t("cr.consumable.description")}</span>
          <textarea
            rows="3"
            value={draft.description}
            aria-invalid={messageFor("description") ? true : undefined}
            aria-describedby={messageFor("description") ? "mod-desc-error" : undefined}
            oninput={(e) => {
              draft.description = e.currentTarget.value;
              markDirty();
            }}
          ></textarea>
          {#if messageFor("description")}<span class="field-error" id="mod-desc-error" role="alert">{messageFor("description")}</span>{/if}
        </label>
      </div>
    </section>

    <section class="section-card mod-code" aria-labelledby="mod-code-title" data-testid="mod-code">
      <details bind:open={modCodeOpen}>
        <summary>
          <h3 id="mod-code-title" class="section-title">
            <Icon name="code" size={16} /> Mod code
            {#if draft.custom_lua}<span class="pill info">in use</span>{/if}
          </h3>
        </summary>
        <p class="hint">
          Lua that runs before every item in this mod: helper functions, hooks, anything the blocks can't do. Each item also has
          its own Code section.
        </p>
        {#if messageFor("custom_lua")}
          <p class="field-error" role="alert">{messageFor("custom_lua")}</p>
        {/if}
        <CodeEditor
          value={draft.custom_lua ?? ""}
          label="Mod code"
          slot="chunk"
          lines={18}
          testid="mod-code-editor"
          placeholder={"local function double(n)\n  return n * 2\nend"}
          onchange={(v) => {
            if (v) draft.custom_lua = v;
            else delete draft.custom_lua;
            markDirty();
          }}
          onproblems={(p) => (modCodeProblems = p)}
        />
        {#if modCodeProblems.length}
          <ul class="lua-problems" aria-live="polite">
            {#each modCodeProblems as p, i (i)}
              <li><Icon name="alert-circle" size={13} /> line {p.line}: {p.message}</li>
            {/each}
          </ul>
        {/if}
      </details>
    </section>

    <div class="segments" role="tablist" aria-label={t("cr.creatorMod.modSections")}>
      <button type="button" class="segment" role="tab" aria-selected={section === "jokers"} onclick={() => (section = "jokers")}>
        {t("cr.challenge.jokers")} <span class="count">{draft.jokers.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "cards"} onclick={() => (section = "cards")}>
        {t("cr.consumable.cards")} <span class="count">{draft.consumables.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "types"} onclick={() => (section = "types")}>
        {t("cr.cardType.cardTypes")} <span class="count">{draft.consumable_types.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "rarities"} onclick={() => (section = "rarities")}>
        {t("cr.creatorMod.rarities")} <span class="count">{draft.rarities.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "decks"} onclick={() => (section = "decks")}>
        {t("cr.creatorMod.decks")} <span class="count">{draft.decks.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "vouchers"} onclick={() => (section = "vouchers")}>
        {t("cr.challenge.vouchers")} <span class="count">{draft.vouchers.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "challenges"} onclick={() => (section = "challenges")}>
        {t("cr.creatorMod.challenges")} <span class="count">{draft.challenges.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "tags"} onclick={() => (section = "tags")}>
        {t("cr.challenge.tags")} <span class="count">{draft.tags.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "blinds"} onclick={() => (section = "blinds")}>
        {t("cr.challenge.blinds")} <span class="count">{draft.blinds.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "boosters"} onclick={() => (section = "boosters")}>
        {t("cr.creatorMod.boosters")} <span class="count">{draft.boosters.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "enhancements"} onclick={() => (section = "enhancements")}>
        {t("cr.creatorMod.enhancements")} <span class="count">{draft.enhancements.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "seals"} onclick={() => (section = "seals")}>
        {t("cr.creatorMod.seals")} <span class="count">{draft.seals.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "editions"} onclick={() => (section = "editions")}>
        {t("cr.creatorMod.editions")} <span class="count">{draft.editions.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "suits"} onclick={() => (section = "suits")}>
        {t("cr.creatorMod.suitsRanks")} <span class="count">{draft.suits.length + draft.ranks.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "sounds"} onclick={() => (section = "sounds")}>
        {t("cr.creatorMod.sounds")} <span class="count">{draft.sounds.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "textures"} onclick={() => (section = "textures")}>
        {t("cr.creatorMod.textures")} <span class="count">{draft.textures.length}</span>
      </button>
    </div>

    {#if section === "jokers"}
      <section aria-labelledby="joker-grid">
        <div class="section-head">
          <h3 id="joker-grid" class="section-title">{t("cr.count.joker", { count: draft.jokers.length })}</h3>
          <button type="button" class="btn red sm" onclick={() => (picking = true)}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newJoker")}
          </button>
        </div>
        {#if draft.jokers.length === 0}
          <p class="empty">{t("cr.creatorMod.noJokersInThisMod")}</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.jokers as joker, i (joker.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label={t("cr.creatorMod.editName", { name: joker.name })} onclick={() => focusItem("joker", i)}></button>
                  <div aria-hidden="true">
                    <JokerCard {joker} rarities={draft.rarities} artUrl={art[joker.key] ?? null} compact />
                  </div>
                </div>
                {#if itemError("jokers", i)}<p class="field-error" role="alert">{itemError("jokers", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "cards"}
      <section aria-labelledby="card-grid">
        <div class="section-head">
          <h3 id="card-grid" class="section-title">{t("cr.count.card", { count: draft.consumables.length })}</h3>
          <button type="button" class="btn red sm" onclick={() => (pickingCards = true)}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newCard")}
          </button>
        </div>
        {#if draft.consumables.length === 0}
          <p class="empty">{t("cr.creatorMod.noCardsYetTarotPlanet")}</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.consumables as card, i (card.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label={t("cr.creatorMod.editName", { name: card.name })} onclick={() => focusItem("card", i)}></button>
                  <div aria-hidden="true">
                    <ConsumableCard {card} mod={draft} types={draft.consumable_types} artUrl={art[card.key] ?? null} compact />
                  </div>
                </div>
                {#if itemError("consumables", i)}<p class="field-error" role="alert">{itemError("consumables", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "types"}
      <section aria-labelledby="type-list">
        <div class="section-head">
          <h3 id="type-list" class="section-title">{t("cr.cardType.cardTypes")}</h3>
          <button type="button" class="btn red sm" onclick={addType}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newCardType")}
          </button>
        </div>
        {#if draft.consumable_types.length === 0}
          <p class="empty">{t("cr.creatorMod.aCardTypeIsA")}</p>
        {:else}
          <ul class="plain-list">
            {#each draft.consumable_types as type, i (type.key)}
              <li>
                <button type="button" class="row-hit" onclick={() => focusItem("type", i)}>
                  <span class="mini-badge" style:background={cssHex(type.primary_colour)} style:color="white">{type.name}</span>
                  <span class="row-meta">{t("cr.creatorMod.shopRateShopRate", { shop_rate: type.shop_rate })}</span>
                </button>
                {#if itemError("consumable_types", i)}<p class="field-error" role="alert">{itemError("consumable_types", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "rarities"}
      <section aria-labelledby="rarity-list">
        <div class="section-head">
          <h3 id="rarity-list" class="section-title">{t("cr.creatorMod.rarities")}</h3>
          <button type="button" class="btn red sm" onclick={addRarity}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newRarity")}
          </button>
        </div>
        {#if draft.rarities.length === 0}
          <p class="empty">{t("cr.creatorMod.vanillaRaritiesAreAlwaysAvailable")}</p>
        {:else}
          <ul class="plain-list">
            {#each draft.rarities as rarity, i (rarity.key)}
              <li>
                <button type="button" class="row-hit" onclick={() => focusItem("rarity", i)}>
                  <span class="mini-badge" style:background={cssHex(rarity.badge_colour)}>{rarity.name}</span>
                  <span class="row-meta">{rarity.weight.toFixed(2)}</span>
                </button>
                {#if itemError("rarities", i)}<p class="field-error" role="alert">{itemError("rarities", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "decks"}
      <section aria-labelledby="deck-grid">
        <div class="section-head">
          <h3 id="deck-grid" class="section-title">{t("cr.count.deck", { count: draft.decks.length })}</h3>
          <button type="button" class="btn red sm" onclick={() => (pickingDecks = true)}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newDeck")}
          </button>
        </div>
        {#if draft.decks.length === 0}
          <p class="empty">{t("cr.creatorMod.noDecksYetADeck")}</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.decks as deck, i (deck.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label={t("cr.creatorMod.editName", { name: deck.name })} onclick={() => focusItem("deck", i)}></button>
                  <div aria-hidden="true">
                    <DeckCard {deck} mod={draft} artUrl={art[deck.key] ?? null} compact />
                  </div>
                </div>
                {#if itemError("decks", i)}<p class="field-error" role="alert">{itemError("decks", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "vouchers"}
      <section aria-labelledby="voucher-grid">
        <div class="section-head">
          <h3 id="voucher-grid" class="section-title">{t("cr.count.voucher", { count: draft.vouchers.length })}</h3>
          <button type="button" class="btn red sm" onclick={() => (pickingVouchers = true)}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newVoucher")}
          </button>
        </div>
        {#if draft.vouchers.length === 0}
          <p class="empty">{t("cr.creatorMod.noVouchersYetAVoucher")}</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.vouchers as voucher, i (voucher.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label={t("cr.creatorMod.editName", { name: voucher.name })} onclick={() => focusItem("voucher", i)}></button>
                  <div aria-hidden="true">
                    <VoucherCard {voucher} mod={draft} artUrl={art[voucher.key] ?? null} compact />
                  </div>
                </div>
                {#if itemError("vouchers", i)}<p class="field-error" role="alert">{itemError("vouchers", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "challenges"}
      <section aria-labelledby="challenge-grid">
        <div class="section-head">
          <h3 id="challenge-grid" class="section-title">{t("cr.count.challenge", { count: draft.challenges.length })}</h3>
          <button type="button" class="btn red sm" onclick={() => (pickingChallenges = true)}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newChallenge")}
          </button>
        </div>
        {#if draft.challenges.length === 0}
          <p class="empty">{t("cr.creatorMod.noChallengesYetAChallenge")}</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.challenges as challenge, i (challenge.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label={t("cr.creatorMod.editName", { name: challenge.name })} onclick={() => focusItem("challenge", i)}></button>
                  <div aria-hidden="true">
                    <ChallengeCard {challenge} mod={draft} compact />
                  </div>
                </div>
                {#if itemError("challenges", i)}<p class="field-error" role="alert">{itemError("challenges", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "tags"}
      <section aria-labelledby="tag-grid">
        <div class="section-head">
          <h3 id="tag-grid" class="section-title">{t("cr.count.tag", { count: draft.tags.length })}</h3>
          <button type="button" class="btn red sm" onclick={() => (pickingTags = true)}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newTag")}
          </button>
        </div>
        {#if draft.tags.length === 0}
          <p class="empty">{t("cr.creatorMod.noTagsYetATag")}</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.tags as tag, i (tag.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label={t("cr.creatorMod.editName", { name: tag.name })} onclick={() => focusItem("tag", i)}></button>
                  <div aria-hidden="true">
                    <TagCard {tag} mod={draft} artUrl={art[tag.key] ?? null} compact />
                  </div>
                </div>
                {#if itemError("tags", i)}<p class="field-error" role="alert">{itemError("tags", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "blinds"}
      <section aria-labelledby="blind-grid">
        <div class="section-head">
          <h3 id="blind-grid" class="section-title">{t("cr.count.blind", { count: draft.blinds.length })}</h3>
          <button type="button" class="btn red sm" onclick={() => (pickingBlinds = true)}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newBlind")}
          </button>
        </div>
        {#if draft.blinds.length === 0}
          <p class="empty">{t("cr.creatorMod.noBlindsYetABoss")}</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.blinds as blind, i (blind.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label={t("cr.creatorMod.editName", { name: blind.name })} onclick={() => focusItem("blind", i)}></button>
                  <div aria-hidden="true">
                    <BlindCard {blind} artUrl={art[blind.key] ?? null} compact />
                  </div>
                </div>
                {#if itemError("blinds", i)}<p class="field-error" role="alert">{itemError("blinds", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "boosters"}
      <section aria-labelledby="booster-grid">
        <div class="section-head">
          <h3 id="booster-grid" class="section-title">{t("cr.count.pack", { count: draft.boosters.length })}</h3>
          <button type="button" class="btn red sm" onclick={() => (pickingBoosters = true)}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newPack")}
          </button>
        </div>
        {#if draft.boosters.length === 0}
          <p class="empty">{t("cr.creatorMod.noPacksYetABooster")}</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.boosters as booster, i (booster.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label={t("cr.creatorMod.editName", { name: booster.name })} onclick={() => focusItem("booster", i)}></button>
                  <div aria-hidden="true">
                    <BoosterCard {booster} mod={draft} artUrl={art[booster.key] ?? null} compact />
                  </div>
                </div>
                {#if itemError("boosters", i)}<p class="field-error" role="alert">{itemError("boosters", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "enhancements"}
      <section aria-labelledby="enhancement-grid">
        <div class="section-head">
          <h3 id="enhancement-grid" class="section-title">{t("cr.count.enhancement", { count: draft.enhancements.length })}</h3>
          <button type="button" class="btn red sm" onclick={() => (pickingEnhancements = true)}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newEnhancement")}
          </button>
        </div>
        {#if draft.enhancements.length === 0}
          <p class="empty">{t("cr.creatorMod.noEnhancementsYetAnEnhancement")}</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.enhancements as card, i (card.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label={t("cr.creatorMod.editName", { name: card.name })} onclick={() => focusItem("enhancement", i)}></button>
                  <div aria-hidden="true">
                    <EnhancementCard {card} artUrl={art[card.key] ?? null} compact />
                  </div>
                </div>
                {#if itemError("enhancements", i)}<p class="field-error" role="alert">{itemError("enhancements", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "seals"}
      <section aria-labelledby="seal-grid">
        <div class="section-head">
          <h3 id="seal-grid" class="section-title">{t("cr.count.seal", { count: draft.seals.length })}</h3>
          <button type="button" class="btn red sm" onclick={() => (pickingSeals = true)}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newSeal")}
          </button>
        </div>
        {#if draft.seals.length === 0}
          <p class="empty">{t("cr.creatorMod.noSealsYetASeal")}</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.seals as seal, i (seal.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label={t("cr.creatorMod.editName", { name: seal.name })} onclick={() => focusItem("seal", i)}></button>
                  <div aria-hidden="true">
                    <SealCard {seal} artUrl={art[seal.key] ?? null} compact />
                  </div>
                </div>
                {#if itemError("seals", i)}<p class="field-error" role="alert">{itemError("seals", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "editions"}
      <section aria-labelledby="edition-grid">
        <div class="section-head">
          <h3 id="edition-grid" class="section-title">{t("cr.count.edition", { count: draft.editions.length })}</h3>
          <button type="button" class="btn red sm" onclick={() => (pickingEditions = true)}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newEdition")}
          </button>
        </div>
        {#if draft.editions.length === 0}
          <p class="empty">{t("cr.creatorMod.noEditionsYetAnEdition")}</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.editions as edition, i (edition.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label={t("cr.creatorMod.editName", { name: edition.name })} onclick={() => focusItem("edition", i)}></button>
                  <div aria-hidden="true">
                    <EditionCard {edition} compact />
                  </div>
                </div>
                {#if itemError("editions", i)}<p class="field-error" role="alert">{itemError("editions", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "suits"}
      <section aria-labelledby="suit-grid">
        <div class="section-head">
          <h3 id="suit-grid" class="section-title">{t("cr.count.suit", { count: draft.suits.length })}</h3>
          <button type="button" class="btn red sm" onclick={() => (pickingSuits = true)}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newSuit")}
          </button>
        </div>
        {#if draft.suits.length === 0}
          <p class="empty">{t("cr.creatorMod.noSuitsYetASuit")}</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.suits as suit, i (suit.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label={t("cr.creatorMod.editName", { name: suit.name })} onclick={() => focusItem("suit", i)}></button>
                  <div aria-hidden="true">
                    <SuitCard {suit} iconUrl={art[suit.key] ?? null} compact />
                  </div>
                </div>
                {#if itemError("suits", i)}<p class="field-error" role="alert">{itemError("suits", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
      <section aria-labelledby="rank-grid">
        <div class="section-head">
          <h3 id="rank-grid" class="section-title">{t("cr.count.rank", { count: draft.ranks.length })}</h3>
          <button type="button" class="btn red sm" onclick={() => (pickingRanks = true)}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newRank")}
          </button>
        </div>
        {#if draft.ranks.length === 0}
          <p class="empty">{t("cr.creatorMod.noRanksYetARank")}</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.ranks as rank, i (rank.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label={t("cr.creatorMod.editName", { name: rank.name })} onclick={() => focusItem("rank", i)}></button>
                  <div aria-hidden="true">
                    <RankCard {rank} compact />
                  </div>
                </div>
                {#if itemError("ranks", i)}<p class="field-error" role="alert">{itemError("ranks", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "sounds"}
      <section aria-labelledby="sound-grid">
        <div class="section-head">
          <h3 id="sound-grid" class="section-title">{t("cr.count.sound", { count: draft.sounds.length })}</h3>
          <button type="button" class="btn red sm" onclick={addSound}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newSound")}
          </button>
        </div>
        {#if draft.sounds.length === 0}
          <p class="empty">{t("cr.creatorMod.noSoundsYetReplaceA")}</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.sounds as sound, i (sound.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label={t("cr.creatorMod.editName", { name: sound.name })} onclick={() => focusItem("sound", i)}></button>
                  <div aria-hidden="true">
                    <SoundCard {sound} compact />
                  </div>
                </div>
                {#if itemError("sounds", i)}<p class="field-error" role="alert">{itemError("sounds", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "textures"}
      <section aria-labelledby="texture-grid">
        <div class="section-head">
          <h3 id="texture-grid" class="section-title">{t("cr.count.texture", { count: draft.textures.length })}</h3>
          <button type="button" class="btn red sm" onclick={addTexture}>
            <Icon name="plus" size={16} /> {t("cr.creatorMod.newTexture")}
          </button>
        </div>
        {#if draft.textures.length === 0}
          <p class="empty">{t("cr.creatorMod.noTexturePatchesYetPick")}</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.textures as patch, i (patch.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label={t("cr.creatorMod.editAtlasXY", { atlas: patch.atlas, x: patch.x, y: patch.y })} onclick={() => focusItem("texture", i)}></button>
                  <div aria-hidden="true">
                    <TextureCard {patch} artUrl={art[patch.key] ?? null} compact />
                  </div>
                </div>
                {#if itemError("textures", i)}<p class="field-error" role="alert">{itemError("textures", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {/if}
  {/if}

  {#if codeTarget}
    {#key `${codeTarget.list}-${codeTarget.index}`}
      <ItemCodePanel
        list={codeTarget.list}
        index={codeTarget.index}
        item={codeTarget.item}
        kind={codeTarget.kind}
        payload={currentPayload}
        {fieldError}
        ondirty={markDirty}
      />
    {/key}
  {/if}
</div>

{#if picking}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (picking = false) }}>
    <div
      class="modal-sheet picker"
      role="dialog"
      aria-modal="true"
      aria-labelledby="new-joker-title"
      use:modal={{ onclose: () => (picking = false) }}
    >
      <header class="dialog-head">
        <h2 id="new-joker-title">{t("cr.creatorMod.newJoker")}</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label={t("cr.creatorMod.close")} onclick={() => (picking = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      <div class="choices">
        <button type="button" class="choice" data-autofocus onclick={() => addJoker(null)}>
          <strong>{t("cr.creatorMod.blank")}</strong>
          <span>{t("cr.creatorMod.anEmptyJokerYouFill")}</span>
        </button>
        {#each templates as template (template.id)}
          <button type="button" class="choice" onclick={() => addJoker(template.id)}>
            <strong>{template.name}</strong>
            <span>{blurbOf(template)}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

{#if pickingDecks}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (pickingDecks = false) }}>
    <div class="modal-sheet picker" role="dialog" aria-modal="true" aria-labelledby="new-deck-title" use:modal={{ onclose: () => (pickingDecks = false) }}>
      <header class="dialog-head">
        <h2 id="new-deck-title">{t("cr.creatorMod.newDeck")}</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label={t("cr.creatorMod.close")} onclick={() => (pickingDecks = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      <div class="choices">
        <button type="button" class="choice" data-autofocus onclick={() => addDeck(null)}>
          <strong>{t("cr.creatorMod.blank")}</strong>
          <span>{t("cr.creatorMod.anEmptyDeckYouFill")}</span>
        </button>
        {#each deckTemplates as template (template.id)}
          <button type="button" class="choice" onclick={() => addDeck(template.id)}>
            <strong>{template.name}</strong>
            <span>{blurbOf(template)}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

{#if pickingVouchers}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (pickingVouchers = false) }}>
    <div class="modal-sheet picker" role="dialog" aria-modal="true" aria-labelledby="new-voucher-title" use:modal={{ onclose: () => (pickingVouchers = false) }}>
      <header class="dialog-head">
        <h2 id="new-voucher-title">{t("cr.creatorMod.newVoucher")}</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label={t("cr.creatorMod.close")} onclick={() => (pickingVouchers = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      <div class="choices">
        <button type="button" class="choice" data-autofocus onclick={() => addVoucher(null)}>
          <strong>{t("cr.creatorMod.blank")}</strong>
          <span>{t("cr.creatorMod.anEmptyVoucherYouFill")}</span>
        </button>
        {#each voucherTemplates as template (template.id)}
          <button type="button" class="choice" onclick={() => addVoucher(template.id)}>
            <strong>{template.name}</strong>
            <span>{blurbOf(template)}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

{#if pickingChallenges}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (pickingChallenges = false) }}>
    <div class="modal-sheet picker" role="dialog" aria-modal="true" aria-labelledby="new-challenge-title" use:modal={{ onclose: () => (pickingChallenges = false) }}>
      <header class="dialog-head">
        <h2 id="new-challenge-title">{t("cr.creatorMod.newChallenge")}</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label={t("cr.creatorMod.close")} onclick={() => (pickingChallenges = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      <div class="choices">
        <button type="button" class="choice" data-autofocus onclick={() => addChallenge(null)}>
          <strong>{t("cr.creatorMod.blank")}</strong>
          <span>{t("cr.creatorMod.anEmptyChallengeYouFill")}</span>
        </button>
        {#each challengeTemplates as template (template.id)}
          <button type="button" class="choice" onclick={() => addChallenge(template.id)}>
            <strong>{template.name}</strong>
            <span>{blurbOf(template)}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

{#if pickingTags}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (pickingTags = false) }}>
    <div class="modal-sheet picker" role="dialog" aria-modal="true" aria-labelledby="new-tag-title" use:modal={{ onclose: () => (pickingTags = false) }}>
      <header class="dialog-head">
        <h2 id="new-tag-title">{t("cr.creatorMod.newTag")}</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label={t("cr.creatorMod.close")} onclick={() => (pickingTags = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      <div class="choices">
        <button type="button" class="choice" data-autofocus onclick={() => addTag(null)}>
          <strong>{t("cr.creatorMod.blank")}</strong>
          <span>{t("cr.creatorMod.anEmptyTagYouFill")}</span>
        </button>
        {#each tagTemplates as template (template.id)}
          <button type="button" class="choice" onclick={() => addTag(template.id)}>
            <strong>{template.name}</strong>
            <span>{blurbOf(template)}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

{#if pickingCards}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (pickingCards = false) }}>
    <div
      class="modal-sheet picker"
      role="dialog"
      aria-modal="true"
      aria-labelledby="new-card-title"
      use:modal={{ onclose: () => (pickingCards = false) }}
    >
      <header class="dialog-head">
        <h2 id="new-card-title">{t("cr.creatorMod.newCard")}</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label={t("cr.creatorMod.close")} onclick={() => (pickingCards = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      <div class="choices">
        <button type="button" class="choice" data-autofocus onclick={() => addCard(null)}>
          <strong>{t("cr.creatorMod.blank")}</strong>
          <span>{t("cr.creatorMod.anEmptyCardYouFill")}</span>
        </button>
        {#each cardTemplates as template (template.id)}
          <button type="button" class="choice" onclick={() => addCard(template.id)}>
            <strong>{template.name}</strong>
            <span>{blurbOf(template)}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

{#if pickingBlinds}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (pickingBlinds = false) }}>
    <div class="modal-sheet picker" role="dialog" aria-modal="true" aria-labelledby="new-blind-title" use:modal={{ onclose: () => (pickingBlinds = false) }}>
      <header class="dialog-head">
        <h2 id="new-blind-title">{t("cr.creatorMod.newBlind")}</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label={t("cr.creatorMod.close")} onclick={() => (pickingBlinds = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      <div class="choices">
        <button type="button" class="choice" data-autofocus onclick={() => addBlind(null)}>
          <strong>{t("cr.creatorMod.blank")}</strong>
          <span>{t("cr.creatorMod.anEmptyBossBlindYou")}</span>
        </button>
        {#each blindTemplates as template (template.id)}
          <button type="button" class="choice" onclick={() => addBlind(template.id)}>
            <strong>{template.name}</strong>
            <span>{blurbOf(template)}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

{#if pickingBoosters}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (pickingBoosters = false) }}>
    <div class="modal-sheet picker" role="dialog" aria-modal="true" aria-labelledby="new-booster-title" use:modal={{ onclose: () => (pickingBoosters = false) }}>
      <header class="dialog-head">
        <h2 id="new-booster-title">{t("cr.creatorMod.newPack")}</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label={t("cr.creatorMod.close")} onclick={() => (pickingBoosters = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      <div class="choices">
        <button type="button" class="choice" data-autofocus onclick={() => addBooster(null)}>
          <strong>{t("cr.creatorMod.blank")}</strong>
          <span>{t("cr.creatorMod.anEmptyBoosterPackYou")}</span>
        </button>
        {#each boosterTemplates as template (template.id)}
          <button type="button" class="choice" onclick={() => addBooster(template.id)}>
            <strong>{template.name}</strong>
            <span>{blurbOf(template)}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

{#if pickingEnhancements}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (pickingEnhancements = false) }}>
    <div class="modal-sheet picker" role="dialog" aria-modal="true" aria-labelledby="new-enhancement-title" use:modal={{ onclose: () => (pickingEnhancements = false) }}>
      <header class="dialog-head">
        <h2 id="new-enhancement-title">{t("cr.creatorMod.newEnhancement")}</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label={t("cr.creatorMod.close")} onclick={() => (pickingEnhancements = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      <div class="choices">
        <button type="button" class="choice" data-autofocus onclick={() => addEnhancement(null)}>
          <strong>{t("cr.creatorMod.blank")}</strong>
          <span>{t("cr.creatorMod.anEmptyEnhancementYouFill")}</span>
        </button>
        {#each enhancementTemplates as template (template.id)}
          <button type="button" class="choice" onclick={() => addEnhancement(template.id)}>
            <strong>{template.name}</strong>
            <span>{blurbOf(template)}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

{#if pickingSeals}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (pickingSeals = false) }}>
    <div class="modal-sheet picker" role="dialog" aria-modal="true" aria-labelledby="new-seal-title" use:modal={{ onclose: () => (pickingSeals = false) }}>
      <header class="dialog-head">
        <h2 id="new-seal-title">{t("cr.creatorMod.newSeal")}</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label={t("cr.creatorMod.close")} onclick={() => (pickingSeals = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      <div class="choices">
        <button type="button" class="choice" data-autofocus onclick={() => addSeal(null)}>
          <strong>{t("cr.creatorMod.blank")}</strong>
          <span>{t("cr.creatorMod.anEmptySealYouFill")}</span>
        </button>
        {#each sealTemplates as template (template.id)}
          <button type="button" class="choice" onclick={() => addSeal(template.id)}>
            <strong>{template.name}</strong>
            <span>{blurbOf(template)}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

{#if pickingEditions}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (pickingEditions = false) }}>
    <div class="modal-sheet picker" role="dialog" aria-modal="true" aria-labelledby="new-edition-title" use:modal={{ onclose: () => (pickingEditions = false) }}>
      <header class="dialog-head">
        <h2 id="new-edition-title">{t("cr.creatorMod.newEdition")}</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label={t("cr.creatorMod.close")} onclick={() => (pickingEditions = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      <div class="choices">
        <button type="button" class="choice" data-autofocus onclick={() => addEdition(null)}>
          <strong>{t("cr.creatorMod.blank")}</strong>
          <span>{t("cr.creatorMod.anEmptyEditionYouFill")}</span>
        </button>
        {#each editionTemplates as template (template.id)}
          <button type="button" class="choice" onclick={() => addEdition(template.id)}>
            <strong>{template.name}</strong>
            <span>{blurbOf(template)}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

{#if pickingSuits}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (pickingSuits = false) }}>
    <div class="modal-sheet picker" role="dialog" aria-modal="true" aria-labelledby="new-suit-title" use:modal={{ onclose: () => (pickingSuits = false) }}>
      <header class="dialog-head">
        <h2 id="new-suit-title">{t("cr.creatorMod.newSuit")}</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label={t("cr.creatorMod.close")} onclick={() => (pickingSuits = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      <div class="choices">
        <button type="button" class="choice" data-autofocus onclick={() => addSuit(null)}>
          <strong>{t("cr.creatorMod.blank")}</strong>
          <span>{t("cr.creatorMod.anEmptySuitYouFill")}</span>
        </button>
        {#each suitTemplates as template (template.id)}
          <button type="button" class="choice" onclick={() => addSuit(template.id)}>
            <strong>{template.name}</strong>
            <span>{blurbOf(template)}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

{#if pickingRanks}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (pickingRanks = false) }}>
    <div class="modal-sheet picker" role="dialog" aria-modal="true" aria-labelledby="new-rank-title" use:modal={{ onclose: () => (pickingRanks = false) }}>
      <header class="dialog-head">
        <h2 id="new-rank-title">{t("cr.creatorMod.newRank")}</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label={t("cr.creatorMod.close")} onclick={() => (pickingRanks = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      <div class="choices">
        <button type="button" class="choice" data-autofocus onclick={() => addRank(null)}>
          <strong>{t("cr.creatorMod.blank")}</strong>
          <span>{t("cr.creatorMod.anEmptyRankYouFill")}</span>
        </button>
        {#each rankTemplates as template (template.id)}
          <button type="button" class="choice" onclick={() => addRank(template.id)}>
            <strong>{template.name}</strong>
            <span>{blurbOf(template)}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

{#if sharing}
  <ShareDialog mod={draft} onclose={() => (sharing = false)} />
{/if}

{#if testing}
  <TestRunDialog mod={draft} focus={testing.focus} onclose={() => (testing = null)} onlaunched={() => void afterTest()} />
{/if}

{#if codeOpen}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (codeOpen = false) }}>
    <div
      class="modal-sheet code-sheet"
      role="dialog"
      aria-modal="true"
      aria-labelledby="code-title"
      use:modal={{ onclose: () => (codeOpen = false) }}
    >
      <header class="dialog-head">
        <h2 id="code-title">{t("cr.creatorMod.generatedMod")}</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label={t("cr.creatorMod.close")} onclick={() => (codeOpen = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      {#if codeBusy}
        <p class="hint" role="status">{t("cr.creatorMod.building")}</p>
      {:else if code}
        {#if code.warnings.length}
          <ul class="warnings">
            {#each code.warnings as warning, i (i)}
              <li>{warning}</li>
            {/each}
          </ul>
        {/if}
        <section>
          <div class="section-head">
            <h3 class="section-title">{t("cr.creatorMod.mainLua")}</h3>
            <button type="button" class="btn ghost sm" onclick={() => void copyText(code?.main_lua ?? "", "main.lua")}>
              <Icon name="copy" size={14} /> {t("cr.creatorMod.copy")}
            </button>
          </div>
          <CodeEditor value={code.main_lua} label="main.lua" readonly lines={30} testid="main-lua" />
        </section>
        <section>
          <div class="section-head">
            <h3 class="section-title">{t("cr.creatorMod.manifestJson")}</h3>
            <button type="button" class="btn ghost sm" onclick={() => void copyText(code?.manifest_json ?? "", "manifest.json")}>
              <Icon name="copy" size={14} /> {t("cr.creatorMod.copy")}
            </button>
          </div>
          <pre>{code.manifest_json}</pre>
        </section>
      {/if}
    </div>
  </div>
{/if}

<style>
  .mod {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .sub-header,
  .actions,
  .row,
  .section-head,
  .hex,
  .dialog-head {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    flex-wrap: wrap;
  }

  .title-block {
    min-width: 0;
  }

  .sub-header h2,
  .dialog-head h2 {
    margin: 0;
    font-size: 1.25rem;
    font-weight: 800;
  }

  .id,
  .hint,
  .empty {
    margin: 0;
    color: var(--muted);
    font-size: 0.8rem;
  }

  .save {
    margin: 0 0 0 auto;
    color: var(--muted);
    font-size: 0.82rem;
    font-weight: 700;
    min-height: 1.2em;
  }

  .hand-banner {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  .hand-banner a {
    margin-left: auto;
    color: var(--gold-text);
    font-weight: 700;
  }

  .mod-code summary {
    cursor: pointer;
    list-style: none;
  }

  .mod-code summary::-webkit-details-marker {
    display: none;
  }

  .mod-code summary .section-title {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin: 0;
  }

  .mod-code details[open] > summary {
    margin-bottom: var(--space-3);
  }

  .mod-code details > :global(* + *) {
    margin-top: var(--space-2);
  }

  .lua-problems {
    list-style: none;
    margin: 6px 0 0;
    padding: 0;
    color: var(--red-text);
    font-size: 0.82rem;
  }

  .lua-problems li {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .section-card {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-3);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }

  .field.wide {
    grid-column: 1 / -1;
  }

  .field-label {
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text-2);
  }

  .field-error {
    color: var(--red-text);
    font-size: 0.78rem;
    font-weight: 700;
  }

  input[aria-invalid="true"],
  textarea[aria-invalid="true"] {
    border-color: var(--red);
  }

  textarea {
    width: 100%;
    resize: vertical;
  }

  .hex input[type="color"] {
    width: 42px;
    height: 36px;
    padding: 2px;
    background: var(--bg-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
  }

  .hex input:not([type="color"]) {
    width: 8rem;
    font-family: var(--font-mono);
    text-transform: uppercase;
  }

  .confirm {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    flex-wrap: wrap;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--red-soft);
    border: 1px solid var(--red-border);
    color: var(--red-text);
    font-weight: 700;
  }

  .segments {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 4px;
    border-radius: var(--radius-md);
    border: 1px solid var(--line);
    background: var(--bg-2);
    width: fit-content;
    max-width: 100%;
  }

  .segment {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-weight: 700;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }

  .segment[aria-selected="true"] {
    background: var(--panel);
    border-color: var(--line-hi);
    color: var(--text);
    box-shadow: var(--shadow-card);
  }

  .count {
    min-width: 1.1rem;
    padding: 0 5px;
    border-radius: var(--radius-pill);
    background: var(--bg);
    color: var(--text-2);
    font-size: 0.72rem;
  }

  .plain-list {
    list-style: none;
    padding: 0;
    margin: var(--space-3) 0 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .row-hit {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: 10px 12px;
    border-radius: var(--radius-md);
    border: 1px solid var(--line);
    background: var(--bg-2);
    color: var(--text);
    font: inherit;
    cursor: pointer;
    text-align: left;
  }

  .row-hit:hover,
  .row-hit:focus-visible {
    border-color: var(--line-strong);
    background: var(--surface-hover);
  }

  .mini-badge {
    padding: 3px 8px;
    border-radius: var(--radius-pill);
    color: #fff;
    font-size: 0.78rem;
    font-weight: 800;
  }

  .row-meta {
    color: var(--muted);
    font-size: 0.8rem;
    font-weight: 700;
  }

  .joker-grid {
    list-style: none;
    padding: 0;
    margin: var(--space-3) 0 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: var(--space-4);
  }

  .slot {
    position: relative;
    display: flex;
    justify-content: center;
  }

  .hit {
    position: absolute;
    inset: 0;
    z-index: 1;
    border: none;
    border-radius: 16px;
    background: transparent;
    cursor: pointer;
  }

  .hit:hover {
    box-shadow: var(--shadow-card-hover);
  }

  .hit:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 3px;
  }

  .picker,
  .code-sheet {
    width: min(640px, 100%);
    padding: var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .code-sheet {
    width: min(920px, 100%);
  }

  .dialog-head {
    justify-content: space-between;
  }

  .choices {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .choice {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    width: 100%;
    text-align: left;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    border: 1px solid var(--line);
    background: var(--bg-2);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }

  .choice:hover,
  .choice:focus-visible {
    border-color: var(--line-strong);
    background: var(--surface-hover);
  }

  .choice span {
    color: var(--muted);
    font-size: 0.84rem;
  }

  .warnings {
    margin: 0;
    padding-left: 1.1rem;
    color: var(--gold-text);
  }

  pre {
    margin: 0;
    padding: 12px;
    max-height: 280px;
    overflow: auto;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--bg);
    font-family: var(--font-mono);
    font-size: 0.78rem;
    line-height: 1.45;
    white-space: pre;
  }

  @media (max-width: 720px) {
    .grid {
      grid-template-columns: 1fr;
    }

    .save {
      margin-left: 0;
    }
  }
</style>
