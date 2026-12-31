# Aurum Browser prototype

This crate contains the initial Xilem/Masonry + Servo embedding prototype, adapted from the Xilem Servo demo in https://github.com/merely-made/wgpu-graft.

Run it with:

```sh
cargo run -p aurum-browser -- https://example.com
```

The prototype currently provides a native window, URL entry and Go action, Back/Forward/Reload navigation, Servo web content, pointer and keyboard event forwarding, wheel input, focus handling, resize handling, event-loop wakeups, and GPU-import-first rendering with an explicit CPU readback fallback.

It remains an early browser prototype. Download and permission handling, robust navigation/loading feedback, full keyboard and pointer edge-case handling, and end-to-end Wayland/Flatpak validation remain outstanding.
