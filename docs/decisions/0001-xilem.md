# Decision 0001: Xilem/Masonry for browser chrome

- **Status:** Accepted
- **Date:** 2026-12-30

## Context

Ferrum Browser needs a native Rust UI that can host Servo in the same window, present Servo's GPU-rendered output efficiently, forward input and resize events correctly, and remain idle without busy polling. Maintaining multiple UI-framework implementations would divide a small project's engineering and testing effort.

## Decision

Use **Xilem with Masonry** as the browser's native UI framework. Use Servo as the web engine and the existing wgpu-graft Xilem integration as the starting point for external-surface presentation and GPU interop. Do not develop a parallel GPUI implementation.

## Rationale

- There is an existing Servo + Xilem embedding path to build on.
- Xilem/Masonry provides the native Rust UI and winit event-loop integration required by the project.
- The existing external-layer path is designed to present imported GPU textures without routine CPU readback when supported.
- A single selected framework reduces duplicated integration work and keeps effort focused on correctness and runtime validation.

## Consequences and conditions

- The current CI success establishes formatting, compile checking, and support-crate tests only. It does not establish that the browser runs correctly.
- GPU import must be verified on supported Wayland/Vulkan systems; CPU readback remains an explicit compatibility fallback, not the target fast path.
- Focus routing, event delivery, frame lifetime/synchronization, idle behavior, resize, and shutdown require runtime tests.
- Revisit this decision only if Xilem cannot meet the project's functional or maintenance requirements after reasonable engineering effort.
- GPUI-specific code and dependencies are not part of the planned product.
