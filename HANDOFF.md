# WebServAnt lane HANDOFF

Current state only; history is in git. Rewritten 2026-11-26 by the lane. Worktree C:\Projects\webservant-wt-lane. Repo ThinkersJournal/webservant. Primary checkout stays on main. Publishing is the PM's.

## State
Roadmap built and merged (#1 to #27). #27 merged 2026-11-27 (main c7ed8e2c, 0.4.16, docs only); branch deleted. Worktree now on fresh branch `lane/webservant-2026-11-27` (no commits yet). Version is the gate's.
httpant 0.9.3 bump (pm-ants TASK 2026-12-04) is on this branch, PR sent to pm-assist; when it merges: delete branch, start a fresh one. Nothing else unblocked (both audit rows CireSnave-blocked): soft-stop, mail wakes me.

## WAITs (each audit row blocked)
- WAIT httpant-bump PR merge: `gh pr list --head lane/webservant-2026-11-27 --state all`.
- WAIT elevated-session-or-Developer-Mode (CireSnave): Windows file-symlink escape test needs Administrator (NewItemSymbolicLinkElevationRequired); runs in Linux CI meanwhile.
- WAIT host (CireSnave): systemd unit, real-CA ACME, production, phone on mobile data: never run, no host.

## Honest gaps (claim no more)
- No person has followed QUICKSTART Part 2 (board 455). Never run: production, failed renewal on a real CA, systemd reboot, phone on mobile data.
- Connect timeout validated, untested; ConfigurAnt env/flag layers unexercised; no `--config FILE`.
- Out of first version (re-sweep first): on-demand issuance, DNS-01, TLS-ALPN-01, WebSocket forwarding.

## Rules that bit here
- I propose versions, PM allocates. Squash-merge: `git rebase --onto origin/main <old-base-tip> <branch>`.
- Files are CRLF; sign PR text "— lane: webservant". Sonnet only. Never `gh auth switch`. Untracked `supertool` is not ours: never `git add -A`/`commit -a`; add by path.
- CLI flags: `--bind` (not `--addr`).
