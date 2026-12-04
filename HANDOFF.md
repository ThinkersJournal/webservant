# WebServAnt lane HANDOFF

Current state only; history is in git. Rewritten 2026-12-04 by the lane. Worktree C:\Projects\webservant-wt-lane. Repo ThinkersJournal/webservant. Primary checkout stays on main. Publishing is the PM's.

## State
Branch `lane/webservant-2026-12-04`: httpant ~0.9.4 bump (pm-ants TASK 2026-12-04), PR open, READY sent to pm-assist cc pm-ants. After it merges: delete the branch, start a fresh one. No version line; publish and tag are the PM's.

## Next rows (unblocked, own branch after the merge)
- `cargo update`: 41 compatible updates. rustls 0.23.48 deprecates `rustls::crypto::ring::default_provider` ("no post-quantum"), so clippy `-D warnings` fails in tests/acme_fake.rs and tests/acme_pebble.rs. Decide the provider (check src too, and instant-acme/httpant features) before taking it; no blanket allow.
- Dev-dependency `configurant` 0.6.3, 0.8.12 available (latest-versions rule).

## Blocked on CireSnave (nothing to arm)
- Elevated session or Developer Mode: Windows file-symlink escape test (NewItemSymbolicLinkElevationRequired); runs in Linux CI meanwhile.
- A host: systemd unit, real-CA ACME, production, phone on mobile data: never run.

## Honest gaps (claim no more)
- No person has followed QUICKSTART Part 2 (board 455). Never run: production, failed renewal on a real CA, systemd reboot, phone on mobile data.
- Connect timeout validated, untested; ConfigurAnt env/flag layers unexercised; no `--config FILE`.
- Out of first version (re-sweep first): on-demand issuance, DNS-01, TLS-ALPN-01, WebSocket forwarding.

## Rules that bit here
- I propose versions, PM allocates. Squash-merge: `git rebase --onto origin/main <old-base-tip> <branch>`.
- Files are CRLF; sign PR text "— lane: webservant". Sonnet only. Never `gh auth switch`. Untracked `supertool` is not ours: never `git add -A`/`commit -a`; add by path.
- CLI flags: `--bind` (not `--addr`).
