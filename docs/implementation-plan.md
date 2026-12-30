# Implementation plan

## Phase 0 — repository foundation

- [x] Establish the standalone repository and project constraints.
- [x] Record the intended architecture and initial validation criteria.
- [ ] Pin the upstream Servo/Xilem integration source and record its license/commit.
- [x] Add a reproducible development build and CI check (formatting, browser crate check, support tests pass in CI).

## Phase 1 — first website

- [x] Bring up the Xilem/Masonry native window (compile-validated).
- [x] Embed Servo in that same window using the upstream adapter (compile-validated; runtime pending).
- [x] Implement URL entry, navigation, back, forward, and reload (compile-validated).
- [ ] Complete and runtime-verify pointer, keyboard, wheel, focus, and resize forwarding.
- [ ] Show loading, navigation failure, and renderer crash states.
- [ ] Verify a real website loads on a Wayland session.

**Exit condition:** a user can launch the application, enter a URL, load a website, interact with it, resize the window, and navigate back/forward without relying on a separate Servo window.

## Phase 2 — rendering and reliability

- [ ] Prefer Vulkan GPU texture import on supported Linux systems.
- [ ] Make CPU fallback explicit and observable; do not silently treat it as GPU acceleration.
- [ ] Verify correct frame lifetime, synchronization, resize, and shutdown behavior.
- [ ] Test idle behavior for unnecessary polling and CPU usage.
- [ ] Add repeatable crash and navigation error handling.

**Exit condition:** repeated navigation, resize, and idle/active tests complete without stale frames, input loss, resource leaks, or unexplained CPU activity.

## Phase 3 — Xilem hardening

- [ ] Complete keyboard focus routing between browser chrome and web content.
- [ ] Verify GPU texture lifetime, synchronization, resize, and shutdown on real Wayland sessions.
- [ ] Add navigation/loading/error/crash state handling.
- [ ] Measure idle CPU/RAM, first-content latency, input latency, and frame pacing.

## Phase 4 — Flatpak

- [ ] Build a reproducible Flatpak manifest from pinned sources.
- [ ] Declare only required permissions and runtime dependencies.
- [ ] Test Wayland display access, GPU access, networking, fonts, downloads, and file chooser behavior.
- [ ] Verify clean install, launch, update, and uninstall.
- [ ] Keep Flatpak as the only supported distribution format.

## Later

Extensions, passkeys/WebAuthn, profiles, bookmarks/history UI, downloads manager, and additional privacy controls follow after the first website milestone is stable.
