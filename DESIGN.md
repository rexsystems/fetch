# Fetch: design direction

**Reading this as:** a download library for people who run Minecraft servers, in the voice of a big, serious dog who brings things back. Dial: ENERGY 3 / RHYTHM 3 / MOTION 3.

## Who it belongs to

Fetch is named after what Rex does. Rex is the RexSystems dog. He is drawn as pixel art, with the shapes traced by hand over a photo of him: the white blaze, the black ears, the tan marks above tired eyes, the freckled muzzle. He appears where something is brought back or can't be found: the front page, empty results, and missing pages. Nowhere else, so he keeps his weight.

`tools/rex.py` draws him in layers and packs them for `web/rex.js`. He is 144 by 152 pixels and always shown at a whole-number size, so his pixels stay square.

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

Everything is pixels. Every icon is drawn on a 10 by 10 grid in `core/src/views/icons.rs`, like the items in the game, and so is the ball. Things you pick (cards, slots, panels) sit in a pixel frame whose corners step in by one.

**The hotbar** says which page you are on: slots in a frame, and the one you hold is yellow and sticks out. It is used on a project (About, Versions, Changes, Gallery), where it stays in reach while you scroll, and for page numbers under long lists.

**A project's own icon, blown up** until its pixels show, colors its card and the top of its page. It is the only decoration, and it belongs to that project.

## Layout

- The front page changes shape at every section: Rex, one lead project with a tight list beside it, a dark band of categories, cards, a yellow band about AI, then plain rows.
- Projects are cards, because people recognise a plugin by its icon. The whole card is the link. A list view is there for comparing downloads and versions down a column, and the choice is remembered.
- Radius: 14px for things you type in or press hardest, 8px for small controls, 4px for labels. Anything in a pixel frame has none.
- One shadow, only for what floats over the page: menus, suggestions, messages and dialogs.

## Controls

Nothing on the page is drawn by the browser: checkboxes, radios, dropdowns, file fields, validation messages, tooltips, "are you sure" questions and scrollbars are ours. Underneath, the real `<input>` and `<select>` are still there with their labels, so the keyboard, screen readers and forms without JavaScript work as people expect.

- The tick, the arrow and the radio dot are cut on the pixel grid, like the icons.
- A choice with a few short answers is a row you press (loaders, versions, channel). A long one is a dropdown you can type in.
- Changing many projects at once happens in a bar that only exists while something is picked. It has the yellow edge of the slot you hold, and stays at the bottom so the list above it can still be read.
- A mistake shows up next to its field and says what to do. What you typed stays.

## The server check

The answer someone came for is which files to replace, so those are first and have the only filled buttons. Files with nothing newer are last. A file we don't know isn't called wrong or unsafe: the page says what may be going on and offers a search. The version and server are asked before the folder, because the answer depends on them, and changing either one afterwards looks again without picking the folder twice.

## Speed

Something has to change on the screen the moment you press.

- A page is fetched while you point at its link, and swapped in without a reload.
- If it isn't there within 40 ms you get its skeleton, with everything we already know filled in: open a card and the name, summary and picture are there at once. Only the unknown parts are grey bars. They shimmer in steps, for five seconds at most.
- Following, removing and switching views happen first and are undone if the server says no.

## Motion

- The ball flies into Rex's mouth when you search. It confirms the search was sent. Press the ball and he brings it back.
- Rex moves when you do: he watches the pointer, tilts his head while you type, and likes being petted. He greets you for about four seconds, then sits still until you do something. He stops when he is off screen.
- The yellow slot slides to the tab you opened, where the browser supports it.
- A thin bar runs along the top while a page loads. A button that is working shows three pixels filling up.
- Menus and dialogs open in 120ms so you see where they came from.
- Nothing loops on its own. With `prefers-reduced-motion`, Rex is a still picture and everything else stops too.

## Words

Say what a button does ("Download 1.2.0", "Send for review"). Numbers are counted, never invented: a section with nothing in it isn't shown, or says what would fill it.
