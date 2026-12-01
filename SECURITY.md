# Security Policy

Devvisor is a local-only utility that can send signals to processes (TERM/KILL
to dev-server process trees) and permanently delete data (the low-storage auto
cleanup). It takes no elevated privileges, opens no outbound network
connections, and ships with no telemetry. If you find a way in which it does
more than that — or does it to the wrong target — that is exactly what this
policy is for.

## Reporting a vulnerability

Please use **GitHub's private vulnerability reporting** on
[ek7be/devvisor](https://github.com/ek7be/devvisor/security/advisories/new)
rather than a public issue, so a fix can land before details are disclosed.

Include what you ran, what you expected to be protected, and what happened.
Screenshots, commands and a minimal reproduction help a lot.

You will get an acknowledgement within a few days, and a status update at
least every two weeks until the issue is resolved or declined.

## Scope

In scope — anything that lets Devvisor:

- signal, stop or restart a process it should never target: another user's
  process, your shell, your editor, an unrelated app, or a reused PID that
  belongs to something else by the time the signal is sent;
- delete, prune or move data outside the configured roots and allowlisted
  cache locations (Cleanup, dev-environment sweeper, low-storage auto cleanup,
  volume prune);
- read files outside app-data that it has no business reading;
- execute programs outside the runtime allowlist or the data-only TOML
  adapter schema (no argv, no shell, no arbitrary program);
- let another local user read or write app-data (settings, activity log,
  audit manifests) or talk to the `devvisor-cli` socket without its token;
- inject behaviour through deep links (`devvisor://…`), imported settings
  bundles, profiles, or user adapter TOML files.

Out of scope:

- The unsigned, un-notarized release builds. This is a documented, deliberate
  decision (Homebrew clears the quarantine flag; direct downloads ask once via
  "Open Anyway"). Maliciously modified or repackaged DMGs are not a Devvisor
  vulnerability.
- The menu-bar icon hiding feature's use of a private macOS framework. It is
  documented as an unsupported workaround that may break on any macOS release;
  its failure mode is designed to be fail-open (reveal everything).
- The AppImage running on a desktop that has not been through the manual
  Linux checklist; it is published as a preview.
- Social engineering of the user into confirming a destructive action.

## Supported versions

Security fixes are made for the latest tagged release only. Devvisor
self-updates, so running an older version is never necessary.
