<!--
  The window's top bar: one tab per open repository, + to open or clone another, the settings
  and the theme toggle. On macOS in the app it doubles as the title bar: empty space drags the window and
  the traffic lights sit in the left inset. On Windows and Linux the window has its system's own
  title bar above it, which drags the window: this bar is only the tabs.

  Tabs share the room down to 104 px each, their names cut in the middle so similar names
  keep the end that tells them apart; past that the strip scrolls sideways. The active tab is
  always brought into view: when it is chosen (a click, ⌘1–9, Ctrl+Tab, a menu, a repository
  opened) and when the window or the strip changes size. Tabs out of view are listed, with
  their folders, in the » menu after the strip. Some empty bar is always left to drag the
  window by.
-->
<script lang="ts">
  import { tick } from "svelte";
  import { colorIndex, shortenPath } from "../format";
  import { openMenu } from "../state/overlays.svelte";
  import MiddleText from "./MiddleText.svelte";
  import { isMac, isTauri } from "../platform";
  import { activate, app, closeTab, cycleTheme } from "../state/app.svelte";
  import { openNewTab } from "../state/clone.svelte";
  import { activityCount } from "../inbox";
  import { inbox, toggleInbox } from "../state/inbox.svelte";
  import PrIcon from "./PrIcon.svelte";
  import { openSettings } from "../state/settings.svelte";
  import { findRepoView } from "../state/repo.svelte";

  const trafficLights = isTauri() && isMac();
  /** Empty space drags the window only where this bar is the title bar (macOS's overlay). */
  const dragRegion = trafficLights ? "" : undefined;
  const newTabLabel = `Open or clone a repository (${isMac() ? "⌘T" : "Ctrl+T"})`;
  const inboxKeys = isMac() ? "⌘⇧I" : "Ctrl+Shift+I";
  /** Pull requests with activity since they were last opened in gg: a dot on the page's button. */
  const fresh = $derived(activityCount(inbox.data));

  const themeName = $derived(
    app.settings.theme === "system" ? "System" : app.settings.theme === "light" ? "Light" : "Dark",
  );

  let list: HTMLElement | undefined = $state();

  /** The folder a tab's operations run in (its active worktree), as its tooltip says. */
  function worktreeOf(tab: { repoId: number; path: string }): string {
    return findRepoView(tab.repoId)?.snapshot.activeWorktree ?? tab.path;
  }

  /** The tabs (repository ids) not wholly in view in the strip. */
  let hidden: number[] = $state([]);
  let moreBtn: HTMLButtonElement | undefined = $state();

  const tabEl = (repoId: number) =>
    list?.querySelector<HTMLElement>(`[data-repo-id="${repoId}"]`)?.closest<HTMLElement>(".tab") ?? null;

  /** Which tabs are out of view, as the strip is scrolled now. */
  function measure() {
    if (!list) {
      hidden = [];
      return;
    }
    const box = list.getBoundingClientRect();
    const out: number[] = [];
    for (const tab of app.tabs) {
      const r = tabEl(tab.repoId)?.getBoundingClientRect();
      if (r && (r.left < box.left - 0.5 || r.right > box.right + 0.5)) out.push(tab.repoId);
    }
    if (out.length !== hidden.length || out.some((id, i) => id !== hidden[i])) hidden = out;
  }

  /** Scrolls the strip, if it must, so the active tab is wholly in view. */
  function reveal() {
    const id = app.activeRepoId;
    const el = id === null ? null : tabEl(id);
    if (list && el) {
      const left = el.offsetLeft - list.offsetLeft;
      const right = left + el.offsetWidth;
      if (left < list.scrollLeft) list.scrollLeft = left;
      else if (right > list.scrollLeft + list.clientWidth) list.scrollLeft = right - list.clientWidth;
    }
    measure();
  }

  // The active tab comes into view whenever it changes, and when tabs come or go.
  $effect(() => {
    void app.activeRepoId;
    void app.tabs.length;
    void tick().then(reveal);
  });

  // ...and when the strip changes size (the window, a tab's name).
  $effect(() => {
    const el = list;
    if (!el) return;
    const observer = new ResizeObserver(() => reveal());
    observer.observe(el);
    return () => observer.disconnect();
  });

  /** The wheel scrolls the strip sideways, as a trackpad's swipe does. */
  function onWheel(e: WheelEvent) {
    if (!list || Math.abs(e.deltaX) >= Math.abs(e.deltaY)) return;
    list.scrollLeft += e.deltaY;
    e.preventDefault();
  }

  /** The » menu: the tabs out of view, each with its folder; picking one makes it active. */
  function openMore(keyboard: boolean) {
    if (!moreBtn) return;
    measure();
    const r = moreBtn.getBoundingClientRect();
    const items = app.tabs
      .filter((t) => hidden.includes(t.repoId))
      .map((t) => ({ id: String(t.repoId), label: t.name, detail: shortenPath(worktreeOf(t), app.homeDir) }));
    if (items.length === 0) return;
    openMenu({ x: r.left, y: r.bottom + 4 }, items, (id) => activate(Number(id)), { keyboard });
  }

  async function focusTab(repoId: number) {
    await tick();
    list?.querySelector<HTMLElement>(`[data-repo-id="${repoId}"]`)?.focus();
  }

  function onTabKeydown(e: KeyboardEvent, index: number) {
    const count = app.tabs.length;
    if (e.key === "Delete") {
      // Closes the tab, as the ARIA tabs pattern has it; the focus goes to the one selected next.
      e.preventDefault();
      void closeTab(app.tabs[index].repoId).then(() => {
        if (app.activeRepoId !== null) void focusTab(app.activeRepoId);
      });
      return;
    }
    let target: number;
    if (e.key === "ArrowRight") target = (index + 1) % count;
    else if (e.key === "ArrowLeft") target = (index - 1 + count) % count;
    else if (e.key === "Home") target = 0;
    else if (e.key === "End") target = count - 1;
    else return;
    e.preventDefault();
    const repoId = app.tabs[target].repoId;
    activate(repoId);
    void focusTab(repoId);
  }

  // A tab selected some other way (Ctrl+Tab, Cmd+1) takes the focus along if a tab had it.
  $effect(() => {
    const repoId = app.activeRepoId;
    if (repoId !== null && list?.contains(document.activeElement)) void focusTab(repoId);
  });

  function onAuxClick(e: MouseEvent, repoId: number) {
    // Middle-click closes, as in browsers.
    if (e.button === 1) {
      e.preventDefault();
      void closeTab(repoId);
    }
  }
</script>

<header class="bar" class:traffic-lights={trafficLights} data-tauri-drag-region={dragRegion}>
  <!-- The Pull requests page: a page of gg's own, not a repository: an icon alone, fixed before
       the tabs (no colour dot, no close), its dot when a pull request has news. -->
  <button
    class="page-btn"
    class:current={app.inboxOpen}
    aria-current={app.inboxOpen ? "page" : undefined}
    aria-label={fresh > 0 ? `Pull requests, ${fresh} with something new` : "Pull requests"}
    title="Pull requests ({inboxKeys})"
    data-testid="inbox-button"
    onclick={toggleInbox}
  >
    <PrIcon size={16} />
    {#if fresh > 0}<span class="page-dot" aria-hidden="true" data-testid="inbox-button-dot"></span>{/if}
  </button>
  {#if app.tabs.length > 0}
    <span class="divider" aria-hidden="true"></span>
    <div class="tabs" role="tablist" aria-label="Open repositories" bind:this={list} onscroll={measure} onwheel={onWheel}>
      {#each app.tabs as tab, i (tab.repoId)}
        {@const selected = tab.repoId === app.activeRepoId && !app.inboxOpen}
        <!-- The list holds only tabs: the close button is for the mouse (keys: Delete, ⌘W). -->
        <div class="tab" class:selected role="presentation" title={`${tab.name}\n${shortenPath(worktreeOf(tab), app.homeDir)}`}>
          <button
            class="tab-main"
            role="tab"
            id="tab-{tab.repoId}"
            aria-label={tab.name}
            data-repo-id={tab.repoId}
            aria-selected={selected}
            aria-controls="repo-panel"
            aria-keyshortcuts="Delete"
            tabindex={tab.repoId === app.activeRepoId ? 0 : -1}
            onclick={() => activate(tab.repoId)}
            onkeydown={(e) => onTabKeydown(e, i)}
            onauxclick={(e) => onAuxClick(e, tab.repoId)}
          >
            <span class="dot" style:background="var(--lane-{colorIndex(tab.path)})" aria-hidden="true"></span>
            <MiddleText class="name" text={tab.name} keep={8} title={null} />
          </button>
          <button
            class="close hit-24"
            tabindex="-1"
            aria-hidden="true"
            title="Close ({isMac() ? '⌘W' : 'Ctrl+W'})"
            onclick={() => closeTab(tab.repoId)}
          >
            <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
              <path d="M2 2l6 6M8 2L2 8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
            </svg>
          </button>
        </div>
      {/each}
    </div>
    {#if hidden.length > 0}
      <button
        class="icon-btn more"
        aria-label="{hidden.length} more {hidden.length === 1 ? 'tab' : 'tabs'}"
        aria-haspopup="menu"
        title="Tabs out of view"
        data-testid="tabs-more"
        bind:this={moreBtn}
        onclick={(e) => openMore(e.detail === 0)}
      >
        <!-- Two chevrons: more this way. -->
        <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
          <path d="M2.5 3 5.5 6l-3 3M6.5 3l3 3-3 3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
        <span class="more-count" aria-hidden="true">{hidden.length}</span>
      </button>
    {/if}
  {/if}

  <button
    class="icon-btn"
    aria-label="Open or clone a repository"
    aria-haspopup="dialog"
    title={newTabLabel}
    data-testid="new-tab"
    onclick={openNewTab}
  >
    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
      <path d="M7 2v10M2 7h10" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
    </svg>
  </button>

  <div class="drag" data-tauri-drag-region={dragRegion}></div>

  <button
    class="icon-btn"
    aria-label="Settings"
    title="Settings ({isMac() ? '⌘,' : 'Ctrl+,'})"
    data-testid="open-settings"
    onclick={openSettings}
  >
    <!-- Two sliders: settings. -->
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M2.5 5h6.2M12 5h1.5M2.5 11h1.5M7.3 11h6.2" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      <circle cx="10.3" cy="5" r="1.7" fill="none" stroke="currentColor" stroke-width="1.4" />
      <circle cx="5.7" cy="11" r="1.7" fill="none" stroke="currentColor" stroke-width="1.4" />
    </svg>
  </button>

  <button
    class="icon-btn"
    aria-label="Theme: {themeName}"
    title="Theme: {themeName} (click to change)"
    onclick={cycleTheme}
  >
    {#if app.settings.theme === "light"}
      <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
        <circle cx="8" cy="8" r="3" fill="none" stroke="currentColor" stroke-width="1.4" />
        <path
          d="M8 1.5v1.6M8 12.9v1.6M1.5 8h1.6M12.9 8h1.6M3.4 3.4l1.1 1.1M11.5 11.5l1.1 1.1M3.4 12.6l1.1-1.1M11.5 4.5l1.1-1.1"
          stroke="currentColor"
          stroke-width="1.4"
          stroke-linecap="round"
        />
      </svg>
    {:else if app.settings.theme === "dark"}
      <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
        <path
          d="M13.2 9.6A5.6 5.6 0 0 1 6.4 2.8a5.6 5.6 0 1 0 6.8 6.8z"
          fill="none"
          stroke="currentColor"
          stroke-width="1.4"
          stroke-linejoin="round"
        />
      </svg>
    {:else}
      <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
        <circle cx="8" cy="8" r="5.6" fill="none" stroke="currentColor" stroke-width="1.4" />
        <path d="M8 2.4a5.6 5.6 0 0 1 0 11.2z" fill="currentColor" />
      </svg>
    {/if}
  </button>
</header>

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 4px;
    height: var(--titlebar-h);
    padding: 0 8px;
    background: var(--bg-chrome);
    border-bottom: 1px solid var(--border);
    flex: none;
  }

  .bar.traffic-lights {
    padding-left: 78px;
  }

  /* The Pull requests page's button: an icon alone, square, quieter than a tab; open, it
     takes the selected tab's surface and the accent, so where you are is plain. */
  .page-btn {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    width: 30px;
    height: 28px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: var(--radius);
    background: transparent;
    color: var(--text-muted);
    transition:
      background-color 80ms linear,
      color 80ms linear;
  }

  .page-btn:hover {
    background: var(--bg-hover);
    color: var(--text);
  }

  .page-btn:active {
    background: var(--bg-pressed);
  }

  .page-btn.current {
    background: var(--bg-elevated);
    border-color: var(--tab-border);
    box-shadow: var(--shadow-tab);
    color: var(--accent);
  }

  .page-btn:focus-visible {
    outline-offset: -1px;
  }

  /* Something new on the page: a small dot on the icon's corner. */
  .page-dot {
    position: absolute;
    top: 4px;
    right: 5px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 0 1.5px var(--bg-chrome);
  }

  .page-btn.current .page-dot {
    box-shadow: 0 0 0 1.5px var(--bg-elevated);
  }

  .divider {
    flex: none;
    width: 1px;
    height: 16px;
    margin: 0 4px;
    background: var(--border-strong);
  }

  /* Scrolls sideways once every tab is at its narrowest; no scrollbar (the » menu and the
     wheel reach what is out of view). */
  .tabs {
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: 0;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
  }

  .tabs::-webkit-scrollbar {
    display: none;
  }

  .tab {
    position: relative;
    display: flex;
    align-items: center;
    flex: 0 1 auto;
    height: 28px;
    /* Room for the dot and about ten characters of the name. */
    min-width: 104px;
    max-width: 220px;
    border-radius: var(--radius);
    color: var(--text-muted);
    border: 1px solid transparent;
    transition: background-color 80ms linear, color 80ms linear;
  }

  .tab:hover {
    background: var(--bg-hover);
    color: var(--text);
  }

  /* A hairline between neighbouring tabs that are neither selected nor hovered. */
  .tab + .tab::before {
    content: "";
    position: absolute;
    left: -2px;
    top: 7px;
    bottom: 7px;
    width: 1px;
    background: var(--border-strong);
    opacity: 0.8;
  }

  .tab.selected::before,
  .tab:hover::before,
  .tab.selected + .tab::before,
  .tab:hover + .tab::before {
    opacity: 0;
  }

  .tab.selected {
    background: var(--bg-elevated);
    border-color: var(--tab-border);
    box-shadow: var(--shadow-tab);
    color: var(--text);
  }

  .tab-main {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    height: 100%;
    padding: 0 12px 0 10px;
    border: 0;
    border-radius: inherit;
    background: transparent;
    font-weight: 500;
  }

  .tab-main:active {
    background: var(--bg-pressed);
  }

  .tab-main:focus-visible {
    outline-offset: -1px;
  }

  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex: none;
  }

  .tab:not(.selected) .dot {
    opacity: 0.75;
  }

  /* On hover the close button takes the dot's place, as in macOS tabs. */
  .tab:hover .dot,
  .tab:focus-within .dot {
    opacity: 0;
  }

  .tab-main :global(.name) {
    flex: 1 1 auto;
    min-width: 0;
  }

  .more {
    position: relative;
    flex: none;
    width: 34px;
    gap: 1px;
    grid-auto-flow: column;
  }

  .more-count {
    font-size: var(--fs-xs);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }

  .close {
    position: absolute;
    left: 4.5px;
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--text-muted);
    opacity: 0;
    transition: opacity 80ms linear;
  }

  .tab:hover .close,
  .tab:focus-within .close {
    opacity: 1;
  }

  .close:hover {
    background: var(--bg-hover);
    color: var(--text);
  }

  .close:active {
    background: var(--bg-pressed);
  }

  /* Always some room to drag the window by, however many tabs. */
  .drag {
    flex: 1 0 56px;
    align-self: stretch;
  }
</style>
