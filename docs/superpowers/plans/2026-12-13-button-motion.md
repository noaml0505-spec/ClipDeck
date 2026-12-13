# Clarity, Depth, Squircles and Button Motion Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every control in ClipDeck gets a hover hint, a press motion and a result confirmation from the approved demo, on a clarity/depth/squircle foundation.

**Architecture:** Design tokens, the radius scale, elevation, the global focus ring, the base button behaviour and all `mv-*` keyframes live in `src/app.css`. A small result helper (`src/lib/feedback.ts`) plays result confirmations only when real outcomes arrive. Each component gets its own bespoke hover/press/result CSS, ported from the demo.

**Tech Stack:** Svelte 5, SvelteKit static, Tauri 2 (WebView2 / Chromium ≥139), vitest (node environment, no DOM library).

**Spec:** `docs/superpowers/specs/2026-12-13-button-motion-design.md`. Reference demo (authoritative for look and feel): `docs/superpowers/specs/2026-12-13-button-motion-demo.html`. It is large, so grep it for the section or class you need rather than reading it whole.

## Global Constraints

- The demo wins on look and feel; the spec's "Builder calls" 1–9 are binding.
- `--muted: #a0a6b6`. No `font-size` below `12px` anywhere in `src/`.
- Elevation tokens are copied verbatim from the demo `:root`: `--elev-1`…`--elev-4` and `--press-shadow`.
- **Squircles.**
  - Every rounded rectangle uses `corner-shape: squircle` and a radius token.
  - Capsules (`999px`) and circles (`50%`) stay as they are.
  - Nested shapes are concentric: inner radius = outer radius − the gap between them.
- **Radius scale.** Each token is ≈1.5× the old value it replaces:

  | Old values | Token |
  |---|---|
  | 1–3px | `--r-xs: 4px` |
  | 4–6px | `--r-sm: 9px` |
  | 7–9px | `--r-md: 12px` |
  | 10–12px | `--r-lg: 16px` |
  | 16px | `--r-xl: 24px` |
  | 20–22px | `--r-2xl: 32px` |

  Exception: `--radius-thumb` stays a name, but its value becomes `var(--r-lg)`.
- **Focus ring.** One global `:focus-visible` rule: `outline: 2px solid var(--amber); outline-offset: 2px`.
- **Hover deference.** Hover moves at most 3px and scales at most 1.04; glow only on primary buttons.
- **Durations.** Hover 200–500ms, press 120–250ms, result ≤900ms. Animate only transform and opacity, except the settings folder-row collapse and the play/pause `d` morph.
- **Reduced motion.** `prefers-reduced-motion: reduce` turns every motion into a fade, and results still appear.
- **Real outcomes only.** A result plays only after the real command resolves successfully, and never on failure.
  - No progress signal (update download, check for updates, delete, copy) → indeterminate busy state.
  - Export and edit fill from the real `edit-progress` ratio.
- **Actions never wait.** A successful dialog or panel stays at most 400ms for its result, then closes. Esc, Cancel and backdrop clicks close immediately. Re-pressing restarts the animation.
- **Large libraries.**
  - Day/Game restack animates only at ≤300 shown clips; above that it cross-fades.
  - Keep content-visibility day groups. No `animate:flip` above 300.
- **Ripple.** Keep it, except `data-no-ripple` on:
  - primary/progress-fill buttons (Update now, Export MP3, confirm-danger, Welcome Choose folder);
  - clip cards, game chips, menu items, switches, trim handles.
- No new dependencies. No Rust changes unless a command has no success/failure signal at all. Never release, bump the version or push.

## Review Focus

1. **A failed action must never show a success result.** Example: copy fails, or delete fails on a locked file. Expect the existing error UI with no check. Covered by Task 1's helper tests and each task's wiring.
2. **Thousands of clips: hover and selection must stay smooth.** Expect no per-card JS on hover, and that Ctrl+A on 3000 clips does not animate 3000 rings. Covered in Task 3.
3. **Keyboard-only use: Tab must reach every control, with the ring visible and not clipped.** This includes the player, settings, dialog, chips, menu and trim handles. Covered by Task 1's global rule and the per-task offset fixes.
4. **Windows "Animation effects" off: nothing moves, but results still appear.** Covered by Task 1's tests and the visual pass in Task 6.
5. **Rapid repeat presses must restart cleanly, with no stuck classes.** Examples: Next/Prev held down, star spam. Covered by Task 1's restart test.

---

### Task 1: Foundation — tokens, squircles, focus, base button, keyframes, result helper

**Files:**
- Modify: `src/app.css`, `src/lib/ripple.ts` (only if needed)
- Create: `src/lib/feedback.ts`, `src/lib/feedback.test.ts`, `src/lib/style.test.ts`

**Interfaces:**
- Produces, CSS: the tokens listed in Global Constraints, plus a `.sq` utility not needed — apply `corner-shape: squircle` through each rule that sets a token radius.
- Produces, CSS: a global base for every `button`.
  - hover: lift ≤2px;
  - `:active:not(:disabled)`: `scale: 0.96` plus `--press-shadow`;
  - release: spring back with `--ease-spring`.
- Produces, CSS: the global `:focus-visible` rule, and the demo's `mv-*` keyframes replacing the old ones in place. This includes the demo's added `mv-bounce-down`, `mv-cal-flip`, `mv-tilt`, `red-flash`, `fill`, `pop-in`, `row-in` and `burst`.
- Produces, TS (`src/lib/feedback.ts`):
  - `type ResultKind = 'check' | 'burst' | 'pill' | 'shake'`
  - `playResult(el: ResultTarget, kind: ResultKind, opts?: { text?: string; ms?: number }): void`. Restarts if already playing. Under reduced motion it adds a `result-<kind>` class with the fade variant. The class is removed after `ms`, default 900.
  - `busy(el: ResultTarget, on: boolean): void`. Toggles the `is-busy` indeterminate state.
  - `interface ResultTarget { classList: { add(...t: string[]): void; remove(...t: string[]): void; contains(t: string): boolean }; dataset: Record<string, string | undefined>; getBoundingClientRect?(): DOMRect }`
  - Svelte action `result(node, trigger: { kind: ResultKind; key: unknown } | null)`. It plays whenever `key` changes to a new non-null value.
  - The timer dependency is injectable for tests: `setClock(c: { setTimeout; clearTimeout })`.

- [ ] **Step 1: Write the failing tests**

  `src/lib/style.test.ts` reads every `src/**/*.svelte` file plus `src/app.css` with `fs` and checks:
  - `no font-size below 12px`: no match of `font-size:\s*(\d+(\.\d+)?)px` with a value < 12;
  - `radii use tokens`: every `border-radius:` value is one of `var(--r-…)`, `var(--radius-thumb)`, `999px`, `50%`, `inherit`, `0` or a `calc(var(--r-…) - …)`; `:root` token definitions are exempt;
  - `squircle wherever a token radius is set`: each CSS rule block that sets `border-radius: var(--r-` or `var(--radius-thumb)` also contains `corner-shape: squircle`;
  - `muted is #a0a6b6` and `elevation tokens exist`.

  `src/lib/feedback.test.ts` uses fake `ResultTarget` objects and a fake clock. It checks:
  - `adds result class and removes it after ms`;
  - `replay restarts: one class, one pending timer`;
  - `busy toggles is-busy`;
  - `reduced motion uses the fade variant` (stub `matchMedia`);
  - `action plays only when key changes to a new non-null value`.

- [ ] **Step 2: Run** `npm test`. **Expected:** the new tests FAIL, because the module is missing and the style rules are violated.

- [ ] **Step 3: Implement the foundation in `app.css` and write `feedback.ts`.**
  - The existing components' radii must be migrated to tokens so that `style.test` passes. Do the mechanical migration across all files in this task: radius tokens + `corner-shape`, font-size ≥12px.
  - Concentric nesting comes later: tasks 2–5 adjust it per component.

- [ ] **Step 4: Run** `npm test`, `npm run check` and `npm run build`. **Expected:** all pass, with 0 errors.

- [ ] **Step 5: Commit** with the message `feat: squircle radius scale, depth tokens, focus ring and result helper`.

### Task 2: Top bar, game chips, update banner, welcome (demo sections A, B, I)

**Files:** Modify `src/routes/+page.svelte`, `src/lib/components/GameChips.svelte`, `src/lib/components/Welcome.svelte`.

**Interfaces:**
- Consumes: Task 1's tokens and keyframes, plus `playResult`, `busy` and `result` from `$lib/feedback`.

- [ ] **Step 1:** Port demo sections A, B and I. Use the same hover, press and result behaviour per control as the demo captions:
  - search clear ✕;
  - All/★ Favorites with the liquid thumb and star fill + burst;
  - Day/Game with calendar flip and controller tilt; the restack follows the ≤300 rule;
  - Settings cog;
  - Later;
  - Update now: busy while installing; there is no progress event;
  - chips: lift and glow, with the amber highlight flowing to the picked chip;
  - More ▾: chevron bounce and flip, menu drops with a spring, at `--elev-3`;
  - Welcome Choose folder: result check after the folder is really added.

  The top bar floats as glass at `--elev-2`. Make inner/outer radii concentric for the segmented thumb and the chips row.
- [ ] **Step 2:** Run `npm test`, `npm run check` and `npm run build`. **Expected:** all pass.
- [ ] **Step 3: Commit** with the message `feat: top bar, chips and welcome motion`.

### Task 3: Clip card, selection, context menu (demo sections C, D)

**Files:** Modify `src/lib/components/ClipCard.svelte`, `src/lib/components/Library.svelte`, `src/lib/components/ContextMenu.svelte` and `src/routes/+page.svelte` (card → player open).

- [ ] **Step 1:** Port demo sections C and D.

  **Card**
  - Hover: lift, `--elev-1`→deeper shadow, thumb zoom 1.03, CSS only.
  - Press: dip to 0.97, then the player opens with a zoom from the card rect. FLIP: one `getBoundingClientRect` on click, passed to the player's intro transition.
  - Star: twirl on hover, fill + burst on press. The burst plays only after `toggleFavorite` resolves.
  - Ctrl/Shift selection: the ring draws in and the check pops in the corner. Animate only cards whose selected state changed. A select-all of more than 300 cards appears without animation.

  **Context menu**
  - One shared highlight slides between items.
  - Game ▸ nudges and the submenu slides out.
  - ✓ draws in.
  - New game…: plus rotates 90°.
  - Delete…: shake and red flash.
  - Shadow: `--elev-3`.

  Nesting is concentric: thumb inside the card, highlight inside the menu.
- [ ] **Step 2:** Add a test in `src/lib/selection.test.ts`, or a new pure helper with a test, named `changedPaths(prev: Set<string>, next: Set<string>): string[]`, returning the paths whose state changed. Run it first and expect FAIL, then implement it and expect PASS.
- [ ] **Step 3:** Run `npm test`, `npm run check` and `npm run build`. **Expected:** all pass.
- [ ] **Step 4: Commit** with the message `feat: card, selection and context menu motion`.

### Task 4: Player and edit panel (demo sections E, F)

**Files:** Modify `src/lib/components/PlayerOverlay.svelte`, `src/lib/components/EditPanel.svelte` and `src/lib/components/Slice.svelte` if it is touched.

- [ ] **Step 1:** Port demo sections E and F.

  **Player**
  - Title: underline + pencil, becomes an input.
  - Favorite.
  - Copy: a ghost icon flies up, then a "Copied" pill appears only after `copyClip` resolves.
  - Trim: scissors close, then the strip unfolds.
  - Export audio: sound bars, then the panel opens.
  - Delete: the lid opens.
  - Close: the player shrinks toward the card rect if known, otherwise a fade.
  - Prev/Next: the frame slides in that direction, restarting on repeat.
  - Play/Pause: `d` morph.
  - Mute: the waves change.
  - Export MP3: fills from the `edit-progress` ratio, then a check on success.

  **Edit panel**
  - Chop, retreat, nudge and sheen buttons.
  - Handles grow on hover, glow while dragging, and the kept range brightens.

  The player panel shadow is `--elev-4`, and the focus ring is visible on every tool.
- [ ] **Step 2:** Run `npm test`, `npm run check` and `npm run build`. **Expected:** all pass.
- [ ] **Step 3: Commit** with the message `feat: player and edit motion`.

### Task 5: Settings, dialog, switch (demo sections G, H)

**Files:** Modify `src/lib/components/SettingsPanel.svelte`, `src/lib/components/Dialog.svelte` and `src/lib/components/Switch.svelte`.

- [ ] **Step 1:** Port demo sections G and H.

  **Settings**
  - Remove folder: shake, then the row collapses (the one allowed height animation).
  - Add folder…: jelly, plus rotates, then the row slides in after the folder is added.
  - Check for updates: rubber, arrows spin while busy, then an "Up to date" check only when the check reports no update.
  - Switches: liquid knob stretch plus the existing burst.
  - The sheet is at `--elev-4`.

  **Dialog**
  - The backdrop dims and the dialog rises at `--elev-4`.
  - Cancel: retreat, closing immediately.
  - Danger confirm: shake + red glow, fill while busy, then a check on success. It stays ≤400ms, then closes.
  - Esc closes immediately.
- [ ] **Step 2:** Run `npm test`, `npm run check` and `npm run build`. **Expected:** all pass.
- [ ] **Step 3: Commit** with the message `feat: settings and dialog motion`.

### Task 6: Final verification (no release)

- [ ] Run `npm test`, `npm run check` (0 errors), `npm run build` and `cargo test --manifest-path src-tauri/Cargo.toml`. **Expected:** all pass.
- [ ] Controller visual pass in `npm run tauri dev`:
  - every section A–I against the demo;
  - Tab through every screen;
  - Windows reduced motion (Settings → Accessibility → Visual effects → Animation effects off): ask the owner before toggling it, or emulate it with the browser pane.
- [ ] Privacy scan of the diff. Do NOT release, bump the version or push.
