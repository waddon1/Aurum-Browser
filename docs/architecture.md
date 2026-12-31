# Architecture

## Process and ownership

The initial prototype is a single-process desktop application:

- **Window/event loop:** Xilem/Masonry owns the native window and event loop.
- **Browser chrome:** native Rust controls own the address field, navigation controls, loading state, and error presentation.
- **Web engine:** Servo owns document parsing, layout, script execution, networking, and web content rendering.
- **Presentation:** Servo's rendered frame is presented through a host-owned GPU surface. The host must not assume Servo and the UI toolkit share a GPU device or graphics context.

Xilem/Masonry is the selected native UI framework. Keep browser state, navigation commands, and the Servo adapter behind narrow interfaces so future UI changes do not require rewriting browser behavior.

## Rendering and input

The embedder must correctly handle:

- physical viewport dimensions and scale-factor changes;
- pointer coordinates relative to the web-content viewport;
- mouse buttons, pointer exit, wheel deltas, keyboard events, and modifiers;
- focus transitions between browser chrome and web content;
- navigation and page lifecycle notifications;
- asynchronous repaint requests and event-loop wakeups;
- resize and shutdown ordering.

A no-op event-loop waker is not acceptable in the production app if Servo can request work while the UI loop is sleeping.

Prefer native GPU texture sharing/import. CPU readback is a compatibility fallback, not the normal rendering path. The app should expose the selected render path in diagnostic logs and fail clearly if strict GPU mode is requested but unavailable.

## Upstream integration

The starting reference is https://github.com/merely-made/wgpu-graft:

- The Xilem demo demonstrates Servo embedded in a Xilem/Masonry window.
- The grafting crate implements native texture interop and explicit GPU/CPU transfer policies.

Before treating the integration as reproducible, record the exact upstream commit, crate versions, license notices, and any local modifications. Avoid copying only part of a rendering or synchronization protocol. The browser is standardising on Xilem/Masonry; a parallel GPUI implementation is out of scope.

## Performance constraints

- No periodic busy polling when the browser is idle.
- No CPU pixel readback on the normal supported Vulkan path.
- No unnecessary GPU-to-CPU-to-GPU copies.
- Avoid extra rendering layers and continuously animated chrome.
- Keep telemetry and background reporting absent.
- Measure startup, navigation-to-first-content, idle/active CPU and RAM, frame pacing, and input latency.

Performance claims must be based on repeatable measurements against established browsers using the same websites, machine, display scale, GPU backend, and test procedure. Do not claim to be the fastest browser without such evidence.

## Clipboard and browser DNS

On Linux, the native UI clipboard uses a Wayland-aware backend with XWayland fallback. Servo's built-in clipboard backend uses the same Wayland-capable arboard feature. Flatpak must expose the Wayland socket and the X11 socket so that XWayland remains available on compositors without the data-control protocol.

By default, HTTP and HTTPS requests made through Servo's proxy preferences are routed to a loopback-only browser proxy. The proxy resolves destination names using Quad9 DoQ first and DoH3 second, bootstrapping Quad9 with its published resolver IP and authenticating the service name as `dns.quad9.net`. If both encrypted transports fail, the connection fails rather than falling back to plaintext DNS. Set `AURUM_DNS_MODE=system` to opt out and use Servo's normal system resolver/proxy configuration.

This proxy covers the Servo HTTP/HTTPS connector path. It must not be described as complete network-egress isolation: WebRTC, direct UDP, and any networking APIs that bypass Servo's HTTP proxy require separate work and runtime verification.

## Security boundaries

Servo's web content is untrusted. Keep privileged browser UI and content-facing code separated. Do not expose arbitrary native callbacks to web content. Permission prompts, downloads, certificate failures, and external protocol launches must be explicit user-mediated actions before they are considered complete.
