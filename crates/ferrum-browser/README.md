# Ferrum Browser prototype

This crate is the initial Xilem/Masonry + Servo embedding prototype. It is adapted from the Xilem Servo demo in https://github.com/merely-made/wgpu-graft.

Run it with:

```sh
cargo run -p ferrum-browser -- https://example.com
```

The prototype currently provides a native window, URL field, Go action, Servo web content, event forwarding, resize handling, and GPU-import-first rendering with an explicit CPU readback fallback.

It is not yet a complete browser: back/forward/reload controls, production event-loop wakeups, permission/download handling, Flatpak packaging, and end-to-end Wayland validation remain outstanding.
