<script lang="ts">
  import '../app.css';
  import { onMount } from 'svelte';
  import {
    checkUpdate, copyClip, deleteClips, getSettings, installUpdate, toolsProblem, listClips, onLibraryChanged, onLibraryProgress, onThumbReady, renameClip, setFavorite, setGame,
    type ClipInfo, type DeleteFailure, type Settings,
  } from '$lib/api';
  import { filterClips } from '$lib/filter';
  import { commonGame, groupByGame, NOT_A_GAME, normalizeGame } from '$lib/games';
  import { range, toggle } from '$lib/selection';
  import { isScanning, LibraryView } from '$lib/progress';
  import { fade, pop, reveal, rise } from '$lib/motion';
  import { installRipples } from '$lib/ripple';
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
  let settings = $state<Settings>({ folders: [], favorites: [], keepRunningInBackground: true, startWithWindows: false });
  let loaded = $state(false);
  let query = $state('');
  let favoritesOnly = $state(false);
  let gameFilter = $state<string | null>(null);
  const GROUP_KEY = 'clipdeck.groupBy';
  let groupBy = $state<'day' | 'game'>(localStorage.getItem(GROUP_KEY) === 'game' ? 'game' : 'day');
  function setGroupBy(g: 'day' | 'game') {
    groupBy = g;
    localStorage.setItem(GROUP_KEY, g);
  }
  let openPath = $state<string | null>(null);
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

  async function toggleFavorite(c: ClipInfo) {
    try {
      settings = await setFavorite(c.path, !isFav(c));
    } catch (e) {
      showToast(`Couldn't update favorites: ${e}`);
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
      dialog = null;
    } catch (e) {
      if (wasOpen) overlay?.restore();
      throw e;
    }
  }

  /** Moves `cs` to the Recycle Bin in one call; the ones that failed stay in the dialog and the error is thrown. */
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
    dialog = null;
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
      showToast(`Couldn't set the game: ${e}`);
    }
  }

  function clearSelection() {
    if (selected.size > 0) selected = new Set();
    anchor = null;
  }

  // Ctrl+click toggles a card, Shift+click selects from the last Ctrl/Shift-clicked card, a plain
  // click opens the player (and drops the selection).
  function clickCard(index: number, e: MouseEvent) {
    const path = ordered[index].path;
    if (e.ctrlKey || e.metaKey) {
      selected = toggle(selected, path);
      anchor = path;
    } else if (e.shiftKey) {
      anchor ??= path;
      selected = range(ordered.map((c) => c.path), anchor, path);
    } else {
      clearSelection();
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
      label: 'Game',
      children: [
        ...games.filter((g) => g.key.startsWith('game:')).map((g) => ({
          label: g.label,
          checked: sharedKey === normalizeGame(g.label),
          run: () => tagGame(cs, g.label),
        })),
        { label: NOT_A_GAME, checked: shared !== null && shared.game === null, run: () => tagGame(cs, null) },
        { label: '+ New game…', run: () => (dialog = { kind: 'game', clips: cs }) },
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
      { label: 'Open', run: () => (openPath = c.path) },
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
      <input placeholder="Search clips" bind:value={query} spellcheck="false"
        onkeydown={(e) => { if (e.key === 'Escape' && query) { e.stopPropagation(); query = ''; } }} />
      {#if query}
        <button class="clear" aria-label="Clear search" title="Clear search" onclick={() => (query = '')} transition:pop={{ y: 0, from: 0.4, spring: true }}>✕</button>
      {/if}
    </label>
    <div class="seg" class:right={favoritesOnly} role="radiogroup" aria-label="Show">
      <span class="seg-thumb"></span>
      <button role="radio" aria-checked={!favoritesOnly} class:active={!favoritesOnly} onclick={() => (favoritesOnly = false)}>All</button>
      <button role="radio" aria-checked={favoritesOnly} class:active={favoritesOnly} title="Show favorites only"
        onclick={() => { if (!favoritesOnly) favPops++; favoritesOnly = true; }}>
        {#key favPops}<span class="fav-icon" class:pop={favPops > 0}><Icon name={favoritesOnly ? 'star-filled' : 'star'} size={15} /></span>{/key}
        Favorites
      </button>
    </div>
    <div class="seg" class:right={groupBy === 'game'} role="radiogroup" aria-label="Group by">
      <span class="seg-thumb"></span>
      <button role="radio" aria-checked={groupBy === 'day'} class:active={groupBy === 'day'} title="Group by day" onclick={() => setGroupBy('day')}>Day</button>
      <button role="radio" aria-checked={groupBy === 'game'} class:active={groupBy === 'game'} title="Group by game" onclick={() => setGroupBy('game')}>Game</button>
    </div>
    {#if loaded}
      {#key `${visible.length}/${clips.length}`}
        <span class="count" in:rise={{ y: 6 }}><Slice text={visible.length === clips.length ? `${clips.length} clips` : `${visible.length} of ${clips.length}`} /></span>
      {/key}
    {/if}
    <span class="spacer"></span>
    <button class="icon" onclick={() => (showSettings = true)} aria-label="Settings" title="Settings">
      <svg viewBox="0 0 24 24" width="18" height="18"><path d="M12 15.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zm7.4-2.5.1-1-.1-1 2-1.6-2-3.4-2.4 1a7 7 0 0 0-1.7-1L15 3.5h-4l-.4 2.5a7 7 0 0 0-1.7 1l-2.4-1-2 3.4 2 1.6-.1 1 .1 1-2 1.6 2 3.4 2.4-1a7 7 0 0 0 1.7 1l.4 2.5h4l.4-2.5a7 7 0 0 0 1.7-1l2.4 1 2-3.4z" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" /></svg>
    </button>
  </header>

  {#if update && update.version !== dismissedUpdate}
    <div class="update" role="status" transition:reveal>
      <span class="update-dot"></span>
      <span>ClipDeck {update.version} is ready to install.</span>
      <span class="spacer"></span>
      {#if installing}
        <span class="muted" in:fade><span class="spinner"></span> Updating… ClipDeck will reopen in a moment.</span>
      {:else}
        <button class="later" onclick={() => (dismissedUpdate = update!.version)}>Later</button>
        <button class="primary small" onclick={runUpdate}>Update now</button>
      {/if}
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
      <p class="empty" in:fade>No clips in these folders yet. Saved replays show up here automatically.</p>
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
    favorite={openIndex >= 0 && isFav(playList[openIndex])}
    onclose={() => (openPath = null)}
    onnavigate={(i) => (openPath = playList[i].path)}
    onfavorite={() => toggleFavorite(playList[openIndex])}
    oncopy={() => copy(playList[openIndex])}
    onrename={() => (dialog = { kind: 'rename', clip: playList[openIndex] })}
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
    onconfirm={(name) => confirmRename(c, name)} oncancel={() => (dialog = null)} />
{:else if dialog?.kind === 'delete'}
  {@const cs = dialog.clips}
  <Dialog title={cs.length === 1 ? `Move "${cs[0].name}" to the Recycle Bin?` : `Move ${cs.length} clips to the Recycle Bin?`}
    message={`You can restore ${cs.length === 1 ? 'it' : 'them'} from the Recycle Bin later.`}
    confirmLabel="Move to Recycle Bin" danger onconfirm={() => confirmDelete(cs)} oncancel={() => (dialog = null)} />
{:else if dialog?.kind === 'game'}
  {@const cs = dialog.clips}
  <Dialog title="New game" message={cs.length === 1 ? `Tag "${cs[0].name}" with a new game.` : `Tag ${cs.length} clips with a new game.`}
    confirmLabel="Tag" initialValue="" validate={(v) => (v.trim() ? null : "Name can't be empty.")}
    onconfirm={async (name) => { await setGame(cs.map((c) => c.path), name); dialog = null; }} oncancel={() => (dialog = null)} />
{/if}

<svelte:window onkeydown={(e) => { if (e.key === 'Escape' && !dialog && !openPath && !showSettings) clearSelection(); }} />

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
  header { display: flex; align-items: center; gap: 12px; padding: 12px 28px; border-bottom: 1px solid var(--line); }
  h1 { margin: 0 8px 0 0; font: 700 18px var(--font-display); letter-spacing: -0.01em; }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    width: min(320px, 30vw);
    transition: width var(--dur-slow) var(--ease-out), box-shadow var(--dur) var(--ease-out), color var(--dur) var(--ease-out);
    padding: 0 10px;
    border-radius: 999px;
    background: var(--glass-fill);
    backdrop-filter: var(--glass-blur);
    color: var(--muted);
    box-shadow: var(--glass-rim);
  }
  .search:focus-within { box-shadow: 0 0 0 2px var(--amber); width: min(440px, 38vw); color: var(--amber); }
  .search input { flex: 1; min-width: 0; padding: 7px 0; border: 0; background: none; color: var(--text); font: inherit; outline: none; user-select: text; }
  .seg {
    position: relative;
    display: grid;
    grid-template-columns: 1fr 1fr;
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
    width: calc(50% - 3px);
    border-radius: var(--r-md);
    corner-shape: squircle;
    background: var(--surface-2);
    box-shadow: 0 0 0 1px var(--line), 0 2px 6px rgb(0 0 0 / 0.3);
    transition: transform var(--dur-slow) var(--ease-spring), background-color var(--dur) var(--ease-out), box-shadow var(--dur);
  }
  .seg.right .seg-thumb { transform: translateX(100%); background: rgb(245 180 60 / 0.16); box-shadow: 0 0 0 1px rgb(245 180 60 / 0.45); }
  .seg button {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 5px 12px;
    border: 0;
    border-radius: var(--r-md);
    corner-shape: squircle;
    background: none;
    color: var(--muted);
    cursor: pointer;
  }
  .seg button:hover { color: var(--text); }
  .seg button.active { color: var(--text); }
  .seg.right button.active { color: var(--amber); }
  .clear {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--surface-2);
    color: var(--muted);
    font-size: 12px;
    cursor: pointer;
  }
  /* ✕ spins a quarter turn, the way a close button "unscrews". */
  .clear:hover { color: var(--text); background: var(--line); animation: mv-quarter 460ms var(--ease-spring); }
  /* All: squashes down and pops back up. Favorites: swings like a pendulum, star twirling. */
  .seg button:nth-of-type(1):hover { animation: mv-squash 460ms var(--ease-out); }
  .seg button:nth-of-type(2) { transform-origin: 50% 0; }
  .seg button:nth-of-type(2):hover { animation: mv-swing 640ms var(--ease-out); }
  .seg button:nth-of-type(2):hover .fav-icon:not(.pop) { animation: mv-twirl 560ms var(--ease-spring); }
  .search :global(svg) { transition: transform var(--dur-slow) var(--ease-spring); }
  .search:focus-within :global(svg) { transform: scale(1.15) rotate(-12deg); }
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
  .later { transition: color var(--dur), background-color var(--dur), transform var(--dur) var(--ease-spring); }
  .later:hover { animation: mv-nudge-r 520ms var(--ease-out); }
  .primary.small:hover:not(:disabled) { animation: mv-float 520ms var(--ease-out), mv-glow 700ms var(--ease-out); }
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
  .fav-icon { display: grid; }
  .pop { animation: pop var(--dur-slow) var(--ease-spring); }
  @keyframes pop { 0% { transform: scale(0.6) rotate(-20deg); } 60% { transform: scale(1.3) rotate(8deg); } 100% { transform: none; } }
  .icon svg { transition: transform var(--dur-slow) var(--ease-spring); }
  .icon:hover svg { transform: rotate(60deg); }
  .count { transition: color var(--dur) var(--ease-out); }
  .count { color: var(--muted); font-size: 13px; }
  .spacer { flex: 1; }
  .icon { border: 0; background: none; color: var(--muted); padding: 6px; border-radius: var(--r-sm); corner-shape: squircle; cursor: pointer; display: grid; }
  .icon:hover { color: var(--text); background: var(--surface-2); }
  .icon:hover svg { animation: mv-cog 600ms var(--ease-out) forwards; }
  .update {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 28px;
    background: rgb(245 180 60 / 0.1);
    border-bottom: 1px solid rgb(245 180 60 / 0.3);
  }
  .update-dot { width: 8px; height: 8px; border-radius: 50%; background: var(--amber); animation: pulse 1.8s var(--ease-out) infinite; }
  @keyframes pulse { 0% { box-shadow: 0 0 0 0 rgb(245 180 60 / 0.6); } 100% { box-shadow: 0 0 0 8px rgb(245 180 60 / 0); } }
  .update .muted { color: var(--muted); }
  .later { border: 0; background: none; color: var(--muted); padding: 6px 10px; border-radius: var(--r-md); corner-shape: squircle; cursor: pointer; }
  .later:hover { color: var(--text); background: var(--surface-2); }
  .primary.small { margin-top: 0; padding: 6px 14px; }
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
