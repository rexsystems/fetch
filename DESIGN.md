# Fetch: design direction

**Reading this as:** a download library for people who run Minecraft servers, in the voice of a big, serious dog who brings things back. Dial: ENERGY 3 / RHYTHM 3 / MOTION 2.

## Who it belongs to

Fetch is named after what Rex does. Rex is the RexSystems dog, and the photo is really him. He appears where something is brought back or can't be found: the front page, empty results, and missing pages. Nowhere else, so he keeps his weight.

## Color, and why

Dogs see blue and yellow. The palette is what Rex sees.

| Name | Light | Dark | Used for |
|---|---|---|---|
| Collar blue | `#2a4fd0` | `#3f63e6` | The hero, main buttons |
| Night navy | `#18213f` | `#0e1430` | Text, the category band, the footer |
| Ball yellow | `#f7ce2e` | same | The one accent: the ball, the current tab, "Made with AI" |
| Fog | `#eef1f9` | `#131a33` | The ground |

Red only means "blocked" or "deletes something". Nothing else gets a color.

## Type, and why

- **Gabarito** for headings and controls. Round and heavy, like a name stamped on a dog tag.
- **Atkinson Hyperlegible Next** for text. Version numbers and hashes are the content here, and it keeps `1`, `l`, `0` and `O` apart.

## Motif

Pixels against a photo. Every icon is drawn on a 10 by 10 grid in `src/views/icons.ts`, like the items in the game, and so is the ball. The throw line is made of square dots. Rex is the only thing that isn't pixels.

## Layout

- The front page changes shape at every section: a photo hero, one lead project with a tight list beside it, a dark band of categories, a yellow band about AI, then plain rows.
- Lists are rows, not cards, because people compare versions and downloads down a column. A grid view is there for looking at icons.
- Radius: 14px for things you type in or press hardest, 8px for small controls, 4px for labels. Pixel things have none.
- One shadow, only for what floats over the page: menus, suggestions and dialogs.

## Motion

- The ball flies to Rex when you search. It confirms the search was sent.
- A thin bar runs along the top while a page loads.
- Menus and dialogs open in 120ms so you see where they came from.
- Nothing loops. Everything stops with `prefers-reduced-motion`.

## Words

Say what a button does ("Download 1.2.0", "Send for review"). Numbers are counted, never invented: a section with nothing in it isn't shown, or says what would fill it.
