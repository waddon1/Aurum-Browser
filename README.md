# Ferrum Browser

Ferrum Browser is an independent, Linux-first web browser written in Rust. It is a separate project from Ferrum Launcher and does not share its runtime, dependencies, or release pipeline.

## Project goals

- Prioritise responsiveness, low idle overhead, and efficient rendering.
- Use [Servo](https://servo.org/) as the web engine; do not wrap Chromium or reimplement a browser engine.
- Build browser chrome as a native Rust UI.
- Compare Xilem/Masonry and GPUI using the same Servo workload before choosing the long-term UI toolkit.
- Target Wayland first, with Vulkan/GPU rendering preferred.
- Distribute through Flatpak only.
- Keep telemetry out of the project.

## Current technical direction

The initial implementation will evaluate the existing [wgpu-graft](https://github.com/merely-made/wgpu-graft) Servo embedding work rather than recreating its GPU interop layer. That project contains working Servo 0.9.0 demos for both Xilem and GPUI and a reusable GPU texture-import crate. Its exact dependency revisions and transfer modes must be pinned and documented.

The first browser milestone is deliberately small:

1. Native desktop window.
2. Servo hosted in that same window.
3. URL entry and navigation.
4. Back, forward, and reload.
5. Loading and navigation error feedback.
6. Pointer, keyboard, wheel, focus, and resize forwarding.
7. Vulkan GPU texture import where supported, with an explicit fallback policy.
8. Flatpak packaging and a reproducible Wayland smoke test.

Extensions, passkeys/WebAuthn, profiles, sync, and advanced privacy controls are later milestones, not prerequisites for the first website load.

## Repository status

This repository has just been initialised. The first engineering task is to bring up the Xilem + Servo path from the upstream integration example, then run the same smoke workload with GPUI. No working browser build or successful runtime test is claimed yet.

See [the architecture notes](docs/architecture.md) and [the implementation plan](docs/implementation-plan.md).

## Development

The target toolchain and dependencies are being established. Until the initial app crate and Flatpak manifest are in place, this repository is a project foundation rather than an installable browser.
