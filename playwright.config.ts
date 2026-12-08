import { defineConfig, devices } from "@playwright/test";

// GG_E2E_PORT: another port for the page's vite server, when 1420 is taken by another checkout's.
const port = Number(process.env.GG_E2E_PORT ?? 1420);
const baseURL = `http://127.0.0.1:${port}`;

export default defineConfig({
  testDir: "e2e",
  // Performance runs (e2e/perf) only with GG_PERF=1: they need large generated repositories
  // and a release build, and they measure rather than check behaviour.
  testIgnore: process.env.GG_PERF === "1" ? [] : ["perf/**"],
  // Builds gg-devserver once for the whole run (e2e/global-setup.ts).
  globalSetup: "./e2e/global-setup.ts",
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  // Each test runs its own gg-devserver and git; keep the load on the machine modest.
  workers: 2,
  // On CI a test that passed only on its retry is named as well (e2e/flaky-reporter.ts).
  reporter: process.env.CI ? [["github"], ["./e2e/flaky-reporter.ts"]] : "list",
  // On CI a failed test keeps its trace (uploaded by the workflow), so a failure can be read afterwards.
  use: { baseURL, trace: process.env.CI ? "retain-on-failure" : "off" },
  // Chromium, as always; GG_E2E_BROWSER=webkit runs the tests in WebKit instead, the engine
  // the app's window has on macOS and Linux (CI's own job for it; `playwright install webkit`
  // first). On a Mac they want "Keyboard navigation" on (System Settings › Keyboard), so that
  // Tab reaches buttons, as CI's job sets it.
  projects: [
    process.env.GG_E2E_BROWSER === "webkit"
      ? { name: "webkit", use: { ...devices["Desktop Safari"] } }
      : { name: "chromium", use: { ...devices["Desktop Chrome"] } },
  ],
  webServer: {
    command: port === 1420 ? "pnpm dev" : `pnpm dev --port ${port}`,
    url: baseURL,
    // Never another server already on the port (another checkout's app): the run fails
    // loudly instead (vite's strictPort refuses a taken port too); use GG_E2E_PORT then.
    reuseExistingServer: false,
  },
});
