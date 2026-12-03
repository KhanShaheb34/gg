// Playwright config for filming the demo video (capture.spec.ts): the same dev servers the e2e
// tests and the screenshots use, gg-devserver (built by e2e/global-setup.ts) and Vite.
import { defineConfig, devices } from "@playwright/test";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..", "..", "..");
// GG_E2E_PORT: another port for the Vite dev server when 1420 is taken, as for the e2e tests.
const port = Number(process.env.GG_E2E_PORT ?? 1420);
const baseURL = `http://127.0.0.1:${port}`;

export default defineConfig({
  testDir: import.meta.dirname,
  testMatch: process.env.GG_DEMO_SPEC ?? "capture.spec.ts",
  outputDir: path.join(root, "site", ".demo", "test-results"),
  globalSetup: path.join(root, "e2e", "global-setup.ts"),
  workers: 1,
  timeout: 600_000,
  reporter: "list",
  use: { baseURL, actionTimeout: 20_000 },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
  webServer: {
    command: port === 1420 ? "pnpm dev" : `pnpm dev --port ${port}`,
    cwd: root,
    url: baseURL,
    // Never another checkout's server: it could be serving other code.
    reuseExistingServer: false,
  },
});
