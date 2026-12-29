//! The fixed lists: kinds of project, what they run on, categories, licenses.
use serde::{Deserialize, Serialize};

type Pairs = &'static [(&'static str, &'static str)];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind { Plugin, Mod, ResourcePack, Datapack, Shader, Modpack }

pub const KINDS: [Kind; 6] = [Kind::Plugin, Kind::Mod, Kind::ResourcePack, Kind::Datapack, Kind::Shader, Kind::Modpack];
const MB: u64 = 1024 * 1024;

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> { KINDS.into_iter().find(|k| k.id() == s) }
    pub fn from_path(s: &str) -> Option<Kind> { KINDS.into_iter().find(|k| k.path() == s) }
    pub const fn id(self) -> &'static str {
        match self { Kind::Plugin => "plugin", Kind::Mod => "mod", Kind::ResourcePack => "resourcepack", Kind::Datapack => "datapack", Kind::Shader => "shader", Kind::Modpack => "modpack" }
    }
    pub const fn path(self) -> &'static str {
        match self { Kind::Plugin => "/plugins", Kind::Mod => "/mods", Kind::ResourcePack => "/resource-packs", Kind::Datapack => "/datapacks", Kind::Shader => "/shaders", Kind::Modpack => "/modpacks" }
    }
    pub const fn one(self) -> &'static str {
        match self { Kind::Plugin => "Plugin", Kind::Mod => "Mod", Kind::ResourcePack => "Resource pack", Kind::Datapack => "Datapack", Kind::Shader => "Shader", Kind::Modpack => "Modpack" }
    }
    pub const fn many(self) -> &'static str {
        match self { Kind::Plugin => "Plugins", Kind::Mod => "Mods", Kind::ResourcePack => "Resource packs", Kind::Datapack => "Datapacks", Kind::Shader => "Shaders", Kind::Modpack => "Modpacks" }
    }
    pub const fn about(self) -> &'static str {
        match self {
            Kind::Plugin => "Drop the file into your server's plugins folder and restart. Players don't install anything.",
            Kind::Mod => "Add things to the game itself. They need a loader like Fabric or NeoForge.",
            Kind::ResourcePack => "Change how the game looks and sounds. They work on any server.",
            Kind::Datapack => "Change how a world plays, with no server software needed.",
            Kind::Shader => "New light, water and shadows. They need Iris or OptiFine.",
            Kind::Modpack => "A set of mods that work together, installed in one go by your launcher.",
        }
    }
    pub const fn ext(self) -> &'static str {
        match self { Kind::Plugin | Kind::Mod => ".jar", Kind::Modpack => ".mrpack", _ => ".zip" }
    }
    pub const fn max_file(self) -> u64 { match self { Kind::Plugin | Kind::Mod | Kind::Datapack => 40 * MB, _ => 95 * MB } }
    pub const fn is_jar(self) -> bool { matches!(self, Kind::Plugin | Kind::Mod) }
    pub const fn loaders(self) -> &'static [&'static str] {
        match self {
            Kind::Plugin => &["paper", "spigot", "bukkit", "purpur", "folia", "velocity", "bungeecord", "waterfall"],
            Kind::Mod | Kind::Modpack => &["fabric", "neoforge", "forge", "quilt"],
            Kind::Shader => &["iris", "optifine"],
            _ => &[],
        }
    }
    pub const fn categories(self) -> Pairs {
        match self {
            Kind::Plugin => &[
                ("admin", "Admin tools"), ("chat", "Chat"), ("cosmetic", "Cosmetics"), ("economy", "Economy"), ("fun", "Fun"), ("games", "Minigames"), ("library", "Library"),
                ("management", "Server management"), ("mobs", "Mobs"), ("optimization", "Optimization"), ("protection", "Protection"), ("social", "Social"), ("teleport", "Teleport"), ("utility", "Utility"), ("world", "World"),
            ],
            Kind::Mod => &[
                ("adventure", "Adventure"), ("cosmetic", "Cosmetics"), ("equipment", "Equipment"), ("food", "Food"), ("fun", "Fun"), ("library", "Library"), ("magic", "Magic"), ("mobs", "Mobs"),
                ("optimization", "Optimization"), ("social", "Social"), ("storage", "Storage"), ("technology", "Technology"), ("transport", "Transport"), ("utility", "Utility"), ("worldgen", "World generation"),
            ],
            Kind::ResourcePack => &[
                ("audio", "Audio"), ("blocks", "Blocks"), ("fonts", "Fonts"), ("gui", "GUI"), ("items", "Items"), ("mobs", "Mobs"), ("models", "3D models"), ("pvp", "PvP"),
                ("realistic", "Realistic"), ("simplistic", "Simplistic"), ("themed", "Themed"), ("tweaks", "Tweaks"), ("vanilla-like", "Vanilla-like"),
            ],
            Kind::Datapack => &[
                ("adventure", "Adventure"), ("crafting", "Crafting"), ("equipment", "Equipment"), ("games", "Minigames"), ("loot", "Loot"), ("magic", "Magic"), ("mobs", "Mobs"),
                ("technology", "Technology"), ("utility", "Utility"), ("worldgen", "World generation"),
            ],
            Kind::Shader => &[
                ("cartoon", "Cartoon"), ("fantasy", "Fantasy"), ("realistic", "Realistic"), ("vanilla-like", "Vanilla-like"), ("potato", "Runs on anything"), ("optimization", "Light on your PC"), ("heavy", "Needs a strong PC"),
            ],
            Kind::Modpack => &[
                ("adventure", "Adventure"), ("combat", "Combat"), ("fun", "Fun"), ("kitchen-sink", "A bit of everything"), ("magic", "Magic"), ("optimization", "Optimization"), ("quests", "Quests"),
                ("technology", "Technology"), ("vanilla-like", "Vanilla-like"), ("worldgen", "Exploration"),
            ],
        }
    }
    pub fn category(self, id: &str) -> Option<&'static str> { label_in(self.categories(), id) }
}

fn label_in(list: Pairs, id: &str) -> Option<&'static str> { list.iter().find(|(k, _)| *k == id).map(|(_, l)| *l) }

pub const LOADERS: Pairs = &[
    ("paper", "Paper"), ("spigot", "Spigot"), ("bukkit", "Bukkit"), ("purpur", "Purpur"), ("folia", "Folia"), ("velocity", "Velocity"), ("bungeecord", "BungeeCord"), ("waterfall", "Waterfall"),
    ("fabric", "Fabric"), ("neoforge", "NeoForge"), ("forge", "Forge"), ("quilt", "Quilt"), ("iris", "Iris"), ("optifine", "OptiFine"),
];
pub fn loader(id: &str) -> &str { label_in(LOADERS, id).unwrap_or(id) }

pub const LICENSES: Pairs = &[
    ("MIT", "MIT"), ("Apache-2.0", "Apache 2.0"), ("GPL-3.0-only", "GPL 3.0"), ("LGPL-3.0-only", "LGPL 3.0"), ("AGPL-3.0-only", "AGPL 3.0"), ("GPL-3.0-or-later", "GPL 3.0 or later"), ("LGPL-3.0-or-later", "LGPL 3.0 or later"), ("AGPL-3.0-or-later", "AGPL 3.0 or later"), ("EPL-2.0", "EPL 2.0"), ("MPL-2.0", "MPL 2.0"), ("BSD-3-Clause", "BSD 3-Clause"),
    ("CC0-1.0", "CC0 (public domain)"), ("CC-BY-4.0", "CC BY 4.0"), ("CC-BY-SA-4.0", "CC BY-SA 4.0"), ("CC-BY-NC-4.0", "CC BY-NC 4.0"), ("ARR", "All rights reserved"),
];
pub fn license(id: &str) -> &str { label_in(LICENSES, id).unwrap_or(id) }

pub const AI: Pairs = &[("none", "No AI"), ("assisted", "AI-assisted"), ("generated", "Made with AI")];
pub fn ai(id: &str) -> &str { label_in(AI, id).unwrap_or(id) }
/// Where a mod has to be installed.
pub const SIDES: &[(&str, &str, &str)] = &[
    ("client", "Client only", "Players install it. It works on any server."), ("server", "Server only", "The server installs it. Players join without it."),
    ("both", "Client and server", "It has to be on both."), ("either", "Client or server", "It works on one of them alone."),
];
pub fn side(id: &str) -> Option<&'static str> { SIDES.iter().find(|s| s.0 == id).map(|s| s.1) }
pub const SIDE_FILTERS: Pairs = &[("client", "Only players need it"), ("server", "Only the server needs it"), ("both", "Needed on both")];
pub const CHANNELS: Pairs = &[("release", "Release"), ("beta", "Beta"), ("alpha", "Alpha")];
pub fn channel(id: &str) -> &str { label_in(CHANNELS, id).unwrap_or(id) }
pub const SORTS: Pairs = &[("relevance", "Best match"), ("trending", "Trending"), ("downloads", "Downloads"), ("follows", "Followers"), ("newest", "Newest"), ("updated", "Recently updated"), ("name", "Name")];
/// How recently a project was updated, and how many days that is.
pub const UPDATED_FILTERS: &[(&str, &str, i64)] = &[("week", "Past week", 7), ("month", "Past month", 30), ("quarter", "Past 3 months", 91), ("year", "Past year", 365)];
pub fn updated_days(id: &str) -> Option<i64> { UPDATED_FILTERS.iter().find(|u| u.0 == id).map(|u| u.2) }
pub const AI_FILTERS: Pairs = &[("not-generated", "Hide made with AI"), ("none", "Only no AI"), ("generated", "Only made with AI")];
pub const REPORTS: Pairs = &[("malware", "It's harmful to servers or players"), ("stolen", "It's someone else's work"), ("ai", "AI use isn't labelled"), ("other", "Something else")];

/// Where people can log in from.
pub const PROVIDERS: Pairs = &[("github", "GitHub"), ("discord", "Discord")];
pub fn provider(id: &str) -> &str { label_in(PROVIDERS, id).unwrap_or(id) }
/// What we may email about.
pub const MAIL: &[(&str, &str, &str)] = &[("work", "Your own projects", "Reviews, answers from moderators, invitations and what your AI suggests."), ("updates", "New versions of what you follow", "At most once a day, in the evening.")];

/// What a key may do. Publishing is its own box to tick, so a leaked CI key for drafts stays harmless.
pub const SCOPES: &[(&str, &str, &str)] = &[
    ("read", "Read", "Your drafts, notifications and numbers"),
    ("drafts", "Write drafts", "Create and edit projects and versions, upload files. Also logs in to the MCP server"),
    ("publish", "Publish", "Make versions public and take them down"),
    ("social", "Follow and list", "Follow projects and change your lists"),
    ("delete", "Delete", "Delete projects and versions for good"),
];

pub const MAX_IMAGE: usize = 4 * 1024 * 1024;
pub const MAX_GALLERY: i64 = 12;

/// Used until the daily job has pulled the current list from Mojang.
pub const GAME_VERSIONS: &[&str] = &[
    "26.4.1", "26.4", "26.3", "26.2", "26.1.2", "26.1.1", "26.1", "1.21.11", "1.21.10", "1.21.9", "1.21.8", "1.21.7", "1.21.6", "1.21.5", "1.21.4", "1.21.3", "1.21.2", "1.21.1", "1.21",
    "1.20.6", "1.20.5", "1.20.4", "1.20.3", "1.20.2", "1.20.1", "1.20", "1.19.4", "1.19.3", "1.19.2", "1.19.1", "1.19", "1.18.2", "1.18.1", "1.18", "1.17.1", "1.17", "1.16.5", "1.16.4", "1.16.3",
    "1.16.2", "1.16.1", "1.16", "1.15.2", "1.15.1", "1.15", "1.14.4", "1.14.3", "1.14.2", "1.14.1", "1.14", "1.13.2", "1.13.1", "1.13", "1.12.2", "1.12.1", "1.12", "1.11.2", "1.11", "1.10.2", "1.10",
    "1.9.4", "1.9", "1.8.9", "1.8.8", "1.8",
];
