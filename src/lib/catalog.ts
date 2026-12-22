export const TYPES = ["plugin", "resourcepack", "datapack"] as const;
export type ProjectType = (typeof TYPES)[number];

export const TYPE_LABEL: Record<ProjectType, { one: string; many: string }> = {
  plugin: { one: "Plugin", many: "Plugins" },
  resourcepack: { one: "Resource pack", many: "Resource packs" },
  datapack: { one: "Datapack", many: "Datapacks" },
};

export const LOADERS = ["paper", "spigot", "bukkit", "purpur", "folia", "velocity", "bungeecord", "waterfall"] as const;
export const LOADER_LABEL: Record<string, string> = {
  paper: "Paper", spigot: "Spigot", bukkit: "Bukkit", purpur: "Purpur", folia: "Folia",
  velocity: "Velocity", bungeecord: "BungeeCord", waterfall: "Waterfall",
};

export const CATEGORIES: Record<ProjectType, Record<string, string>> = {
  plugin: {
    admin: "Admin tools", chat: "Chat", cosmetic: "Cosmetics", economy: "Economy", fun: "Fun", games: "Minigames",
    library: "Library", management: "Server management", mobs: "Mobs", optimization: "Optimization",
    protection: "Protection", social: "Social", teleport: "Teleport", utility: "Utility", world: "World",
  },
  resourcepack: {
    audio: "Audio", blocks: "Blocks", fonts: "Fonts", gui: "GUI", items: "Items", mobs: "Mobs", models: "3D models",
    pvp: "PvP", realistic: "Realistic", simplistic: "Simplistic", themed: "Themed", tweaks: "Tweaks", "vanilla-like": "Vanilla-like",
  },
  datapack: {
    adventure: "Adventure", crafting: "Crafting", equipment: "Equipment", games: "Minigames", loot: "Loot", magic: "Magic",
    mobs: "Mobs", technology: "Technology", utility: "Utility", worldgen: "World generation",
  },
};

export const LICENSES: Record<string, string> = {
  "MIT": "MIT",
  "Apache-2.0": "Apache 2.0",
  "GPL-3.0-only": "GPL 3.0",
  "LGPL-3.0-only": "LGPL 3.0",
  "AGPL-3.0-only": "AGPL 3.0",
  "MPL-2.0": "MPL 2.0",
  "BSD-3-Clause": "BSD 3-Clause",
  "CC0-1.0": "CC0 (public domain)",
  "CC-BY-4.0": "CC BY 4.0",
  "CC-BY-SA-4.0": "CC BY-SA 4.0",
  "CC-BY-NC-4.0": "CC BY-NC 4.0",
  "ARR": "All rights reserved",
};

export const AI_LEVELS = ["none", "assisted", "generated"] as const;
export type AiLevel = (typeof AI_LEVELS)[number];
export const AI_LABEL: Record<AiLevel, string> = {
  none: "No AI", assisted: "AI-assisted", generated: "Made with AI",
};

export const CHANNELS = ["release", "beta", "alpha"] as const;

/** Used until the daily job has pulled the current list from Mojang. */
export const FALLBACK_GAME_VERSIONS = [
  "26.4.1", "26.4", "26.3", "26.2", "26.1.2", "26.1.1", "26.1", "1.21.11", "1.21.10", "1.21.9", "1.21.8", "1.21.7", "1.21.6",
  "1.21.5", "1.21.4", "1.21.3", "1.21.2", "1.21.1", "1.21", "1.20.6", "1.20.5", "1.20.4", "1.20.3", "1.20.2", "1.20.1", "1.20",
  "1.19.4", "1.19.3", "1.19.2", "1.19.1", "1.19", "1.18.2", "1.18.1", "1.18", "1.17.1", "1.17", "1.16.5", "1.16.4", "1.16.3",
  "1.16.2", "1.16.1", "1.16", "1.15.2", "1.15.1", "1.15", "1.14.4", "1.14.3", "1.14.2", "1.14.1", "1.14", "1.13.2", "1.13.1",
  "1.13", "1.12.2", "1.12.1", "1.12", "1.11.2", "1.11", "1.10.2", "1.10", "1.9.4", "1.9", "1.8.9", "1.8.8", "1.8",
];

export const MAX_FILE: Record<ProjectType, number> = {
  plugin: 40 * 1024 * 1024,
  resourcepack: 95 * 1024 * 1024,
  datapack: 40 * 1024 * 1024,
};
export const MAX_IMAGE = 4 * 1024 * 1024;
export const MAX_GALLERY = 12;
