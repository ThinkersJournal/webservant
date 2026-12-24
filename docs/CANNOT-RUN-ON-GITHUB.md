# What cannot run on GitHub's runners

Read at `0d3d723`. No test is marked `#[ignore]`; a test that cannot run says SKIPPED, and where CI can run it the variable named below turns SKIPPED into a failure.

| Check | Where it runs now | Why GitHub's runners cannot run it |
|---|---|---|
| `tests/acme_pebble.rs` (real ACME protocol against Pebble) | CI, Ubuntu job with Docker (`WEBSERVANT_REQUIRE_PEBBLE` set) | Runs on GitHub; SKIPPED on a machine with no Docker |
| `tests/signal.rs` (SIGTERM exit 0) | CI, Linux and macOS jobs (`cfg(unix)`) | Not compiled on Windows; the Windows SIGTERM case is not run anywhere |
| `on_unix_the_store_directory_is_mode_0700`, the unix `restrict_dir` mutant | CI Linux job; mutation run measured on Linux in a container | Not compiled on Windows |
| `on_windows_the_store_is_private_to_the_current_user` | CI Windows job; mutation run on a Windows machine | Not compiled elsewhere |
| `a_symlink_out_of_the_root_is_not_followed` on Windows | SKIPPED when the account cannot create a symlink | Needs an elevated session or Developer Mode; a self-hosted Windows runner with that right would run it |
| `--secret-store-os` on macOS and Linux | Not run | Needs a user session with a real OS credential store; a self-hosted macOS and Linux runner |
| ACME against a real CA, production issuance (G8) | Not run | Needs a public name and port 80 reachable from the CA; a human run of QUICKSTART Part 2 against Let's Encrypt staging |
| The systemd unit, SIGTERM under systemd | Not run | Needs a systemd host; a self-hosted Linux runner |
