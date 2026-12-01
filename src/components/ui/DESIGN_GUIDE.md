# Devvisor UI design guide

This is the contract for every surface in the popover. **Home (the inventory view) is the
visual reference**: flat, compact, hairline-separated, no decorative cards. The goal is that
a user moving between Home, Cleanup and Settings never has to relearn where things sit or
how a control behaves.

Read this before adding a view or a style. When in doubt, reuse a primitive from `./ui`
instead of writing a new class.

## 1. Foundations

All raw values live once in `src/styles.css`: shared structural tokens under `:root`,
and palette tokens under three named presets (macOS, Linux, Windows), each with a
light and a dark variant. `src/theme.ts` resolves the persisted choice plus the OS
hint into a `data-theme="<preset>-<mode>"` attribute on the root element. Nothing
outside the token blocks hard-codes a colour, radius or control height.

| Token group | Tokens | Meaning |
| --- | --- | --- |
| Surfaces | `--bg`, `--panel`, `--panel-2` | popover background, raised/chrome background, control and inset background |
| Text | `--text`, `--muted` | primary and secondary text |
| Lines | `--border` | hairline separators and control borders |
| Accent | `--accent` | selection, focus, primary action, active tab |
| Semantic | `--danger`, `--warning`, `--ok` | destructive, cautionary, healthy |
| Space | `--space-1` … `--space-5` | 4 / 6 / 8 / 12 / 16px, the only allowed gaps |
| Type | `--font-ui`, `--fs-xs` … `--fs-lg` | preset font stack; 10 / 11 / 12 / 14px, popover base 12px |
| Shape | `--radius-sm`, `--radius-control`, `--radius-panel`, `--radius-lg`, `--radius-menu` | small / control / frame / sheet / menu corners |
| Controls | `--control-h`, `--control-pad` | 30px single-line controls |
| Depth | `--focus-ring`, `--elevation-1`, `--elevation-2` | focus and overlays only |
| Theme | `--on-accent`, `--segmented-active-bg` | foreground on filled controls, pressed segment background |
| Brand / overlay | `--brand-*`, `--backdrop` | fixed brand-mark colours and the sheet veil, independent of preset |

Spacing is always a multiple of the scale; never a one-off pixel value in a view.

## 2. Components — one primitive per purpose

| Need | Use |
| --- | --- |
| A section of a view | `Panel` (flat: hairline above, no card) |
| A titled group in Home | `SectionHeader` (`title` only) above a `Panel` |
| A group of same-kind items | `List` + `ListRow` (hairline above every row but the first) |
| A flat label/value row with trailing controls | `SummaryRow` — the one `ui-row-main--static` layout for both cleanup views |
| A live estimate freshness readout | `PlanStatus` — `inline` status line (with optional scan bar) or `stacked` notes |
| An inventory row | `ListRow` with `.ui-row-main`, identity, chips/status, details below |
| The app footer | `Footer` — only the memory/storage readouts, aligned right |
| A label + control + hint | `Field`, `TextField`, `TextArea`, `Select`, `NumberField` (unit suffix) |
| A bounded number with a live explanation | `RangeField` — slider for the common range, number field for precision, `preview` for context |
| A time-of-day window that can cross midnight | `TimeRangeTimeline` — 24-hour track, draggable edges and spans, solid window plus a hatched after-midnight part; span labels spill into free space when a span is narrow |
| A proximity preview under a trigger | `StorageGauge` — free-space bar with the trigger point marked |
| A small bounded integer | `Stepper` (− / value / +) |
| A live state at the top of a status section | `StatusStrip` — `Badge` plus a one-line explanation |
| A setting | `Toggle` or `Checkbox` with a label and short hint |
| One named choice for coupled numbers | `PresetPicker` / `PresetGroup` — `SegmentedField` (label + `Segmented`) inside an optional titled group; the active choice is derived from the saved values |
| Grouped settings | `SettingGroup` (icon, title, hint, optional header `action` for a master switch) + `SettingRow` (icon, title, description, trailing control) |
| A setting row with a concrete control | `ToggleRow` (on/off description), `NumberRow` (`scale` for ms→s fields), `StepperRow`, `SegmentedNumberRow` (named presets + custom number) — wrappers over `SettingRow`, so pages compose rows instead of repeating the label/control shape |
| One policy with two modes | `CategoryMatrix` — one row per category with a Manual/Auto switch; "always" marks a fixed cell and "blocked" marks what unattended cleanup may never touch |
| A few short choices | `Segmented` (four or fewer); a long independent list uses `CheckChip` |
| An action | `Button` (`default`, `primary`, `danger`, `solid-danger`, `ghost`; sizes `sm`/`md`) or `IconButton` |
| A state or count | `Badge` (`neutral`, `info`, `success`, `warning`, `danger`) |
| A bold title with a longer explanation on hover | `hintText` on `SettingGroup`, `SettingRow`, `Field`, `HintField` or a `CategoryMatrix` row — the hover zone is the bold title text only, never its description, the whole row or its control. No icon or inline affordance; the short description stays visible. |
| A measurement | `ProgressBar` / `StackedBar` / `LineRow` (the `.ui-line` label/value pair, with optional `active` hover state) |
| A compact per-server trend | `Sparkline` — inline SVG poly-line over the last metric samples; `metric="cpu" \| "memory"`, returns nothing below two samples, labelled for screen readers |
| A history of events | `ActivityTimeline` + `TimelineRow` — day groups with relative times and a kind badge; `groupByDay` / `relativeTime` are pure helpers |
| A long filterable list | `SearchableList` — one search field plus filter/sort chips (`aria-pressed`), with a render prop for the rows |
| A cleanup category estimate | `ReclaimValue` — `count · reclaimable bytes`, optionally with locale grouping |
| A few items sharing one total | `StackedBar` — one thin line of proportional, labelled chunks; pair with legend rows whose swatches use `stackedShade` |
| Feedback | `.ui-note`, `.ui-note--warning`, `.ui-result`, `.ui-warning`, `.ui-toast` |
| Empty content | `Empty` |
| Row detail data | `.ui-details` with `.ui-field-list` / `.ui-field-row` |
| Captured command output | `Output` |
| Destructive confirmation | `ConfirmSheet` (modal), `ConfirmContent` inline, or `ConfirmShell` for the inline back-link frame; all use the same `.ui-confirm` / `.ui-sheet-*` styles |
| Right-click actions | `ContextMenu` (`.ui-menu-*`); UI-only entries (pin, edit) are passed as `extra` and rendered behind a separator, never as `ActionSpec`s |
| Command palette | `Palette` (`.ui-palette-*`) — fuzzy filter over navigation commands and cached item actions; destructive entries route through `ConfirmHost` |
| Export controls | `ExportMenu` (`.ui-export-menu`) — the same JSON/CSV/Markdown/copy actions in Disk health, Dev environment and Settings |
| Status help | `Legend` — built from `useHint` and `StatusDot`, never a second legend vocabulary |
| First-run cards | `Onboarding` — four short cards, writes `ux.onboarding_seen` on dismissal |

`ui-*` classes are the only component styling. The popover frame (`.ui-app`, `.ui-header`,
`.ui-nav`, `.ui-footer`, `.ui-scroll-*`, `.ui-icon*`, `.ui-stack-*`) lives in the same
stylesheet but is only used by the shell components, never by feature views.

## 3. Layout rules

- The popover is a single 440px column. Content padding is 12px on the sides, 8–16px
  vertically; the header and footer are 10–14px.
- The **wide surface** (`?surface=detached`) is the same React tree inside `DetachedLayout`:
  a 960×720 resizable window with an inventory column and a detail/activity column. It
  reuses every primitive and token above; `[data-surface="detached"]` only widens the
  control height, removes the popover border/radius and adds the two-column grid. Never
  introduce a second component language for it.
- Cleanup and Settings show **one section per screen** (the segmented switch chooses it).
  Their `Panel`s start directly with the first `SettingGroup` — the tab already
  names the section, so no heading or meta row with a status badge. Where a state
  matters (dry-run, live theme), put it on the control that causes it.
  Home is the exception: it is one scrollable column of `Panel`s, one per inventory
  group, each with its own `SectionHeader` title.
- Rows read left-to-right: icon, identity (title over subtitle), address chips, status,
  chevron. Expanded details sit below the row at the same width, never in a nested card.
- Labels sit on the left, values right-aligned with tabular figures. Settings use
  one row per control — no two-column field grids — so each label can carry a
  full description.
- Settings pages are composed as: `SettingGroup`s split by concern, then a save
  bar — no section header. The Cleanup page shares one page between both modes:
  scope and safety first, then a `CategoryMatrix` of what each mode may remove,
  then the mode-specific groups. One autosave write covers both backing blocks.
  `NumberField` shows units inside
  the input; `CheckChip` keeps long category lists compact. Bounded numbers use
  `RangeField`, and short time/count presets use `Segmented` with a number field only
  for custom values. Live state (armed/cooling down) belongs with the readouts in the
  matching Cleanup section, not in Settings: use `StatusStrip` there.
- A policy with several coupled numbers may offer named presets through `Segmented`:
  choosing one applies every value at once, while a "Custom" option reveals the
  individual controls in `SettingGroup`s. Derive the active preset from the saved
  values instead of adding a settings field, so hand-tuned configs need no migration.
  Presets own only the coupled numbers — switches like enable/notify and scope lists
  stay independent and visible.
- **The footer is read-only:** `Footer` shows only the memory/storage readouts,
  aligned right. Section actions (Clean up, Run now, …) live in the scrolling
  content of their view, inside a `.ui-actions` row. Settings save automatically
  after a short pause, so there are no Save/Reset actions. Row-level actions stay
  on their rows.
- Inline row actions use `.ui-actions--start`; confirmation flows stay inline.
- Detailed hints attach to the bold title text through `hintText` on `SettingGroup`, `SettingRow`, `Field`, `HintField` and `CategoryMatrix` rows. Hovering only that title opens a portaled, viewport-clamped panel after a short delay; keyboard focus on the surrounding control does the same. Nothing new is rendered inline, the description, the control and the rest of the row never trigger a hint, and the visible short description is never replaced. The title element shrink-wraps its text so the empty space beside it is outside the hit area. Because a panel can cover neighbouring rows, keep its text to a couple of sentences.
- Use one button size per row: `sm` inside a compact toolbar or list row, `md` for a
  section's primary action. Never mix them in the same control group.
- Destructive actions are always `danger` (outline) or `solid-danger` (filled, for the
  strongest case) and always lead to a confirmation. Status colours follow the token
  semantics; never use accent for a warning.
- Keep native semantics: real `<button>`, `<select>`, `<label>`, `<details>`, focus rings
  on every interactive element, and `aria-*` when the accessible name is not visible.
- Chrome text is never selectable: a browser-blue highlight across labels, rows and
  buttons makes the popover read as a web page. Only form fields (`.ui-input`,
  `.ui-textarea`), captured output (`.ui-output pre` / `code`) and row-detail values
  (`.ui-field-row dd`) opt in with `user-select: text`. The WebView context menu is
  suppressed outside those fields; row and stack right-clicks keep the custom menu.

## 4. Rules of engagement

1. Feature views import from `./ui`; no bespoke CSS in a view.
2. A new pattern is added as a primitive first, then used everywhere it applies.
3. Once a legacy class has no call sites, delete its CSS in the same change — no
   compatibility aliases, no dead rules, no duplicate implementations of one concept.
4. Tokens are the single source of truth; each theme (preset plus light/dark) is a
   token override, never a second set of component rules.
5. Every primitive keeps keyboard, form and screen-reader behaviour. Tests live beside
   the components and are run with `pnpm test` before a UI change lands.
6. The marketing site in `docs/` uses the same tokens, radius scale and component
   language. It may use larger type, but it must not invent a second palette or a
   second button/badge style.

## 5. Themes

- Three presets ship: `macos` (the sleek reference), `linux` (Ubuntu-warm light,
  Omarchy-inspired dark) and `windows` (Fluent-like). Each has a light and a dark
  variant.
- `data-theme` is written once at startup by `src/theme.ts`. Resolution order is
  the saved Appearance choice, then the OS reported by `get_ui_environment`, then
  the macOS preset. Light/dark follows `prefers-color-scheme` while the mode is
  `system`; the app also listens for OS theme changes while in that mode.
- Component rules never branch on a theme or on `prefers-color-scheme`. Adding a
  preset means two token blocks in `src/styles.css` (`[data-theme^="name"]` and
  `[data-theme="name-dark"]`) plus an option in Settings → Appearance.
- Tray icons are a separate, build-time asset set under `src-tauri/icons`; per-OS
  tray artwork belongs to the Tauri/bundle layer, not to CSS.

## 6. Accessibility contract

- Status dots map raw ids to human names via `StatusDot` (`exited` → "Exited",
  `unavailable` → "Unavailable"). Never expose a raw status id as the accessible name.
- Live regions use `role="status"`/`aria-live="polite"` for toasts and live log
  badges; refresh work sets `aria-busy` on `PlanStatus` and the content region.
- `ConfirmSheet` traps focus, starts on **Cancel**, handles Escape and restores the
  opener's focus. `ContextMenu` uses a roving tabindex and arrow-key navigation.
  The custom scrollbar is decorative; the focusable, labelled `.ui-content` region
  is the keyboard scroll surface.
- One `:focus-visible` ring is shared by every interactive primitive through
  `--focus-ring`. The whole app honours `prefers-reduced-motion`: state still
  changes, but nothing animates.
