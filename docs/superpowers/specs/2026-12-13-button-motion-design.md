# v2.0.0 — Clarity, deference, depth and a motion for every button

**Reference (approved by the owner, 2026-12-13):** `docs/superpowers/specs/2026-12-13-button-motion-demo.html`.
Open it in a browser: every control is live. Where this document and the demo disagree, the demo's look and
feel wins; this document says how it lands in the app.

## Intent

ClipDeck should feel like a native, premium Apple-grade app before v2.0.0 ships. The owner asked for Apple's
three base principles applied across the whole app, and for every button to have its own animation that fits
its job. He first meant hover only, then chose the richer proposal: **three layers for every button — hover,
press, result**.

- **Clarity** — text readable at every size, precise icons, functions understood without explanation, no
  ornament that hides what matters.
- **Deference** — buttons, menus and frames never compete with the user's clips; Liquid Glass controls float as
  a translucent layer over the content, which stays centre stage.
- **Depth** — layers, shadows, translucency and realistic motion make the hierarchy and "where am I" obvious.

## Goals

1. Every `<button>` (and button-like control: switches, chips, menu items, trim handles, clip cards) in the app
   has: a quiet hover hint specific to its job, a press motion that describes the action, and a short result
   confirmation when the action completes. The per-control catalogue is in the demo (sections A–I, captions
   under each control say hover · press · result).
2. Clarity fixes: no text under 12px; `--muted` raised from `#8c92a3` to `#a0a6b6` (≥4.5:1 on glass); every
   focusable control shows a `:focus-visible` amber 2px ring with 2px offset — keyboard Tab works everywhere,
   including player, settings and dialogs, which today have none.
3. Depth tokens: `--elev-1` content (cards), `--elev-2` floating glass bars, `--elev-3` menus/popovers,
   `--elev-4` dialogs/sheets, `--press-shadow` for pressed controls (values in the demo `:root`). Press pushes
   a control "into" the glass (scale ≈0.96, shadow tightens) and it springs back on release.
4. Deference limits on hover: ≤3px movement, ≤1.04 scale for whole buttons, glow only on primary buttons.
   The demo re-defines the existing `mv-*` keyframes that moved too much — use the demo's versions.
5. Reduced motion: when Windows asks for less motion (`prefers-reduced-motion: reduce`) every motion becomes a
   simple fade; results still show (e.g. the check / "Copied" pill appears without movement).

6. **Squircle corners everywhere (owner request, 2026-12-13).** Every rounded rectangle — cards, thumbnails,
   menus, submenus, dialogs, sheets, panels, the player, toasts, square/rectangular buttons, inputs, badges —
   uses Apple-style continuous corners via CSS `corner-shape: squircle` (WebView2 on this machine is 158;
   supported since Chromium 139; older engines fall back to plain rounded corners automatically).
   - **Matching (התאמה):** replace today's 16 ad-hoc radius values with one radius scale of tokens in
     `app.css` (e.g. `--r-xs`, `--r-sm`, `--r-md`, `--r-lg`, `--r-xl`), each ≈1.5× the old value it replaces so
     a squircle reads as round as the old arc (the demo's toggle uses ×1.5). Nested shapes are concentric:
     inner radius = outer radius − the padding between them (e.g. thumbnail inside a card, segmented thumb
     inside its track, menu highlight inside the menu).
   - **Capsules and circles stay round** (pills with `999px`, round icon buttons with `50%`), as in Apple's own
     UI — Claude's call; the owner can override.
   - Focus rings, selection rings and press shadows follow the same shape (they use the element's own
     radius/corner-shape, or `outline` which follows `corner-shape`).
   - The demo has a "פינות Squircle" switch to compare on/off.

## Non-goals

- No change to features, layout structure, colours other than `--muted`, or copy (labels stay English).
- No sound effects. No new settings toggle for animations (the OS setting is the switch).
- The demo's replay helpers ("מלא שוב", "החזר באנר", auto-reopening player) are demo-only.

## Anti-goals (failure even if it "works")

- Motion that makes the app feel slower: a press motion must never delay the action itself. The action starts
  on click; the result layer plays when the real result arrives (e.g. delete finishes, copy succeeds).
- Jank with thousands of clips: card hover/press must stay transform/opacity only, no layout reads in loops,
  and the existing rules stay (content-visibility day groups, no `animate:flip` above 300 clips).
- Animations that lie: a success confirmation must only show on real success; failures keep today's error UI.
- Busy motion competing with the clips: hover hints are small; nothing loops while idle.

## Constraints

- Svelte 5 + Tauri 2 WebView2 (Chromium) — CSS `d` property morph for play/pause is fine.
- Build on what exists: tokens and `mv-*` keyframes in `src/app.css`, transitions in `src/lib/motion.ts`
  (`pop`, `fade`, `sheet`, `rise`, `reveal`, `shrink`, `flipDuration`, all reduced-motion aware), the delegated
  click ripple in `src/lib/ripple.ts` (keep it unless it fights a specific press motion).
- No new runtime dependencies.
- Durations: hover 200–500ms, press 120–250ms, result ≤900ms.
- Only transform/opacity animate, except one allowed layout animation: the settings folder row collapsing on
  Remove.

## Approaches considered

1. **Extend the existing system (chosen).** Tokens + keyframes in `app.css`; per-control hover/press CSS in each
   component (where today's hover motions already live); a small shared helper for the result layer (e.g. a
   Svelte action / function that plays a named result on an element: check morph, burst, pill), reduced-motion
   aware like `motion.ts`. Cheapest, consistent with the codebase, no dependency.
2. Animation library (e.g. Motion One / GSAP). More expressive springs, but a new dependency and a second motion
   language next to `motion.ts`. Rejected.
3. Everything in JS via the Web Animations API. Fine-grained control, but moves styling out of CSS and makes
   hover hints harder to keep cheap. Rejected.

## The catalogue (summary — the demo is authoritative)

- **A. Top bar:** search clear ✕; All/★ Favorites segmented (liquid thumb slide, star fill + spark);
  Day/Game segmented (calendar flip / controller tilt hover, liquid thumb, grid restack); Settings cog (quarter
  turn / full turn / sheet slides in at `--elev-4`); update banner Later (slides away) and Update now
  (progress fills in the button, check morph).
- **B. Game chips + More ▾:** chip lift + soft glow; amber highlight flows to the picked chip; More chevron
  bounce, flip, menu drops with spring.
- **C. Clip card:** lift + deeper shadow + thumb zoom 1.03; press dips 0.97 then zoom-expands into the player
  (shared-element feel); star twirl / fill + burst; Ctrl/Shift selection ring draws in + corner check pops;
  right-click opens the menu at the pointer.
- **D. Context menu:** one shared glass highlight slides between items; Game ▸ chevron nudge + submenu slides
  out; ✓ draws in; New game… plus rotates 90°; Delete… shake + red flash.
- **E. Player:** title underline + pencil hint → input; Favorite; Copy (ghost icon flies up → "Copied" pill);
  Trim (scissors close, edit strip unfolds); Export audio (sound bars → panel); Delete (trash lid opens);
  Close (player shrinks away); Prev/Next (frame slides in that direction); Play/Pause icon morph; Mute (waves
  collapse/expand); Export MP3 (fill progress → check).
- **F. Edit panel:** Keep this part (chop), Remove the part (retreat), Preview (nudge forward), Save copy /
  Replace (sheen); trim handles grow on hover, glow while dragging, kept range brightens.
- **G. Settings:** Remove folder (shake → row collapses); Add folder… (jelly → plus rotates → row slides in);
  Check for updates (rubber → arrows spin → "Up to date" check); switches (liquid knob stretch + existing
  burst).
- **H. Confirm dialog:** backdrop dims, dialog rises at `--elev-4`; Cancel (retreat → dialog drops away);
  danger confirm (shake + red glow → fill → check → close).
- **I. Welcome:** Choose folder… (float + glow → folder icon opens → check).

## Builder calls (decided by Claude, marked as such — owner may override)

1. **Real signals only.** A result layer plays only on a real outcome the app already gets (command resolves
   / event fires). Where the backend gives no progress (update download, check for updates, delete, copy),
   the press shows an honest *indeterminate* busy fill/spin, and the check/pill appears when the command
   resolves successfully. Export/edit use the existing `edit-progress` ratio for a real fill. No Rust changes
   unless a command today gives no success/failure at all. Failures keep today's error UI, no check.
2. **Coverage.** A generic base for every button (quiet hover lift, press-into-glass, focus ring) in
   `app.css`, plus the bespoke per-control motions from the catalogue. Any control not in the catalogue
   gets the base only.
3. **Existing motions.** The demo's re-defined `mv-*` keyframes replace the ones in `app.css` in place; the
   existing hover rules keep pointing at the same names. The ripple stays on all buttons except those whose
   press already fills them (primary buttons with progress fill, Update now, confirm-danger), clip cards,
   game chips, menu items, switches and trim handles (`data-no-ripple`).
4. **Hard effects.** The `d` path morph (play/pause) is allowed. Card → player expansion may read the card's
   rect once on click (FLIP: one measure, then transform/opacity only). The Day/Game restack animates only when
   ≤300 clips are shown; above that it is a cross-fade (same rule as today's `animate:flip`). The settings row
   collapse is the one allowed layout animation.
5. **Close after result.** The action always runs immediately. A dialog/panel whose action succeeded stays for
   its short result (≤400ms) and then closes; Esc / Cancel / clicking the backdrop close immediately with the
   normal exit transition.
6. **Re-fire.** Pressing a control again during its animation restarts the animation (no queue, no ignore);
   the action itself always runs. Multi-select ring animations play only on the cards whose state changed.
7. **Focus and size.** One global `:focus-visible` rule (amber 2px, offset 2px) for every focusable: buttons,
   cards, chips, menu items, trim handles, switches, inputs; components only adjust offset where clipped.
   The few rules under 12px are raised to 12px.
8. **Verification.** Unit tests for the result helper and reduced-motion behaviour; `npm test`, `check`,
   `build`; then a visual pass in the dev app (normal + Windows reduced motion) by the controller.
9. **No release.** Code lands on `clean-main` only; no version bump, no push (v2.0.0 is on hold).

## Left to the builder

- How to split the result helper's API, and which results are driven by real events (they must be — see
  Anti-goals).
- Exact per-component CSS organisation, as long as tokens/keyframes stay central in `app.css`.
- Test approach: unit-test the result helper and reduced-motion behaviour; verify visually in the dev app.
