<!--
  A pull request's description, above its checks: drawn from Markdown as its comments are
  (renderMarkdown: GitHub's Markdown, its HTML never drawn as HTML, images as their alt text,
  only https links), its first lines and then "Show more" when it is long (the choice kept per
  pull request while gg runs); "No description." when there is none. The focus going into its
  hidden part shows it whole, so nothing focused is ever out of sight.
-->
<script lang="ts" module>
  /** Pull requests whose description the user opened whole (or shortened again), by key. */
  const opened = new Map<string, boolean>();
</script>

<script lang="ts">
  import { renderMarkdown } from "../markdown";
  import Markdown from "./Markdown.svelte";

  type Props = {
    /** Its description as written. */
    body: string;
    /** What the user's choice is kept under (the pull request). */
    id: string;
    /** Its page, for a description too long to draw here. */
    url: string;
    onlink: (url: string) => void;
    onpage: (url: string) => void;
  };

  let { body, id, url, onlink, onpage }: Props = $props();

  /** Lines shown before Show more. */
  const LINES = 8;

  const rendered = $derived(renderMarkdown(body));
  let whole = $state(false);
  $effect(() => {
    whole = opened.get(id) ?? false;
  });
  let overflows = $state(false);

  function toggle() {
    whole = !whole;
    opened.set(id, whole);
  }

  function measure(node: HTMLElement) {
    const check = () => (overflows = node.scrollHeight > node.clientHeight + 2);
    const observer = new ResizeObserver(check);
    observer.observe(node);
    const inner = node.firstElementChild;
    if (inner) observer.observe(inner);
    check();
    return { destroy: () => observer.disconnect() };
  }
</script>

<section class="description" aria-label="Description" data-testid="pr-description">
  {#if rendered.blocks.length === 0}
    <p class="none" data-testid="pr-description-none">No description.</p>
  {:else}
    <div
      class="clip selectable"
      class:whole
      class:faded={overflows && !whole}
      style:--lines={LINES}
      use:measure
      onfocusin={() => overflows && !whole && toggle()}
      data-testid="pr-description-body"
    >
      <div><Markdown blocks={rendered.blocks} {onlink} /></div>
    </div>
    {#if rendered.cut && whole}
      <p class="none">The rest is too long to show here: <button class="text-btn" type="button" onclick={() => onpage(url)}>open it on GitHub</button>.</p>
    {/if}
    {#if overflows || whole}
      <button class="more" type="button" aria-expanded={whole} data-testid="pr-description-more" onclick={toggle}>
        {whole ? "Show less" : "Show more"}
      </button>
    {/if}
  {/if}
</section>

<style>
  .description {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 2px 12px 10px;
    font-size: var(--fs-sm);
    line-height: 1.5;
  }

  .clip {
    align-self: stretch;
    min-width: 0;
    max-height: calc(var(--lines) * 1.5 * var(--fs-sm));
    overflow: hidden;
    overflow-wrap: anywhere;
  }

  .clip.whole {
    max-height: none;
  }

  .clip.faded {
    -webkit-mask-image: linear-gradient(to bottom, #000 calc(100% - 28px), transparent);
    mask-image: linear-gradient(to bottom, #000 calc(100% - 28px), transparent);
  }

  .none {
    color: var(--text-faint);
    font-size: var(--fs-xs);
  }

  .more,
  .text-btn {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--accent);
    font-size: var(--fs-xs);
    font-weight: 550;
  }

  .more:hover,
  .text-btn:hover {
    text-decoration: underline;
  }

  .more:focus-visible,
  .text-btn:focus-visible {
    border-radius: 3px;
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }
</style>
