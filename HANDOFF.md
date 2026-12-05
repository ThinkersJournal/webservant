# WebServAnt lane HANDOFF

Current state only; history is in git. Rewritten 2026-12-04 by the lane. Worktree C:\Projects\webservant-wt-lane. Repo ThinkersJournal/webservant. Primary checkout stays on main. Publishing is the PM's.

## State
#29 merged 2026-12-05T00:21Z (0.5.1); it used the 12-05 PR slot. Branch `lane/webservant-2026-12-05` (pushed, NO PR yet): `cargo update` + dev-dep ConfigurAnt 0.8.14; `--config FILE`; `env`/`flag` names in `configurant.toml` (now packaged; it was missing from the crate). Full local gate on Windows passed on the last code (fmt, clippy default and all features, tests with Pebble required, doc, deny, five adapters).

## Next
WAIT: PR-window-opens | check: git ls-remote --heads origin lane/webservant-2026-12-05 | wake: 2026-12-06T00:00:00Z

1. From 2026-12-06T00:00Z (or if pm-assist releases an extra PR): open the PR, `[READY]` to pm-assist cc pm-ants. Propose 0.5.2; CHANGELOG entry is `[Unreleased]`.
2. NOW, same branch: CONSUMER-CONTRACT C7 gap, a canary test over the ACME paths (fake CA, tests/acme_fake.rs): no private key material in events, errors, `Debug` or status. Row 8 is done (no ConfigurAnt runtime dependency, DESIGN C10); row 7 blocked. On start, run `lane-restart waits --role webservant` and arm the wake.

## Blocked on CireSnave (nothing to arm)
- Elevated session or Developer Mode: Windows file-symlink escape test (NewItemSymbolicLinkElevationRequired); runs in Linux CI meanwhile.
- A host: systemd unit, real-CA ACME, production, phone on mobile data: never run.

## Honest gaps (claim no more)
- No person has followed QUICKSTART Part 2 (board 455). Never run: production, failed renewal on a real CA, systemd reboot, phone on mobile data.
- Connect timeout validated, untested; ConfigurAnt env/flag layers tested by library calls only, not a real process environment.
- Out of first version (re-sweep first): on-demand issuance, DNS-01, TLS-ALPN-01, WebSocket forwarding.

## Rules that bit here
- Name scratch scripts by lane or use the session scratchpad, never a shared path; a script changed under you: tell pm-ants (PM notice 2026-12-04).
- I propose versions, PM allocates. Squash-merge: `git rebase --onto origin/main <old-base-tip> <branch>`.
- Files are CRLF; sign PR text "— lane: webservant". Sonnet only. Never `gh auth switch`. Untracked `supertool` is not ours: never `git add -A`/`commit -a`; add by path.
- CLI flags: `--bind` (not `--addr`).
