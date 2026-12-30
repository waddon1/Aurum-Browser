# Implementation plan

## Phase 0 — repository foundation

- [x] Establish the standalone repository and project constraints.
- [x] Record the intended architecture and initial validation criteria.
- [ ] Pin the upstream Servo/Xilem integration source and record its license/commit.
- [ ] Add a reproducible development build and CI check.

## Phase 1 — first website

- [ ] Bring up the Xilem/Masonry native window.
- [ ] Embed Servo in that same window using the upstream adapter.
- [ ] Implement URL entry, navigation, back, forward, and reload.
- [ ] Forward pointer, keyboard, wheel, focus, and resize events.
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

## Phase 3 — GPUI comparison

- [ ] Implement the same browser shell and Servo workload using GPUI.
- [ ] Keep engine version, test pages, GPU mode, and machine constant.
- [ ] Compare startup-to-window, first-content latency, idle/active RAM and CPU, input latency, and frame pacing.
- [ ] Select the framework based on measured results and maintenance risk, not preference alone.

## Phase 4 — Flatpak

- [ ] Build a reproducible Flatpak manifest from pinned sources.
- [ ] Declare only required permissions and runtime dependencies.
- [ ] Test Wayland display access, GPU access, networking, fonts, downloads, and file chooser behavior.
- [ ] Verify clean install, launch, update, and uninstall.
- [ ] Keep Flatpak as the only supported distribution format.

## Later

Extensions, passkeys/WebAuthn, profiles, bookmarks/history UI, downloads manager, and additional privacy controls follow after the first website milestone is stable.
