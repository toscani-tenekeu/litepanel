# litePanel design system

Version 0.1. The rules and parts of the litePanel interface. The whole system is one file, `web/src/style.css`. Components are SolidJS (`.tsx`) and carry no styles of their own: every style lives there.

The look follows Rekko: neutral grey surfaces with no borders on panels, one red accent, ink-on-paper primary buttons, Archivo and Martian Mono, and quiet fade-ins, in a light and a dark theme. The dark theme is Rekko's own palette.

## Principles

1. **Flat.** Layers are told apart by a fill (`--bg`, `--layer`, `--layer-2`), not by borders. No drop shadows, no glow, no gradients, no blur.
2. **Thin borders.** A floating layer (menu, modal, palette, toast) gets a 1px `--border`. Never a shadow.
3. **Still on hover.** A hover changes a fill or a colour. It never scales, lifts or moves an element.
4. **Status is a dot and text.** A coloured dot, then the word. Never a bright pill and never colour alone.
5. **No emoji.** Icons are the outline set in `components/Icon.tsx`.
6. **Quiet motion.** The only animation is a fade (`--slow`), a short colour transition (`--fast`) and the sliding tab thumb. `prefers-reduced-motion` turns everything off.
7. **Light and dark are equal.** Write colours with tokens only, so both themes work without extra rules.
8. **Small.** The first load stays under 80 KB gzipped. Prefer a class in `style.css` over new code.

## Tokens

All tokens are custom properties on `:root`. Use a token, never the value.

### Colour

| Token | Light | Dark | Use |
|---|---|---|---|
| `--bg` | #f6f6f7 | #161618 | page, sidebar |
| `--layer` | #ffffff | #1f1f22 | cards, panels, menus |
| `--layer-2` | #f1f1f3 | #27272b | fields, table headers and code inside a panel |
| `--layer-hover` | #ececef | #2b2b30 | hover fill |
| `--accent` | #ececef | #27272b | buttons inside a panel, skeleton, meter track |
| `--border` | #e4e4e8 | #2e2e33 | hairline between rows, floating layers |
| `--border-strong` | #d4d4da | #3a3a40 | field border on hover |
| `--text` | #161618 | #ededee | body text |
| `--muted` | #5c5c64 | #a1a1a8 | secondary text, ghost buttons |
| `--helper` | #6b6b73 | #8a8a92 | hints under fields |
| `--link` | #161618 | #ededee | links (underlined) |
| `--focus` | #3b6fe0 | #7aa7ff | focus ring, focused field |
| `--brand`, `--brand-hover`, `--brand-active`, `--on-brand` | ink #161618 on white | #ededee on #161618 | primary actions. An account's branding replaces them. |
| `--red` | #ff4438 | #ff4438 | the one accent |
| `--mark` | `--red` | `--red` | the mark beside the current page in the menu; an account's colour replaces it |
| `--logo-p` | #0f62fe | #4589ff | the logo's P, which keeps litePanel's blue |
| `--ok` | #1f9d4c | #5ad17a | running, active, done |
| `--warn` / `--warn-fill` | #9a6100 / #f2b14b | #f2b14b | `--warn` for text, `--warn-fill` for dots, bars and borders |
| `--bad` / `--bad-hover` | #e5352a / #c92a20 | #ff4438 / #ff5a4f | errors, danger, failed |
| `--info` | #3b6fe0 | #7aa7ff | info notes |
| `--neutral` | #a1a1a8 | #6b6b73 | off, unknown, idle |
| `--tag-gray`, `--tag-blue` (+ `-fg`) | | | the grey and the accent tag pills |
| `--inverse`, `--inverse-layer`, `--inverse-text`, `--inverse-bad` | | | surfaces in the opposite theme: the "signed in as" bar and toasts |
| `--overlay`, `--overlay-soft` | | | scrims behind a modal and behind the search palette |
| `--white` | #ffffff | #ffffff | things that must stay white: QR code, logo tile |

Always-fixed colours that are not tokens, on purpose: the palette of the branding preview (`.bd-mock`), the media viewer lightbox, product logos and file-type icons, the terminal and code-editor syntax palettes.

The dark theme is defined twice in `style.css` (the system choice in a media query, and `data-theme='dark'`). Change both together.

### Type

Archivo (`--ui`, variable weight) for text, Martian Mono (`--mono`) for code (`.mono`, `code`, `pre`, the terminal and the editor). Both are in `web/fonts` (OFL). The root is 14px (15px on phones), so sizes are in `rem`.

| Token | Size | Use |
|---|---|---|
| `--fs-2xs` | 0.6875rem | group labels in the palette |
| `--fs-xs` | 0.75rem | `.small`, field labels, tags, rail titles |
| `--fs-sm` | 0.8125rem | dense text, small buttons, code |
| `--fs-base` | 0.875rem | body, buttons, table cells, menus |
| `--fs-md` | 1rem | brand names, emphasised values |
| `--fs-lg` | 1.125rem | login wordmark |
| `--fs-xl` | 1.25rem | `h2` |
| `--fs-2xl` | 1.5rem | strip figures, `h1` on phones |
| `--fs-3xl` | 1.75rem | `h1` |
| `--fs-4xl` | 2rem | key figures, domain title |
| `--fs-5xl` | 2.625rem | sign-in headline |

Weights: 400 for text, 500 for labels and nav, 600 for headings, buttons, emphasis and the active item, 700 only for counts and avatars.

### Radius

| Token | Value | Use |
|---|---|---|
| `--r-xs` | 4px | checkbox, skeleton line |
| `--r-sm` | 6px | `kbd`, small icon tiles, breadcrumbs |
| `--r-md` | 7px | menu rows, file-side rows, thumbnails |
| `--r` | 8px | buttons, fields, table headers, menus, rows |
| `--r-lg` | 10px | cards, modals, tiles, palette |
| `--r-full` | 999px | pills, circles, meters |

Notices and toasts are square on the bar side: `0 var(--r-lg) var(--r-lg) 0`.

### Spacing

| Token | Value |
|---|---|
| `--sp-1` | 4px |
| `--sp-2` | 8px |
| `--sp-3` | 12px |
| `--sp-4` | 16px |
| `--sp-5` | 22px |
| `--sp-6` | 30px |

Use these for `gap`, `padding` and `margin`. A few older rules still hold off-scale values (10px, 14px, 0.625rem); do not copy them into new work.

### Motion

| Token | Value | Use |
|---|---|---|
| `--fast` | 110ms | hover colour changes |
| `--slow` | 180ms | page fade-in, panels, width of the sidebar |
| `--ease` | cubic-bezier(0.2, 0, 0.38, 0.9) | all transitions |
| `--ease-out` | cubic-bezier(0, 0, 0.3, 1) | things that appear |

There is a single keyframe set to reuse: `fade`. Page blocks fade in one after another with 45ms steps.

### Layout

`--head` (3rem header), `--banner` (height of the "signed in as" bar, 0 when absent), `--side-w` (15rem sidebar), `--rail-w` (3rem collapsed sidebar). Layering, low to high: page 0, sticky note 20, scrim 25, sidebar 30, header 40, banner 45, overlay 50, menu 60, toast 70, task panel and load bar 80, palette 200, context menu 290, viewer 300.

## Components

### Buttons

```html
<button class="btn">Default</button>
<button class="btn primary">Save</button>
<button class="btn outline">Outline</button>
<button class="btn danger">Delete</button>
<button class="btn danger solid">Delete now</button>
<button class="btn ghost sm">Logs</button>
<button class="btn ghost icon" aria-label="Close"><Icon name="x" /></button>
```

The default button is an outline in `--tertiary` that fills on hover. Use one `primary` per view. `sm` is 2rem high, the default 2.5rem. A button with a running action gets `is-busy` and shows a spinner in place of its icon (done by `api.ts`).

### Fields

```html
<label class="field"><span>Username</span><input v-model="name" /><small>Letters and digits.</small></label>
<div class="form cols">…</div>          <!-- grid of fields -->
<label class="check"><input type="checkbox" /> Enable</label>
```

A field is 2.5rem high with a 1px `--border-strong` border. Hover darkens the border, focus turns it `--brand` with a 1px 25% ring (a ring, not a glow). Fields inside a card or modal sit on `--layer-2`.

### Cards

```html
<div class="card"><h2>Title</h2>…</div>
<div class="card flush"><div class="card-head"><h2>Accounts</h2><button class="btn sm">New</button></div>
  <div class="table-wrap"><table>…</table></div></div>
<div class="grid g3"> <div class="card stat">…</div> </div>
```

A card is a `--layer` fill, `--r-lg`, no border. `flush` lets a table or toolbar span the card. `.grid` with `.g2`, `.g3`, `.g4`, `.gs` gives responsive columns. Consecutive blocks in `.content` get a 24px gap automatically.

### Tables

```html
<div class="table-wrap"><table>
  <thead><tr><th>Service</th><th>State</th><th></th></tr></thead>
  <tbody><tr><td><b class="mono">nginx</b><div class="muted small">web server</div></td>
    <td><span class="badge ok">active</span></td>
    <td class="actions"><button class="btn sm">Restart</button><button class="btn sm danger">Stop</button></td></tr></tbody>
</table></div>
```

The header is a rounded `--accent` bar. Rows are separated by a 1px line; the row under the pointer gets `--layer-hover` inside a card. A table with no `<thead>` is a plain key/value list. `td.actions` right-aligns buttons. `td.long` wraps long values.

### Badges and status dots

```html
<span class="badge ok">Active</span>    <span class="badge warn">Pending</span>
<span class="badge bad">Failed</span>   <span class="badge off">Disabled</span>
<span class="badge">true</span>         <span class="badge brand">0.5.0</span>
<span class="dot ok"></span> running    <span class="dh-dot warn inline"></span> Not secure yet
```

`ok`, `warn`, `bad` and `off` badges are a 7px dot plus plain text. The grey and `brand` badges are pills for labels and versions, not for status. `.dot` (8px) is for lists, `.dh-dot` (10px, or `.inline` 8px) for domain pages. Do not write a status as a coloured pill.

### Notes and toasts

```html
<div class="note">Info.</div> <div class="note warn">Careful.</div>
<div class="note bad">Error.</div> <div class="note ok">Done.</div>
<div class="toasts"><div class="toast">Saved</div><div class="toast error">Failed</div></div>
```

A note has a 3px coloured bar on the left and a tint of the same colour. Toasts are dark in both themes, bottom right; call `toast(text, 'error')` from `api.ts`.

### Tabs

```html
<div v-thumb class="tabs"><button class="on">Running</button><button>Failed</button><button>All</button></div>
```

A pill with a thumb that slides under the chosen option (the `v-thumb` directive sets `--thumb-x` and `--thumb-w`). `.seg` is a small icon-only segmented control; `.chip` is a toggle filter.

### Level switch

A segmented control in the header (Admin | User, or Reseller | User) that moves between the manager level and the user's personal account. It is always visible, never hidden in a menu. The active level is highlighted with a 1px border; the other level has none. Labels are plain text, no icons.

### Menus

```html
<div class="menu-wrap"><button class="avatar">AD</button>
  <div class="menu"><div class="who"><b>admin</b><div class="muted small">host1</div></div>
    <a href="/account"><Icon name="user" />My account</a>
    <button>Sign out</button></div></div>
```

A menu is a `--layer` panel with a 1px border, `--r`, compact 7px rows and muted icons. The last button is the destructive one, set apart by a rule and `--bad`. `.ctx-menu` is the same for right-click, with `kbd` hints and `.ctx-sep` dividers.

### Modals

```html
<div class="overlay"><div class="modal">
  <div class="modal-head"><h2>New account</h2><button class="btn ghost icon sm" aria-label="Close"><Icon name="x" /></button></div>
  <div class="modal-body">…</div>
  <div class="modal-foot"><button class="btn">Cancel</button><button class="btn primary">Create</button></div>
</div></div>
```

Use `components/Modal.tsx`. `wide` makes it 54rem. A modal fades in; it does not scale or slide.

### Info rail and tool tiles

The main views have an info rail on the left and the tools on the right.

```html
<div class="ov">
  <aside class="ov-rail"><section class="rail-sec"><h3>Live</h3>
    <div class="rail-row"><span>Version</span><span>0.5.0</span></div></section></aside>
  <div class="ov-stage">
    <div class="ov-strip"><div><b>3</b><span>Accounts</span></div></div>
    <div class="tg"><section><h2 class="tg-title">Accounts</h2>
      <div class="tg-grid"><a class="tg-tile" href="/accounts"><FeatureIcon …/><span class="tg-label">Accounts</span><span class="tg-status">3 accounts</span></a></div></section></div>
  </div>
</div>
```

The rail sticks under the header. `.tg-title` is an uppercase label with a rule; tiles are `--layer` with `--r-lg` and a fill change on hover.

### Search palette

`components/SearchPalette.tsx`, opened by the header field or Ctrl K: `.sp-scrim` > `.sp` (`.sp-input`, `.sp-list` of `.sp-group` and `.sp-item`, `.sp-foot`). The selected row (`.on`) is a 12% brand tint with a brand label. The input has no box of its own.

### Utilities

Small helpers that replace inline styles; they win over component rules.

`.row` (flex, centred, 8px gap) `.spread` (space-between) `.stack` (24px between children) `.grow` `.muted` `.small` `.mono` · `.m0` `.mt-0..4` `.mb-3` `.mb-4` · `.gap-1` `.gap-2` `.gap-4` `.nowrap` `.ai-start` `.ta-r` · `.pointer` `.c-inherit` `.c-warn` `.c-bad` `.flip` `.maxw-form` `.w-check` `.list-pad`.

Leave an inline `style` only for a value that comes from data (a meter width, a menu position) or a one-off width.

## Logo

The logo is "Window P": a pure typographic wordmark, "litePanel", in squared letters (square dot on the i, square-cornered strokes). The P is brand blue and its counter is a square window, a nod to a panel. That P on its own is the mark and the favicon. All shapes are paths; no font is needed. Sources are in `docs/brand/`.

| File | Use |
|---|---|
| `logo-light.svg` | wordmark on a light background (letters `#161616`, P `#0f62fe`) |
| `logo-dark.svg` | wordmark on a dark background (letters white, P `#4589ff`; the file has no background) |
| `mark.svg` | the blue P alone: favicon, rails, small spaces |
| `mark-white.svg` | a white P: for the brand-blue panel (sign-in, setup) |

In the app use `components/Logo.tsx` (`variant="full" | "mark"`, `size` = height in px, `tone="white"` on a coloured panel, `plain` for a white P). The letters follow `--text`; the P follows `--logo-p` (`#0f62fe`, `#4589ff` in dark mode; a custom brand colour replaces it). The favicon (`favicon.svg`, which switches to the lighter blue on dark tabs) and the 32px and 180px PNGs (transparent, and white for the touch icon) are in `web/public`. A custom brand logo or name replaces the logo (nothing else changes).

- Clear space: keep at least the width of the P's stem (a quarter of the mark's height) free on every side.
- Minimum size: the wordmark 20px high (about 94px wide), the mark 16px.
- Colours: letters `#161616` on light and `#ffffff` on dark; P `#0f62fe` on light and `#4589ff` on dark. All white on the brand-blue panel.

Do
- Use the wordmark where there is room, the P alone in a rail or a tab.
- Keep the letters and the P at the proportions in the files, and keep the window open (it must show the background).

Don't
- Don't add a gradient, shadow or glow, outline, or rotate or stretch it.
- Don't recolour it outside the combinations above, or put the blue P on a photo or a busy background.
- Don't put the P in a tile, and don't retype the name in another font.

## Do and don't

Do
- Use a token for every colour, radius, size, space and duration.
- Put a new rule once, in the right section of `style.css`, next to its family. Check there is no second rule for the selector.
- Test both themes, and at phone width (the breakpoints are 671px, 700px, 1055px).
- Give an icon-only button an `aria-label`.
- Write a status as dot plus word.

Don't
- Don't add `box-shadow` for depth, `linear-gradient`, `blur`, `scale()` or a `translate` on hover.
- Don't add a hex colour to a rule or a `.tsx` file (except product logos and the exceptions above).
- Don't use emoji, in text or as icons.
- Don't append an "override" block at the end of the file; edit the original rule.
- Don't add a scoped `<style>` block; the build refuses it.
- Don't use a bright pill for a state, or colour alone.
- Don't underline links or clickable items, on hover or anywhere else. Show they can be clicked with colour or the hover background.
- Don't invent a radius or font size; if none fits, extend the scale here first.
