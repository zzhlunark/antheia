# Design notes (v0.4)

[中文](DESIGN.md) · English

This document covers how Antheia looks and feels: design tokens, motion, and the style shared across the interface.

## Principles

**Beautiful like a flower.** Good looks come from proportion, space and the right color, not from decoration. Before adding something, ask whether it can be left out.

**Light.** The interface stays quiet and the text is the only star. Toolbar, sidebar and hints stay in the background and step forward only when needed. Motion is short and soft, stops when it is done, and never runs idle.

**Easy on the hands.** Respect habits people already have: common shortcuts keep their common meaning, and menus are where you expect them. Every action has at least two ways in; an icon button is a shortcut, never the only path.

**Steady.** No interaction should make the caret jump, the text shake or the selection disappear.

## Design language

### Color

The interface is a restrained grayscale; color appears only where it is needed.

- **Chrome and card.** The window chrome (title bar, sidebar, the margin around the card) uses `chrome`; the editing card that holds the text uses `bg`, one step lighter than the chrome. Light: chrome `#F0EFED`, card `#FFFFFF`, line `#E2E0DD`, text `#1F1E1D` / `#55524F` / `#6B6865`. Dark keeps the Apple neutral grays: chrome `#141416`, card `#1C1C1E`, line `#323235`, text `#E8E8EA` / `#ABABB0` / `#8C8C91`.
- **Brand color, crabapple red (海棠红).** Graphics use `brand` (light `#DB5A6B`, dark `#E8788A`); text on white uses `brand_text` (`#C24456`). Its only current use is the tinted block `brand_tint` behind the current file row in the sidebar (light `#FBE6E9`, dark `#352A2E`). Any new use must be added to this document first.
- **Highlight and selection.** Appearance settings offer gray (default), yellow, green, and blue for Markdown `==highlights==`. Each preset adapts to both light and dark themes. Changes take effect immediately and are saved locally. Text selections use a neutral gray.
- **Segmented controls and progress.** A segmented control's track is `segment_bg` and its selected block `segment_on` (the card's color family); the reading progress line is `progress`.
- **Contrast.** All text reaches at least 4.5:1 against its background, icons and UI boundaries at least 3:1 (WCAG AA). `text_faint` sits only on the card or the chrome, never on a segmented track. The theme test `design_tokens_meet_wcag_aa` checks the key token pairs.

### Layout

Everything sits on an 8px grid.

- **Editing card.** The text lives in an inset card: its top edge is the bottom of the title bar (44), its right and bottom edges are 8 from the window. With the sidebar shown its left edge is the sidebar width (232 by default) plus 8 on each side; with the sidebar hidden it is 8. The card has a radius of 10 and a one-physical-pixel `border`. Card content is inset by 4 so the custom-drawn text never covers the rounded corners.
- **Sidebar.** It sits directly on the chrome color with no background or border of its own; content starts at x = 16 and rows are 32 high. The current item is a full-width block with radius 8 (no underline, no side bar). At the top is the 大纲 · 文件夹 · 最近 (Outline · Folders · Recent) segmented control (track radius 8, selected block radius 6 in the card color), its top aligned with the card's toolbar (card top + 8). Each linked folder is a group: its name is small faint text with the collapse chevron on the right; subfolders and files are "icon + name" rows. A plain icon-and-text row 「打开文件夹」 (Open folder) sits at the bottom. The gap between the sidebar and the card can be dragged to resize; a double-click restores the default.

### Title bar and tabs

The title bar is 44 high; every element (sidebar toggle, tab labels, new tab, settings, window controls) is vertically centered on the same line (y ≈ 28).

- **Tabs.** Open documents are browser-style tabs in the title bar. The active tab has the card's color, radius 10 on its top corners and two 8px flared feet that join the card's top edge seamlessly; the first tab starts 18 inside the card's left edge so the card's corner stays intact (with the sidebar hidden it starts after the sidebar toggle, x ≥ 56). Other tabs are text only (`text_muted`) and show a soft block with radius 8 on hover.
- **State.** Unsaved changes show as a small dot in the tab, replaced by the close button on hover; the active and hovered tabs show the close button. "+" opens a new tab.
- **Overflow.** Tabs first shrink evenly down to about 96; past that they scroll horizontally and an "All tabs" list button appears.
- **Actions.** Click to switch, middle-click to close, drag to reorder; clicking the active tab's name opens the file menu (rename, move to…, save as…, show in file manager). Keyboard: Ctrl+Tab / Ctrl+Shift+Tab switch, Alt+1…8 jump to that tab and Alt+9 to the last one, Ctrl+N creates a document in a new tab, Ctrl+W closes (Cmd instead of Ctrl on macOS). The single-document shortcuts are unchanged: Ctrl+1…6 set the heading level, Ctrl+0 returns to body text, Ctrl+T inserts a table.
- **Right side.** The settings button (a sliders icon) and the window controls. The theme toggle and the shortcut list are not in the title bar; they live in settings and the command palette. Export lives in the share menu.

### Toolbar

The toolbar is inside the card, its top at card top + 8. Buttons are 32×32 flat icons with a soft radius-8 block on hover and no capsule backgrounds; groups are separated by 16 of space, never by divider lines.

- **Left.** Undo redo | bold italic strikethrough inline code highlight | the heading button showing the current level (for example "H2 ▾", a menu with H1–H6 and body text) | bulleted, numbered and task lists | link image | "+ 插入 ▾" (Insert: table, code block, math block, divider, quote). In a table they become inline formats and table operations; in code and math blocks only a short note remains.
- **Right.** Fixed in the same place in all four modes: the word-count button ("1,284 字 ▾", a popover with line and column, encoding, line endings, character count and more; in reading mode it shows "约 N 分钟", about N minutes), the share button, and the view-mode segmented control 编辑 · 源码 · 分栏 · 阅读 (Edit · Source · Split · Read; track radius 8, the selected item a card-colored block, never an underline). Each tab remembers its own mode. In a narrow window the mode labels collapse to icons with tooltips.
- **No status bar.** What the status bar used to show is in the word-count popover; the save state is the dot on the tab.

### Reading mode

The sidebar hides automatically (its toggle still works), the formatting tools hide, and the tabs, title bar and mode control stay exactly where they are. A 2px neutral progress line runs along the card's top edge, without ornament. The reading view shows no caret.

### Radii, shadows and motion

- **Radii.** Inputs and small buttons 6; toolbar buttons, sidebar rows and segmented tracks 8; menus, popovers and the card 10. Nested shapes are concentric: inner radius = outer radius − padding.
- **Shadows.** The program draws on the CPU: no blur and no large shadows. Popovers get a one-physical-pixel border and at most one small cached shadow.
- **Motion.** Only through `antheia_theme::motion`, only opacity and translation, nothing on the typing path, and it respects reduced motion.

### Accessibility

Hit targets are at least 28×28; the focus ring is clearly visible; common actions are reachable from the keyboard; every icon button has a tooltip ("action · shortcut"). Every action has at least two ways in.

## Design tokens

Tokens are defined in `antheia-theme`. Interface code refers to them and never writes literal values.

**Colors.** Every theme provides the same set of named colors: card, chrome and panels (`bg`, `chrome`, `surface`, `surface_alt`), segmented controls and progress (`segment_bg`, `segment_on`, `progress`), the brand color (`brand`, `brand_text`, `brand_tint`), three levels of text (`text`, `text_muted`, `text_faint`), the accent (`accent`, plus its text and soft variants), states (`success`, `warning`, `danger`, `info`), and the colors the document needs for headings, quotes, code, links, tables, callouts and so on. When the interface needs a new color, add a named token to the theme first, then use it.

**Spacing.** An 8px grid; document typesetting additionally uses 4, 14, 22 and 36.

**Corner radius.** See "Radii, shadows and motion" above.

**Sizes.** Toolbar buttons and sidebar rows are 32, the title bar 44; interface text is 13, secondary text 12.

**Fonts.** The program uses installed fonts and a fallback chain for missing characters. Appearance settings group font rows under “Interface”, “Body” and “Share cards”. Each row contains its label, a font dropdown and the available weight control. Interface has the interface font. Body has prose, English, code and math fonts. Cards has Chinese and English share-card fonts. The weight control adapts to the weights the font really has: three or fewer get segmented buttons; four or more get a slider with tick marks that only stops on those weights, labeled with name and value (for example “Semibold 600”); variable fonts (a wght axis) get a continuous slider in steps of 10 with ticks at the named instances, since both the interface preview (cpui reads glyphs along the wght axis) and share-card export (resvg maps font-weight to the wght axis) support continuous weights. A “Follow default” entry always comes first: in Appearance it returns to the font's own default weight, in share cards it follows settings. Layout and rendering use the same fonts and weights. The wordmark on the welcome page and in “About” is a prepared image.

**Share cards.** “Share” on the toolbar and the selection bar uses Lucide's share icon: with a selection it opens the share card directly; without one it pops a small menu with “Export as image…”, “Copy as image”, “Export HTML…” and “Export PDF…”. Chinese and English fonts each have a searchable dropdown. Their initial selections follow the card fonts in settings. Empty card settings inherit the matching body-language fonts and weights. Font choices made inside a card are restored the next time it opens. Choosing “Default” resumes following settings. Chinese and Latin characters use their respective fonts consistently for live previews, wrapping, source lines and PNG export. Narrow windows stack the preview above the controls, and wide windows place them side by side. Legacy Song and script choices and script-font settings migrate to the Chinese card font.

**Image export.** The dialog shares the share-card dialog's style: a preview of the first page (or the top of a long image) on the left, segmented controls for range, mode, page, width, theme and scale on the right, and a bottom line with the pixel size and image count beside “Copy as image” and “Save PNG”. The last choices are remembered.

**Dividers.** The default style is the neutral gray Diamond (a thin line fading at both ends with a small diamond in the middle); colored styles are never the default.

**Divider selection.** The preview, radio dot, name and padding of each appearance-setting style card select that divider when clicked. The selected border and radio dot use the accent color. By default only four common cards show, ornate first: Three stars, Diamond, Fade and Thin; when the current style is not among them it takes the fourth slot, so the selection is always visible. A centered row below reads “Show all 14”; expanded, the ornate styles come first and the simple ones last, the height grows and fades in with the `BASE` motion (instant with reduced motion), and the row becomes “Collapse”.

**Icons.** Lucide line icons, single color, following the text color. Every icon comes from the icon table in `shell/look.rs`.

## Themes

There are a light and a dark theme for now. Both use the same tokens with different values. More official themes will come later, and after that, custom themes.

Within a theme, body text must reach WCAG AA contrast against its background. The theme tests check this.

## Motion

Durations and curves are defined only in `antheia_theme::motion`:

| Token | Duration | Used for |
|---|---|---|
| `MICRO` | 90 ms | hover backgrounds, presses, short exits |
| `FAST` | 140 ms | overlays, menus and toasts entering; settings page changes; switch knobs; folders expanding; tabs switching, coming and going |
| `BASE` | 200 ms | sidebar opening and closing, outline and callout folding |
| `SLOW` | 260 ms | view switches, smooth scrolling |

The main curve is `ease_out_cubic`: quick to start, soft to stop. Overlays rise 4 pixels as they come in.

A few rules:

- **Most changes deserve motion.** Appearing, disappearing, expanding, collapsing, switching: whenever a position or state changes, give the eye a short transition.
- **Exits are faster than entrances.** An exit takes 2/3 of its entrance (`motion::exit`). Something closed is gone at once as far as logic goes; keyboard and focus never wait for the animation. What you see is only a quickly fading trace.
- **Lists arrive in order.** When a folder opens its chevron turns 90°, its children unfold under a clip and fade in 16 ms apart, never more than 120 ms in total; on collapse they fade out together.
- **Continue from where it is.** When an animation changes target halfway, it turns from its current position instead of jumping back to the start.
- **Move pixels, not layout.** Motion changes opacity and offset, never the geometry of the document, so it never reflows the text.
- **Stop when done.** After an animation ends, no more frames are requested.
- **The caret's position is never animated.** It is always drawn where it really is; after resting a moment it starts to breathe slowly, and any input makes it solid again.

### Reduce motion

With "Reduce motion" turned on in settings, every duration becomes zero: overlays appear at once, scrolling lands immediately, and the caret stops breathing. Responses must not get slower because of it; nobody should ever wait for an animation they can't see.

## Interface style

**List rows.** Lists in the sidebar, menus, command palette and settings follow one rule: a row paints only one background. The current item uses a soft block (`brand_tint` for the current file in the sidebar, neutral gray elsewhere), the keyboard selection one shade deeper than hover, and hover appears only on idle rows. All three share the same radius and inset and differ only in color.

**Settings pages.** Rows are separated by spacing, not divider lines. Rows come in groups; each group starts with a small faint group title, and groups are separated by larger spacing.

**Hairlines.** Lines that must stay (the outlines of the editing card and the active tab, the split divider, the outlines of the settings window, menus and popovers) are exactly one physical pixel and snapped to whole pixels, equally thin at every scale, drawn with `hline`, `vline` and `hair` in `shell/look.rs`. Selection only changes color and adds a soft background; it never thickens a border.

**Overlays.** Menus, the command palette, settings and dialogs are modal: the interface behind them ignores clicks, and `Esc` closes them.

**Context menus.** Each item is "icon, name, shortcut". Width follows the content and is not trimmed too far. Dangerous actions (delete) use the `danger` color and go in the last group.

**Toasts.** A small card at the bottom center with one line of text. It fades in while rising slightly, stays a little over two seconds, then fades out while sinking.

**Tooltips.** Only "action · shortcut", no long explanations. They fade in after the pointer rests on the same control for about 0.6 s, and moving restarts the wait. A click hides them until the pointer leaves and comes back. Within half a second after one closes, moving to a neighboring control shows its tooltip at once. They never appear while a menu or popup is open, while dragging, or within a second of typing.

**Shortcuts.** A key combination is drawn as a row of keycaps, one per key: rounded, a 1px border and a 2px lip slightly darker than the face, with a gap between keys and no "+". While recording, the row gets the accent tint and the keycaps become a pulsing "Press a shortcut…"; a conflict is named inline in `warning` color. Hovering a changed row shows a small "Restore default" button at its end.

**Code copy.** Hovering a laid-out code block (mermaid diagrams included) fades in a small copy button at its top-right, with the tip "复制代码"; it covers the language label and never shifts layout. It copies the code itself, without fences or the language line; a diagram copies its source. After a click the icon turns into a check for about 1.2 s, then fades back. No button while the caret is inside the block and its source shows.

**Empty states.** One short phrase, such as "No recent files".

**Tables.** Grid lines are exactly one device pixel, the outer frame has rounded corners, and the header row has a soft background and semi-bold text. Tables always show as tables while editing, never as pipes and separator rows.
