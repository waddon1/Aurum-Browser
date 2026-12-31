# Aurum Browser

Aurum Browser is an independent, Linux-first web browser written in Rust. It is a separate project from Ferrum Launcher and does not share its runtime, dependencies, or release pipeline.

## Project goals

- Prioritise responsiveness, low idle overhead, and efficient rendering.
- Use [Servo](https://servo.org/) as the web engine; do not wrap Chromium or reimplement a browser engine.
- Build browser chrome as a native Rust UI.
- Use Xilem/Masonry as the native browser UI framework.
- Target Wayland first, with Vulkan/GPU rendering preferred.
- Distribute through Flatpak only.
- Keep telemetry out of the project.

## Current technical direction

The implementation adopts the Xilem/Masonry Servo embedding path from [wgpu-graft](https://github.com/merely-made/wgpu-graft), including its GPU texture interop approach. GPUI is not part of the selected browser architecture. Upstream code is retained with its applicable license and attribution. Exact source revisions and local modifications must be pinned before the dependency set is considered reproducible.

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

## Clipboard and encrypted DNS

The Linux clipboard backend enables Wayland data-control and retains XWayland as a compatibility fallback. The Flatpak manifest therefore exposes both Wayland and X11 sockets; the X11 socket is used only when the Wayland clipboard protocol is unavailable.

Quad9 is the default browser DNS provider. Aurum resolves destinations over DNS-over-QUIC (DoQ) first and retries with DNS-over-HTTP/3 (DoH3) if DoQ fails. It does not silently fall back to plaintext DNS. The browser-scoped proxy handles Servo HTTP and HTTPS traffic; this is not yet a claim that every non-HTTP networking path (for example WebRTC or direct UDP) is forced through encrypted DNS.

To opt out and use Servo's normal system DNS/proxy configuration, launch with:

```sh
AURUM_DNS_MODE=system flatpak run io.github.waddon1.AurumBrowser
```

## Repository status

The Xilem + Servo prototype now passes the repository's CI formatting, browser-crate compilation, and support-crate test checks. This verifies compilation only; a real interactive Wayland runtime test has not yet been completed.

See [the architecture notes](docs/architecture.md) and [the implementation plan](docs/implementation-plan.md).

## Development

The Rust workspace and initial native Xilem + Servo prototype are in place. An initial Flatpak preview manifest and CI bundle pipeline are being added so the application can be installed for early runtime testing.

The CI preview packages a release binary built by CI on Ubuntu into the Freedesktop 26.08 runtime. It is an installable development bundle, not a Flathub-ready source build. Wayland rendering, GPU texture import, input routing, and actual browser operation still require runtime validation. The `Publish Flatpak repository` workflow also publishes an OSTree repository to GitHub Pages after changes reach `main`, allowing installed copies to receive later updates through Flatpak.

To build locally, install Rust 1.101.0, Flatpak, and flatpak-builder, then run:

```sh
bash scripts/build-flatpak.sh
```

The resulting `AurumBrowser.flatpak` can be installed with:

```sh
flatpak install --user ./AurumBrowser.flatpak
```

The build script resolves and writes `Cargo.lock` when it is absent. Commit the generated lockfile and regenerate a Flatpak Cargo source manifest before pursuing Flathub source-build submission.
