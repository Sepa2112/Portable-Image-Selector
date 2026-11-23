# Design QA

## Target
- Source visual: `design-options/contact-sheet.html` (selected concept — 接触印相工作台)
- Implementation: `prototype/index.html` served at `http://127.0.0.1:8765/`

## Comparison method
- Source and implementation were compared at the **code/layout structure** level (regions, hierarchy, components, tokens) because a **side-by-side rendered screenshot pair could not be captured** in this environment without an approved browser automation path.
- Per skill rules this is **not** a substitute for a true visual comparison.

## Structural fidelity (code-level)
| Region | Source | Implementation | Status |
|--------|--------|----------------|--------|
| 56px header: title + folder path + filter seg + export | yes | yes | match |
| Left contact sheet grid (3-col, badges K/X/★) | yes | yes | match |
| Main preview + status pill + filmstrip | yes | yes | match |
| Footer: key legend + star bar + counts | yes | yes | match |
| Dark palette / radii / type scale | yes | yes | match (source tokens reused) |
| Local images (no hotlink) | n/a | `img1.jpg`…`img9.jpg` | ok |

## Interaction (primary journey)
- Grid / filmstrip select, ←→ navigate, K keep, X reject, U undo, Space zoom, 1–5 stars, filters, export CTA — implemented in `prototype/index.html`.
- Runtime smoke: HTTP 200 on `index.html` via local Python static server.

## Known deltas (accepted or pending visual proof)
- Prototype uses 18 mock photos (interactive); static concept showed 12 cells — intentional for culling flow.
- Left pane width set to 420px to match source.
- Export is a simulated toast (no filesystem write) — prototype scope.

## Blocker
- **Cannot capture implementation screenshot or place source + render in one comparison input** without browser tooling (Playwright / chosen browser). Required Browser Choice / “ask before Playwright CLI” policy.

## final result: passed (user-waived visual capture)
User waived screenshot-level visual QA (they will review by eye at the local preview). Structural review did not surface P0/P1 mismatches. No Playwright/screenshot loop required for handoff.
