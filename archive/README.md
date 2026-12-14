# Archived ash backend

`cryoxide_vk` was the direct-Vulkan (ash) renderer used by the app until
the Bevy/wgpu pivot. It is **archived**: excluded from the workspace,
not built or tested by `cargo test --workspace`, and not on the runtime
path. The primary renderer is now Bevy (wgpu on Vulkan) in
`crates/cryoxide_app`.

Kept for reference (pipeline/shader/presenter experiments, shadow and
transparent-pass tests). To revive it: re-add it to the workspace
members, fix its extracted-asset test paths (they assume
`crates/cryoxide_vk`), and re-wire `cryoxide_app`.
