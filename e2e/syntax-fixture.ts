// A repository whose uncommitted changes are code in the languages people commit most, each
// file with lines added, removed and kept, and a line changed in part (the changed part marked
// over its colours): for the syntax colours' tests and screenshots.
import type { RepoScript } from "./fixtures";

/** Each file: its text before, and after (uncommitted). */
export const SYNTAX_FILES: Record<string, [string, string]> = {
  "src/cart.ts": [
    `// The cart: what is in it and what it costs.
import { price } from "./price";

/* Prices are in cents,
   never in floats. */
export type Item = { name: string; cents: number; count: number };

export function totalOf(items: Item[]): number {
  let sum = 0;
  for (const item of items) {
    sum += price(item) * item.count;
  }
  return sum;
}

export const EMPTY = "nothing here";
`,
    `// The cart: what is in it and what it costs.
import { price } from "./price";
import { tax } from "./tax";

/* Prices are in cents,
   never in floats. */
export type Item = { name: string; cents: number; count: number };

// Rounded once, at the end, so that a long cart of small prices never drifts by a cent or two.
export function totalOf(items: Item[], rate = 0.2): number {
  let total = 0;
  for (const item of items) {
    total += price(item) * item.count;
  }
  return Math.round(total * (1 + tax(rate)));
}

export const EMPTY = "nothing in the cart";
`,
  ],
  "src/lib.rs": [
    `//! Lines of a file, counted.

use std::collections::HashMap;

/// How often each word comes.
pub fn counts(text: &str) -> HashMap<&str, usize> {
    let mut out = HashMap::new();
    for word in text.split_whitespace() {
        *out.entry(word).or_insert(0) += 1;
    }
    out
}

const LIMIT: usize = 100;
`,
    `//! Lines of a file, counted.

use std::collections::HashMap;

/// How often each word comes, ignoring case.
pub fn counts(text: &str) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    for word in text.split_whitespace() {
        *out.entry(word.to_lowercase()).or_insert(0) += 1;
    }
    out
}

const LIMIT: usize = 250;
`,
  ],
  "src/Cart.svelte": [
    `<script lang="ts">
  let { items }: { items: string[] } = $props();
  let open = $state(false);
</script>

<section class="cart">
  <button onclick={() => (open = !open)}>Cart</button>
  {#if open}
    <ul>
      {#each items as item}<li>{item}</li>{/each}
    </ul>
  {/if}
</section>

<style>
  .cart {
    padding: 8px;
  }
</style>
`,
    `<script lang="ts">
  let { items }: { items: string[] } = $props();
  let open = $state(false);
  const count = $derived(items.length);
</script>

<section class="cart" aria-label="Your cart">
  <button onclick={() => (open = !open)}>Cart ({count})</button>
  {#if open}
    <ul>
      {#each items as item}<li>{item}</li>{/each}
    </ul>
  {/if}
</section>

<style>
  .cart {
    padding: 12px;
  }
</style>
`,
  ],
  "tools/report.py": [
    `"""A small report of the shop's sales."""
import json


def total(sales):
    # Every sale, in cents.
    return sum(s["cents"] for s in sales)


if __name__ == "__main__":
    print(total(json.load(open("sales.json"))))
`,
    `"""A small report of the shop's sales."""
import json
import sys


def total(sales, currency="EUR"):
    # Every sale, in cents.
    return sum(s["cents"] for s in sales if s["currency"] == currency)


if __name__ == "__main__":
    print(total(json.load(open(sys.argv[1]))))
`,
  ],
  "package.json": [
    `{
  "name": "shop",
  "version": "1.2.0",
  "private": true,
  "scripts": {
    "build": "vite build",
    "test": "vitest run"
  }
}
`,
    `{
  "name": "shop",
  "version": "1.3.0",
  "private": true,
  "scripts": {
    "build": "vite build",
    "check": "tsc --noEmit",
    "test": "vitest run"
  }
}
`,
  ],
  "docs/guide.md": [
    `# The shop

A small shop, with **coupons**.

## Running it

Run \`pnpm dev\` and open the page.

- Add items to the cart
- Pay at the till
`,
    `# The shop

A small shop, with **coupons** and *gift cards*.

## Running it

Run \`pnpm dev\` and open [the page](http://127.0.0.1:5173).

- Add items to the cart
- Pay at the till
`,
  ],
  "scripts/build.sh": [
    `#!/bin/sh
# Builds the shop.
set -eu

out="dist"
rm -rf "$out"
pnpm build
echo "built into $out"
`,
    `#!/bin/sh
# Builds the shop, and checks it first.
set -eu

out="\${1:-dist}"
rm -rf "$out"
pnpm check
pnpm build
echo "built into $out"
`,
  ],
};

/** The repository: every file committed as it was, then changed. */
export const syntaxRepo: RepoScript = (git, write) => {
  git("init", "-q", "-b", "main");
  git("config", "user.name", "Ada Lovelace");
  git("config", "user.email", "ada@example.com");
  for (const [file, [before]] of Object.entries(SYNTAX_FILES)) write(file, before);
  git("add", "-A");
  git("commit", "-q", "-m", "Start the shop");
  for (const [file, [, after]] of Object.entries(SYNTAX_FILES)) write(file, after);
};
