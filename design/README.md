# Design

Status: **not started.** Phase 2 of the implementation guide.

Planned contents:

- `m3e-project.json` — real M3E Canvas export (never hand-written)
- `screenshots/` — exported screens and navigation previews
- `DESIGN_SPEC.md` — theme, typography, color, spacing, component rules,
  accessibility notes, and any Frust-side substitutes for unsupported components

Tool: https://lnkiai.github.io/m3e-canvas/ (design-only; never embedded in the app).
MIT licensed. Checked 2026-12-18: it is a static Next.js browser app with no
account/server; projects are stored in the browser and can be saved as a JSON file
or opened from one. MCP setup is `npx -y m3e-canvas@latest setup`. Record the export
format and the tool version/commit actually used when the export is made.

Required screens: Home, Search, Now Playing, Lyrics, Queue, Library, Album/Artist/
Playlist detail, Settings, Sign-in/account status, and error/empty/offline states.
