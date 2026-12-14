<script lang="ts">
  import '../app.css';
  import { onMount, untrack } from 'svelte';
  import {
    checkUpdate, copyClip, deleteClips, getSettings, installUpdate, toolsProblem, listClips, onLibraryChanged, onLibraryProgress, onThumbReady, renameClip, setFavorite, setGame,
    cancelHydrate, clipInUse, clipReleased, hydrate, onHydrateProgress,
    type ClipInfo, type DeleteFailure, type Settings,
  } from '$lib/api';
  import { filterClips } from '$lib/filter';
  import { patchClip, ratio } from '$lib/downloads';
  import { commonGame, groupByGame, NOT_A_GAME, normalizeGame } from '$lib/games';
  import { range, toggle } from '$lib/selection';
  import { isScanning, LibraryView } from '$lib/progress';
  import { fade, pop, reveal, rise } from '$lib/motion';
  import { installRipples } from '$lib/ripple';
  import { result } from '$lib/feedback';
  import { cubicOut } from 'svelte/easing';
  import type { TransitionConfig } from 'svelte/transition';
  import ContextMenu, { type MenuItem } from '$lib/components/ContextMenu.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import GameChips from '$lib/components/GameChips.svelte';
  import Library from '$lib/components/Library.svelte';
  import Slice from '$lib/components/Slice.svelte';
  import PlayerOverlay from '$lib/components/PlayerOverlay.svelte';
  import SettingsPanel from '$lib/components/SettingsPanel.svelte';
  import Welcome from '$lib/components/Welcome.svelte';

  let clips = $state<ClipInfo[]>([]);
  let settings = $state<Settings>({ folders: [], favorites: [], keepRunningInBackground: false, startWithWindows: false });
  let loaded = $state(false);
  let query = $state('');
  let favoritesOnly = $state(false);
  let gameFilter = $state<string | null>(null);
  const GROUP_KEY = 'clipdeck.groupBy';
  type GroupBy = 'day' | 'month' | 'game';
  const GROUPS: GroupBy[] = ['day', 'month', 'game'];
  const storedGroup = localStorage.getItem(GROUP_KEY) as GroupBy | null;
  let groupBy = $state<GroupBy>(storedGroup && GROUPS.includes(storedGroup) ? storedGroup : 'day');
  function setGroupBy(g: GroupBy) {
    groupBy = g;
    localStorage.setItem(GROUP_KEY, g);
  }
  let openPath = $state<string | null>(null);
  // Where the player zooms out of: the clicked card's thumbnail, measured once on the click.
  let openFrom = $state.raw<DOMRect | null>(null);
  // Used once by the player's intro; never reused for a later, unrelated open.
  $effect(() => { if (openIndex < 0) openFrom = null; });
  let showSettings = $state(false);
  // The clips a right-click acts on: the clicked one, or the whole selection it belongs to.
  let menu = $state<{ clips: ClipInfo[]; x: number; y: number } | null>(null);
  let dialog = $state<{ kind: 'rename'; clip: ClipInfo } | { kind: 'delete' | 'game'; clips: ClipInfo[] } | null>(null);
  // Multi-selection (Ctrl/Shift+click): clip paths, plus the clip a Shift+click range starts from.
  let selected = $state<Set<string>>(new Set());
  let anchor: string | null = null;
  let toast = $state('');
  let problem = $state<string | null>(null);
  let favPops = $state(0);
  let update = $state<{ version: string } | null>(null);
  let dismissedUpdate = $state('');
  let installing = $state(false);
  // Ask GitHub at most every 30 minutes, even if the window is focused often.
  let lastCheck = 0;
  const refreshUpdate = () => {
    if (Date.now() - lastCheck < 30 * 60_000) return;
    lastCheck = Date.now();
    checkUpdate().then((u) => (update = u), () => {});
  };

  async function runUpdate() {
    installing = true;
    try {
      await installUpdate(); // the app quits here; the installer reopens it
    } catch (e) {
      installing = false;
      showToast(String(e));
    }
  }
  const reducedMotion = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
  const OUT = 'cubic-bezier(0.22, 1, 0.36, 1)';

  // Search ✕: the filter clears at once while a copy of the old text drifts out to the left.
  let searchInput = $state<HTMLInputElement>();
  function clearSearch() {
    const text = query;
    query = '';
    const input = searchInput;
    if (!input) return;
    input.focus();
    if (!text) return;
    const ghost = document.createElement('span');
    ghost.className = 'search-ghost';
    ghost.textContent = text;
    ghost.style.left = `${input.offsetLeft}px`;
    input.parentElement!.append(ghost);
    const drift = reducedMotion()
      ? ghost.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 180 })
      : ghost.animate([{ transform: 'none', opacity: 1 }, { transform: 'translateX(-40px)', opacity: 0 }], { duration: 240, easing: OUT });
    drift.finished.finally(() => ghost.remove()).catch(() => {});
  }

  // Segmented controls: the glass thumb slides like a liquid, stretching mid-way and settling with
  // a small overshoot. Its resting place comes from the `--i` position (0, 1, 2…).
  function liquid(seg: HTMLElement, pos: number) {
    let last = pos;
    return {
      update(next: number) {
        if (next === last) return;
        const prev = last;
        last = next;
        const thumb = seg.querySelector<HTMLElement>('.seg-thumb');
        if (!thumb) return;
        if (reducedMotion()) {
          thumb.animate([{ opacity: 0.3 }, { opacity: 1 }], { duration: 200 });
          return;
        }
        const w = thumb.offsetWidth;
        const from = prev * w, to = next * w, dir = Math.sign(to - from);
        thumb.animate([
          { transform: `translateX(${from}px) scale(1, 1)` },
          { transform: `translateX(${from + (to - from) * 0.5}px) scale(1.3, 0.86)`, offset: 0.42 },
          { transform: `translateX(${to + dir * 3}px) scale(0.97, 1.04)`, offset: 0.76 },
          { transform: `translateX(${to}px) scale(1, 1)` },
        ], { duration: 440, easing: OUT });
      },
    };
  }

  // Settings ⚙: a full turn on press; the panel opens at once.
  function openSettings(e: MouseEvent) {
    const btn = e.currentTarget as HTMLElement;
    const svg = btn.querySelector('svg');
    if (svg && !reducedMotion()) {
      const start = btn.matches(':hover') ? 90 : 0; // where the hover quarter-turn left it
      svg.animate([{ transform: `rotate(${start}deg)` }, { transform: `rotate(${start + 360}deg)` }], { duration: 520, easing: OUT });
    }
    showSettings = true;
  }

  /** The update banner slides up and fades (transform and opacity only); the content below
      moves up once when it is gone. Under reduced motion it is a plain fade. */
  function slideAway(_node: Element): TransitionConfig {
    const still = reducedMotion();
    return {
      duration: still ? 180 : 320,
      easing: cubicOut,
      css: (t, u) => still ? `opacity: ${t};` : `opacity: ${t}; transform: translateY(${-14 * u}px) scale(${0.98 + 0.02 * t});`,
    };
  }

  let overlay = $state<ReturnType<typeof PlayerOverlay>>();
  // A path we just created (rename/edit) that the next library update may not contain yet.
  let pendingPath: string | null = null;

  let favorites = $derived(new Set(settings.favorites.map((f) => f.toLowerCase())));
  // Chip counts cover the whole library and are worked out once per library change.
  let games = $derived(groupByGame(clips).map((g) => ({ key: g.key, label: g.label, count: g.items.length })));
  // The chosen chip, as currently spelled; null once its last clip is gone or retagged.
  let activeGame = $derived(gameFilter === null ? null : (games.find((g) => normalizeGame(g.label) === normalizeGame(gameFilter!))?.label ?? null));
  let visible = $derived(filterClips(clips, query, favoritesOnly, favorites, activeGame));
  // In Game grouping the grid (and the player) walk clips game by game.
  let ordered = $derived(groupBy === 'game' ? groupByGame(visible).flatMap((g) => g.items) : visible);
  // The player browses the filtered list, unless the open clip just fell out of it.
  let playList = $derived(openPath && !visible.some((c) => c.path === openPath) ? clips : ordered);
  let openIndex = $derived(openPath ? playList.findIndex((c) => c.path === openPath) : -1);
  const isFav = (c: ClipInfo) => favorites.has(c.path.toLowerCase());

  // Cloud clips downloading to play: path -> progress 0..1 (replaced, not mutated, so it updates).
  let downloads = $state(new Map<string, number>());
  function setDownload(path: string, value: number | null) {
    const next = new Map(downloads);
    if (value === null) next.delete(path);
    else next.set(path, value);
    downloads = next;
  }

  /** The clip ready to play: a cloud clip is downloaded first (null if that failed, was cancelled
   *  or is already running). */
  async function ensureLocal(c: ClipInfo): Promise<ClipInfo | null> {
    if (!c.cloud) return c;
    if (downloads.has(c.path)) return null;
    setDownload(c.path, 0);
    try {
      const local = await hydrate(c.path);
      clips = patchClip(clips, local);
      return local;
    } catch (e) {
      if (String(e) !== 'cancelled') showToast(`Couldn't download "${c.name}": ${e}`);
      return null;
    } finally {
      setDownload(c.path, null);
    }
  }

  // The clip the player shows is in use (never returned to the cloud while shown); a cloud clip
  // reached by Next/Previous downloads in place. Leaving it releases it and stops its download.
  $effect(() => {
    const path = openPath;
    if (!path) return;
    clipInUse(path).catch(() => {});
    untrack(() => {
      const c = clips.find((x) => x.path === path);
      if (c?.cloud) ensureLocal(c);
    });
    return () => {
      clipReleased(path).catch(() => {});
      if (untrack(() => downloads.has(path))) cancelHydrate(path).catch(() => {});
    };
  });

  function showToast(text: string) {
    toast = text;
    setTimeout(() => { if (toast === text) toast = ''; }, 2500);
  }

  // Drops lists from scans older than the one shown (scans overlap; replies can arrive late).
  const view = new LibraryView();

  async function reload() {
    clips = view.full(await listClips()) ?? clips;
    loaded = true;
  }

  onMount(() => {
    const unlisten = [
      onLibraryChanged((lib) => {
        const next = view.full(lib);
        if (!next) return;
        clips = next;
        if (pendingPath && next.some((c) => c.path === pendingPath)) pendingPath = null;
        if (openPath && openPath !== pendingPath && !next.some((c) => c.path === openPath)) openPath = null;
      }),
      // A long first scan fills the grid in steps; partials arriving after it settled are stale.
      onLibraryProgress((lib) => {
        const shown = view.partial(isScanning(), lib);
        if (!shown) return;
        clips = shown;
        loaded = true;
      }),
      onHydrateProgress(({ path, done, total }) => {
        if (downloads.has(path)) setDownload(path, ratio(done, total));
      }),
      onThumbReady(({ path, thumb }) => {
        const c = clips.find((x) => x.path === path);
        if (c) c.thumb = thumb;
      }),
    ];
    getSettings().then((s) => (settings = s));
    toolsProblem().then((p) => (problem = p));
    refreshUpdate();
    const removeRipples = installRipples();
    // A release built while ClipDeck is open shows up the next time the window is focused.
    window.addEventListener('focus', refreshUpdate);
    // Listen first: listing queues thumbnail jobs whose `thumb-ready` events must not be missed.
    Promise.all(unlisten).then(reload);
    return () => {
      window.removeEventListener('focus', refreshUpdate);
      removeRipples();
      unlisten.forEach((p) => p.then((f) => f()));
    };
  });

  /** True once the change was saved (the card's star bursts only then). */
  async function toggleFavorite(c: ClipInfo): Promise<boolean> {
    try {
      settings = await setFavorite(c.path, !isFav(c));
      return true;
    } catch (e) {
      showToast(`Couldn't update favorites: ${e}`);
      return false;
    }
  }

  async function copy(c: ClipInfo) {
    await copyClip(c.path);
  }

  async function confirmRename(c: ClipInfo, name: string) {
    const wasOpen = openPath === c.path;
    if (wasOpen) overlay?.release();
    try {
      const newPath = await renameClip(c.path, name);
      pendingPath = newPath;
      const live = clips.find((x) => x.path === c.path);
      if (live) { live.path = newPath; live.name = name; }
      if (wasOpen) openPath = newPath;
      settings = await getSettings();
    } catch (e) {
      if (wasOpen) overlay?.restore();
      throw e;
    }
  }

  /** Moves `cs` to the Recycle Bin in one call; the ones that failed stay in the dialog and the error is thrown.
   *  On success the dialog shows its check and closes itself. */
  async function confirmDelete(cs: ClipInfo[]) {
    const gone = new Set(cs.map((c) => c.path));
    const wasOpen = openPath !== null && gone.has(openPath);
    let next: string | null = null;
    if (wasOpen) {
      // The player moves on to the nearest clip that stays.
      const i = playList.findIndex((x) => x.path === openPath);
      next = (playList.slice(i + 1).find((x) => !gone.has(x.path)) ?? playList.slice(0, i).findLast((x) => !gone.has(x.path)))?.path ?? null;
      overlay?.release();
    }
    let failed: DeleteFailure[];
    try {
      failed = await deleteClips(cs.map((c) => c.path));
    } catch (e) {
      // Files may be gone but favorites/tags weren't saved; the rescan updates the list.
      settings = await getSettings().catch(() => settings);
      if (wasOpen) overlay?.restore();
      throw e;
    }
    const bad = new Set(failed.map((f) => f.path));
    const done = new Set(cs.map((c) => c.path).filter((p) => !bad.has(p)));
    if (done.size > 0) {
      clips = clips.filter((x) => !done.has(x.path));
      if (selected.size > 0) selected = new Set([...selected].filter((p) => !done.has(p)));
      settings = await getSettings();
    }
    if (wasOpen) {
      if (done.has(openPath!)) openPath = next;
      else overlay?.restore();
    }
    if (failed.length > 0) {
      if (cs.length === 1) throw failed[0].error;
      dialog = { kind: 'delete', clips: cs.filter((c) => bad.has(c.path)) };
      throw `Moved ${done.size} of ${cs.length} clips. ${failed[0].error}`;
    }
  }

  async function addFavorites(cs: ClipInfo[]) {
    try {
      for (const c of cs) if (!isFav(c)) settings = await setFavorite(c.path, true);
    } catch (e) {
      showToast(`Couldn't update favorites: ${e}`);
    }
  }

  async function tagGame(cs: ClipInfo[], game: string | null, clear = false) {
    try {
      await setGame(cs.map((c) => c.path), game, clear);
    } catch (e) {
      showToast(`Couldn't set the app: ${e}`);
    }
  }

  function clearSelection() {
    if (selected.size > 0) selected = new Set();
    anchor = null;
  }

  // Ctrl+click toggles a card, Shift+click selects from the last Ctrl/Shift-clicked card, a plain
  // click opens the player (and drops the selection).
  function clickCard(index: number, e: MouseEvent, from: () => DOMRect) {
    const path = ordered[index].path;
    if (e.ctrlKey || e.metaKey) {
      selected = toggle(selected, path);
      anchor = path;
    } else if (e.shiftKey) {
      anchor ??= path;
      selected = range(ordered.map((c) => c.path), anchor, path);
    } else {
      clearSelection();
      const c = ordered[index];
      if (c.cloud) {
        // The card shows the download; the player opens from it once the clip is here.
        ensureLocal(c).then((local) => {
          if (!local || openPath) return;
          openFrom = from();
          openPath = local.path;
        });
        return;
      }
      openFrom = from();
      openPath = path;
    }
  }

  // Right-click on a card of a multi-selection acts on all selected clips that are shown.
  function openMenu(clip: ClipInfo, e: MouseEvent) {
    const all = selected.size > 1 && selected.has(clip.path) ? ordered.filter((c) => selected.has(c.path)) : [clip];
    menu = { clips: all, x: e.clientX, y: e.clientY };
  }

  async function edited(path: string) {
    pendingPath = path;
    clips = view.full(await listClips()) ?? clips;
    openPath = path;
  }

  function gameMenu(cs: ClipInfo[]): MenuItem {
    // ✓ only when every target already has that tag.
    const shared = commonGame(cs);
    const sharedKey = shared?.game != null ? normalizeGame(shared.game) : null;
    return {
      label: 'App',
      children: [
        ...games.filter((g) => g.key.startsWith('game:')).map((g) => ({
          label: g.label,
          checked: sharedKey === normalizeGame(g.label),
          run: () => tagGame(cs, g.label),
        })),
        { label: NOT_A_GAME, checked: shared !== null && shared.game === null, run: () => tagGame(cs, null) },
        { label: 'New app…', icon: 'plus', run: () => (dialog = { kind: 'game', clips: cs }) },
        { label: 'Clear', run: () => tagGame(cs, null, true) },
      ],
    };
  }

  function menuItems(cs: ClipInfo[]): MenuItem[] {
    if (cs.length > 1) {
      return [
        gameMenu(cs),
        { label: 'Add to favorites', run: () => addFavorites(cs) },
        { label: `Delete… (${cs.length} clips)`, danger: true, run: () => (dialog = { kind: 'delete', clips: cs }) },
      ];
    }
    const c = cs[0];
    return [
      { label: 'Open', run: () => { openFrom = null; openPath = c.path; } },
      { label: 'Rename…', run: () => (dialog = { kind: 'rename', clip: c }) },
      gameMenu(cs),
      { label: isFav(c) ? 'Remove from favorites' : 'Add to favorites', run: () => toggleFavorite(c) },
      { label: 'Copy file', run: () => copy(c).then(() => showToast('Copied. Paste it into Discord with Ctrl+V.'), (e) => showToast(String(e))) },
      { label: 'Delete…', danger: true, run: () => (dialog = { kind: 'delete', clips: cs }) },
    ];
  }
</script>

<div class="app">
  <header>
    <h1>ClipDeck</h1>
    <label class="search">
      <Icon name="search" size={16} />
      <input placeholder="Search clips" bind:value={query} bind:this={searchInput} spellcheck="false"
        onkeydown={(e) => { if (e.key === 'Escape' && query) { e.stopPropagation(); clearSearch(); } }} />
      {#if query}
        <button class="clear" aria-label="Clear search" title="Clear search" onclick={clearSearch} transition:pop={{ y: 0, from: 0.2, spring: true }}><span class="x">✕</span></button>
      {/if}
    </label>
    <div class="seg amber" class:right={favoritesOnly} style:--i={favoritesOnly ? 1 : 0} role="radiogroup" aria-label="Show" use:liquid={favoritesOnly ? 1 : 0}>
      <span class="seg-thumb"></span>
      <button role="radio" aria-checked={!favoritesOnly} class="b-all" class:active={!favoritesOnly} onclick={() => (favoritesOnly = false)}><span class="lbl">All</span></button>
      <button role="radio" aria-checked={favoritesOnly} class="b-fav" class:active={favoritesOnly} title="Show favorites only"
        use:result={{ kind: 'burst', key: favPops }}
        onclick={() => { if (!favoritesOnly) favPops++; favoritesOnly = true; }}>
        <span class="fav-icon"><Icon name={favoritesOnly ? 'star-filled' : 'star'} size={15} /><span class="sparks" aria-hidden="true">{#each Array(8) as _, i}<i style:--a="{i * 45}deg"></i>{/each}</span></span>
        <span class="lbl">Favorites</span>
      </button>
    </div>
    <div class="seg" style:--n={3} style:--i={GROUPS.indexOf(groupBy)} role="radiogroup" aria-label="Group by" use:liquid={GROUPS.indexOf(groupBy)}>
      <span class="seg-thumb"></span>
      <button role="radio" aria-checked={groupBy === 'day'} class="b-day" class:active={groupBy === 'day'} title="Group by day" onclick={() => setGroupBy('day')}>
        <svg class="seg-ico" viewBox="0 0 24 24" width="15" height="15" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><rect x="4.5" y="5.5" width="15" height="14" rx="2" /><path d="M4.5 10h15M9 3.5v4M15 3.5v4" /></svg>
        <span class="lbl">Day</span>
      </button>
      <button role="radio" aria-checked={groupBy === 'month'} class="b-month" class:active={groupBy === 'month'} title="Group by month" onclick={() => setGroupBy('month')}>
        <svg class="seg-ico" viewBox="0 0 24 24" width="15" height="15" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><rect x="4.5" y="5.5" width="15" height="14" rx="2" /><path d="M4.5 10h15M9 3.5v4M15 3.5v4M8.5 13.5h.01M12 13.5h.01M15.5 13.5h.01M8.5 16.5h.01M12 16.5h.01M15.5 16.5h.01" /></svg>
        <span class="lbl">Month</span>
      </button>
      <button role="radio" aria-checked={groupBy === 'game'} class="b-game" class:active={groupBy === 'game'} title="Group by app" onclick={() => setGroupBy('game')}>
        <svg class="seg-ico" viewBox="0 0 24 24" width="15" height="15" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><rect x="3.5" y="5" width="17" height="14" rx="2.5" /><path d="M3.5 9h17M6.5 7h.01M9 7h.01" /></svg>
        <span class="lbl">App</span>
      </button>
    </div>
    {#if loaded}
      {#key `${visible.length}/${clips.length}`}
        <span class="count" in:rise={{ y: 6 }}><Slice text={visible.length === clips.length ? `${clips.length} clips` : `${visible.length} of ${clips.length}`} /></span>
      {/key}
    {/if}
    <span class="spacer"></span>
    <button class="icon cog" onclick={openSettings} aria-label="Settings" title="Settings">
      <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path d="M12 15.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zm7.4-2.5.1-1-.1-1 2-1.6-2-3.4-2.4 1a7 7 0 0 0-1.7-1L15 3.5h-4l-.4 2.5a7 7 0 0 0-1.7 1l-2.4-1-2 3.4 2 1.6-.1 1 .1 1-2 1.6 2 3.4 2.4-1a7 7 0 0 0 1.7 1l.4 2.5h4l.4-2.5a7 7 0 0 0 1.7-1l2.4 1 2-3.4z" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" /></svg>
    </button>
  </header>

  {#if update && update.version !== dismissedUpdate}
    <div class="update-wrap" in:reveal out:slideAway>
      <div class="update" role="status">
        <span class="update-dot"></span>
        <span>ClipDeck {update.version} is ready to install.</span>
        <span class="spacer"></span>
        {#if installing}<span class="muted" in:fade>ClipDeck will reopen in a moment.</span>{/if}
        {#if !installing}<button class="later" onclick={() => (dismissedUpdate = update!.version)}><span class="lbl">Later</span></button>{/if}
        <button class="primary b-update" class:is-busy={installing} aria-busy={installing} disabled={installing} data-no-ripple onclick={runUpdate}>
          <span class="fill" aria-hidden="true"></span>
          {#if installing}<span class="spinner" aria-hidden="true"></span>{:else}<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4.5v10M7.5 10.5 12 15l4.5-4.5M5 19.5h14" /></svg>{/if}
          <span class="lbl">{installing ? 'Updating…' : 'Update now'}</span>
        </button>
      </div>
    </div>
  {/if}
  {#if problem && settings.folders.length > 0}<div class="problem" role="alert" transition:reveal>{problem}</div>{/if}
  {#if loaded && settings.folders.length > 0 && clips.length > 0}
    <div class="games" transition:reveal>
      <GameChips {games} total={clips.length} active={activeGame} onselect={(g) => (gameFilter = g)} />
    </div>
  {/if}

  <main>
    {#if !loaded}
      <div class="skeleton" out:fade aria-label="Loading clips">
        {#each Array(8) as _, i}
          <div class="ghost" in:pop|global={{ delay: i * 40 }}><div class="ghost-thumb"></div><div class="ghost-line"></div></div>
        {/each}
      </div>
    {:else if settings.folders.length === 0}
      <Welcome {problem} onchosen={(f) => { settings.folders = f; reload(); }} />
    {:else if clips.length === 0}
      <p class="empty" in:fade>No clips in these folders yet. New clips show up here automatically.</p>
    {:else if visible.length === 0}
      <p class="empty" in:fade>{
        query ? `No clips match "${query}"${activeGame ? ` in ${activeGame}` : ''}.`
        : activeGame ? `No favorites in ${activeGame} yet.`
        : 'No favorites yet. Star a clip to find it here.'
      }</p>
    {:else}
      <Library
        clips={ordered}
        {groupBy}
        {favorites}
        {selected}
        {downloads}
        onopen={clickCard}
        oncontext={openMenu}
        onfavorite={toggleFavorite}
      />
    {/if}
  </main>
</div>

{#if openIndex >= 0}
  <PlayerOverlay
    bind:this={overlay}
    clips={playList}
    index={openIndex}
    download={openPath ? (downloads.get(openPath) ?? null) : null}
    favorite={openIndex >= 0 && isFav(playList[openIndex])}
    from={openFrom}
    onclose={() => { openPath = null; openFrom = null; }}
    onnavigate={(i) => (openPath = playList[i].path)}
    onfavorite={() => toggleFavorite(playList[openIndex])}
    oncopy={() => copy(playList[openIndex])}
    onrename={(name) => confirmRename(playList[openIndex], name)}
    ondelete={() => (dialog = { kind: 'delete', clips: [playList[openIndex]] })}
    onedited={edited}
  />
{/if}

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menuItems(menu.clips)} onclose={() => (menu = null)} />
{/if}

{#if dialog?.kind === 'rename'}
  {@const c = dialog.clip}
  <Dialog title="Rename clip" confirmLabel="Rename" initialValue={c.name}
    onconfirm={(name) => confirmRename(c, name)} onclose={() => (dialog = null)} />
{:else if dialog?.kind === 'delete'}
  {@const cs = dialog.clips}
  <Dialog title={cs.length === 1 ? `Move "${cs[0].name}" to the Recycle Bin?` : `Move ${cs.length} clips to the Recycle Bin?`}
    message={`You can restore ${cs.length === 1 ? 'it' : 'them'} from the Recycle Bin later.`}
    confirmLabel="Move to Recycle Bin" danger onconfirm={() => confirmDelete(cs)} onclose={() => (dialog = null)} />
{:else if dialog?.kind === 'game'}
  {@const cs = dialog.clips}
  <Dialog title="New app" message={cs.length === 1 ? `Tag "${cs[0].name}" with a new app.` : `Tag ${cs.length} clips with a new app.`}
    confirmLabel="Tag" initialValue="" validate={(v) => (v.trim() ? null : "Name can't be empty.")}
    onconfirm={async (name) => { await setGame(cs.map((c) => c.path), name); }} onclose={() => (dialog = null)} />
{/if}

<svelte:window onkeydown={(e) => {
  if (e.key !== 'Escape' || dialog || openPath || showSettings) return;
  // Esc stops card downloads (the player isn't open yet), then clears the selection.
  for (const path of downloads.keys()) cancelHydrate(path).catch(() => {});
  clearSelection();
}} />

{#if showSettings}
  <SettingsPanel
    folders={settings.folders}
    onchange={(f) => { settings.folders = f; reload(); }}
    onclose={() => (showSettings = false)}
    onupdate={(u) => { update = u; dismissedUpdate = ''; }}
  />
{/if}

{#if toast}{#key toast}<div class="toast" role="status" transition:rise={{ base: 'translateX(-50%)', y: 16 }}>{toast}</div>{/key}{/if}

<style>
  .app { height: 100vh; display: flex; flex-direction: column; }
  /* The top bar floats as glass above the content (elevation 2). */
  header {
    position: relative;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 12px 16px 0;
    padding: 12px 18px;
    border-radius: var(--r-xl);
    corner-shape: squircle;
    background: var(--glass-fill);
    backdrop-filter: var(--glass-blur);
    box-shadow: var(--glass-rim), var(--elev-2);
  }
  h1 { margin: 0 6px 0 0; font: 700 18px var(--font-display); letter-spacing: -0.01em; }
  .search {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    width: min(320px, 30vw);
    padding: 0 6px 0 10px;
    border-radius: 999px;
    background: var(--glass-fill);
    backdrop-filter: var(--glass-blur);
    color: var(--muted);
    box-shadow: var(--glass-rim);
    overflow: hidden;
    transition: box-shadow var(--dur) var(--ease-out), color var(--dur) var(--ease-out);
  }
  .search:focus-within { box-shadow: 0 0 0 2px var(--amber); color: var(--amber); }
  .search input { flex: 1; min-width: 0; padding: 7px 0; border: 0; background: none; color: var(--text); font: inherit; outline: none; user-select: text; }
  .search :global(.search-ghost) {
    position: absolute;
    top: 0;
    bottom: 0;
    display: flex;
    align-items: center;
    color: var(--text);
    white-space: pre;
    pointer-events: none;
  }
  .search :global(svg) { transition: transform var(--dur-slow) var(--ease-spring); }
  .search:focus-within :global(svg) { transform: scale(1.15) rotate(-12deg); }
  /* ✕: hover turns it a quarter; press shrinks it into the field (its exit); the text drifts out. */
  .clear {
    display: grid;
    place-items: center;
    flex: none;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--surface-2);
    color: var(--text);
    font-size: 12px;
    cursor: pointer;
  }
  .clear:hover { background: var(--line); }
  /* The search capsule clips its overflow (for the drifting text): keep the ring inside it. */
  .clear:focus-visible { outline-offset: 0; }
  .clear .x { display: inline-block; }
  .clear:hover .x { animation: mv-quarter 300ms var(--ease-out) forwards; }

  /* Segmented controls: a capsule with a capsule thumb (concentric by construction). */
  .seg {
    position: relative;
    display: grid;
    grid-template-columns: repeat(var(--n, 2), 1fr);
    padding: 3px;
    border-radius: 999px;
    background: var(--glass-fill);
    backdrop-filter: var(--glass-blur);
    box-shadow: var(--glass-rim);
  }
  .seg-thumb {
    position: absolute;
    top: 3px;
    bottom: 3px;
    left: 3px;
    width: calc((100% - 6px) / var(--n, 2));
    transform: translateX(calc(var(--i, 0) * 100%));
    border-radius: 999px;
    background: var(--surface-2);
    box-shadow: 0 0 0 1px var(--line), 0 2px 6px rgb(0 0 0 / 0.3);
    transition: background-color var(--dur) var(--ease-out), box-shadow var(--dur);
  }
  .seg.amber.right .seg-thumb { background: rgb(245 180 60 / 0.16); box-shadow: 0 0 0 1px rgb(245 180 60 / 0.45); }
  .seg button {
    position: relative;
    z-index: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 5px 13px;
    border: 0;
    border-radius: 999px;
    corner-shape: round;
    background: none;
    color: var(--muted);
    font-size: 13px;
    cursor: pointer;
  }
  .seg button:active:not(:disabled) { box-shadow: none; }
  .seg button:hover, .seg button.active { color: var(--text); }
  .seg.amber.right button.active { color: var(--amber); }
  .seg .lbl, .seg-ico, .fav-icon { display: inline-block; }
  /* All squashes; the star twirls; the calendar flips its page; the controller tilts. */
  .b-all:hover .lbl { animation: mv-squash 460ms var(--ease-out); }
  .b-fav:hover .fav-icon { animation: mv-twirl 560ms var(--ease-spring); }
  .b-day:hover .seg-ico, .b-month:hover .seg-ico { animation: mv-cal-flip 420ms var(--ease-out); transform-origin: 50% 20%; }
  .b-game:hover .seg-ico { animation: mv-tilt 520ms var(--ease-out); }
  /* Favorites result: the star fills, pops and throws a few sparks once the thumb has arrived. */
  .fav-icon { position: relative; line-height: 0; }
  .sparks { position: absolute; left: 50%; top: 50%; width: 0; height: 0; pointer-events: none; }
  .sparks i {
    position: absolute;
    left: -2.5px;
    top: -2.5px;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--amber);
    opacity: 0;
  }
  .b-fav:global(.result-burst) .fav-icon { animation: star-pop 360ms var(--ease-spring) 200ms backwards; }
  .b-fav:global(.result-burst) .sparks i { animation: spark 520ms var(--ease-out) 200ms; }
  .b-fav:global(.result-burst.result-fade) .fav-icon { animation: none; filter: drop-shadow(0 0 4px rgb(245 180 60 / 0.8)); }
  @keyframes star-pop { from { transform: scale(0.6); } 60% { transform: scale(1.2); } to { transform: scale(1); } }
  @keyframes spark {
    from { opacity: 1; transform: rotate(var(--a)) translateX(0) scale(1); }
    to { opacity: 0; transform: rotate(var(--a)) translateX(18px) scale(0.3); }
  }
  .skeleton { display: grid; grid-template-columns: repeat(auto-fill, minmax(max(260px, calc((100% - 3 * 18px) / 4)), 1fr)); gap: 22px 18px; padding-top: 38px; }
  .ghost-thumb, .ghost-line {
    border-radius: var(--r-lg);
    corner-shape: squircle;
    background: linear-gradient(100deg, var(--surface) 40%, var(--surface-2) 50%, var(--surface) 60%) 0 0 / 300% 100%;
    animation: shimmer 1.4s linear infinite;
  }
  .ghost-thumb { aspect-ratio: 16 / 9; }
  .ghost-line { height: 12px; width: 60%; margin-top: 10px; border-radius: var(--r-sm); corner-shape: squircle; }
  @keyframes shimmer { to { background-position: -150% 0; } }
  .count { display: inline-block; }
  .toast::after {
    content: '';
    position: absolute;
    left: 10px;
    right: 10px;
    bottom: 4px;
    height: 2px;
    border-radius: var(--r-xs);
    corner-shape: squircle;
    background: var(--amber);
    opacity: 0.7;
    transform-origin: left;
    animation: countdown 2.5s linear forwards;
  }
  @keyframes countdown { from { transform: scaleX(1); } to { transform: scaleX(0); } }
  .count { transition: color var(--dur) var(--ease-out); }
  .count { color: var(--muted); font-size: 13px; }
  .spacer { flex: 1; }
  /* Settings ⚙: a round glass button; hover turns the gear a quarter, press a full turn. */
  .cog {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    color: var(--muted);
    background: var(--glass-fill);
    backdrop-filter: var(--glass-blur);
    box-shadow: var(--glass-rim), 0 3px 10px rgb(0 0 0 / 0.28);
    cursor: pointer;
  }
  .cog:hover { color: var(--text); background-color: var(--surface-2); }
  .cog:active:not(:disabled) { box-shadow: var(--glass-rim), var(--press-shadow); }
  .cog:hover svg { animation: mv-quarter 400ms var(--ease-out) forwards; }

  /* Update banner: a floating amber card under the bar. */
  .update-wrap { padding: 10px 16px 0; }
  .update {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 14px 8px 18px;
    border-radius: var(--r-lg);
    corner-shape: squircle;
    background: rgb(245 180 60 / 0.1);
    box-shadow: inset 0 0 0 1px rgb(245 180 60 / 0.3), var(--elev-1);
  }
  .update .muted { color: var(--muted); font-size: 13px; }
  .later { border: 0; background: none; color: var(--muted); padding: 6px 12px; border-radius: 999px; font-size: 13px; cursor: pointer; }
  .later:hover { color: var(--text); background: var(--surface-2); }
  .later .lbl, .b-update .lbl { position: relative; display: inline-block; }
  .later:hover .lbl { animation: mv-nudge-r 420ms var(--ease-out); }
  /* Update now: floats with an amber glow on hover. There is no download progress, so while
     installing it shows an indeterminate sweep (the app then quits and the installer reopens it). */
  .primary.b-update {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin-top: 0;
    padding: 7px 15px;
    border-radius: 999px;
    corner-shape: round;
    font-size: 13px;
    box-shadow: 0 4px 14px rgb(245 180 60 / 0.25), inset 0 1px 0 rgb(255 255 255 / 0.45);
  }
  .b-update:active:not(:disabled) { box-shadow: 0 1px 3px rgb(0 0 0 / 0.4), inset 0 1px 0 rgb(255 255 255 / 0.3); }
  .b-update:hover:not(:disabled) { animation: mv-float 520ms var(--ease-out), mv-glow 900ms var(--ease-out); }
  .b-update:disabled { cursor: default; }
  .b-update .fill {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: linear-gradient(90deg, transparent, rgb(255 255 255 / 0.4), transparent);
    opacity: 0;
    transform: translateX(-100%);
    pointer-events: none;
  }
  .b-update.is-busy .fill { opacity: 1; animation: sweep 1.1s linear infinite; }
  @keyframes sweep { to { transform: translateX(100%); } }
  @media (prefers-reduced-motion: reduce) {
    .b-update.is-busy .fill { transform: none; opacity: 0.5; background: rgb(255 255 255 / 0.32); }
  }
  .update-dot { width: 8px; height: 8px; border-radius: 50%; background: var(--amber); animation: pulse 1.8s var(--ease-out) infinite; }
  @keyframes pulse { 0% { box-shadow: 0 0 0 0 rgb(245 180 60 / 0.6); } 100% { box-shadow: 0 0 0 8px rgb(245 180 60 / 0); } }
  .problem { padding: 10px 28px; background: rgb(229 83 75 / 0.14); border-bottom: 1px solid rgb(229 83 75 / 0.4); color: #ffb3a8; user-select: text; }
  /* z-index keeps the More ▾ dropdown above the scrolling grid. */
  .games { position: relative; z-index: 2; padding: 12px 28px 0; }
  main { flex: 1; overflow-y: auto; padding: 24px 28px 40px; }
  .empty { color: var(--muted); margin-top: 18vh; text-align: center; }
  .primary { margin-top: 8px; border: 0; border-radius: var(--r-md); corner-shape: squircle; padding: 9px 16px; background: var(--amber); color: #1a1406; font-weight: 600; cursor: pointer; }
  .toast {
    position: fixed;
    z-index: 50;
    left: 50%;
    bottom: 28px;
    transform: translateX(-50%);
    padding: 10px 16px;
    border-radius: var(--r-md);
    corner-shape: squircle;
    background: var(--surface-2);
    box-shadow: 0 0 0 1px var(--line), 0 12px 30px rgb(0 0 0 / 0.4);
  }
</style>
