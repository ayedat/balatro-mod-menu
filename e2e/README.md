# UI tests

Playwright tests that click through the app's screens in Chromium. They run the built
frontend in a plain browser, where `src/lib/api.ts` uses the fake backend in
`src/lib/mock.ts` instead of Tauri, so no Rust build or real Balatro install is needed.

```sh
pnpm exec playwright install chromium   # once
pnpm test:e2e                           # builds, serves on :4173, runs everything
pnpm test:e2e e2e/browse.spec.ts        # one file
pnpm test:e2e --ui                      # watch it click around
```

- `fixtures/index.json` is the mod list every test sees (in place of `static/dev-index.json`).
  Requests to other sites are blocked, and any uncaught page error fails the test.
- Find things by role and label (`getByRole("button", { name: "Install Sample Jokers" })`),
  not CSS classes, so restyles don't break tests.
- If a screen changes on purpose, update the test; if the fake backend is missing a command
  a new screen calls, add it to `mock.ts`.
- CI runs these in the `e2e` job of `.github/workflows/ci.yml` and uploads the report and
  traces when something fails.
