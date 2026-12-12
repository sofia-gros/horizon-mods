# Build proof — pluto_lib_pack 1.0.0

Exact-SDK build proof for the PlutoLib Native Pack (`pluto_lib_pack`)
1.0.0, as the registry's review asks for (a native mod's build proof:
the crate compiled against the exact signed SDK it is made for —
Horizon build `f1bb66f353cf67f2aa4665293fc75c8d91186fc7`, game 26.3 —
not only a package check).

The build below was run on the source tree this folder publishes,
after the tree gained its `LICENSE` file (the package now carries it).
`cargo build` compiled both the pack crate and the PlutoLib core it
links against the pinned SDK's `horizon-mod-api`
(`sdk-f1bb66f353cf67f2aa4665293fc75c8d91186fc7/api-source/crates/horizon-mod-api`)
and finished successfully.

```text
=== exact-SDK build proof: pluto_lib_pack 1.0.0 (pluto-lib-newapi-pack) ===
date (UTC): 2026-12-12T09:00:21Z
command: cargo build (in the pluto-lib-horizon-pack source tree)
rustc 1.100.1 (20ddd0171 2026-11-25)
binary: rustc
commit-hash: 20ddd01716a87c0fcf06ae4752d85a4abc15bcdf
commit-date: 2026-11-25
host: x86_64-unknown-linux-gnu
release: 1.100.1
LLVM version: 23.1.5
cargo: cargo 1.100.1 (3acc79c0c 2026-11-05)
SDK pin: horizon f1bb66f353cf67f2aa4665293fc75c8d91186fc7, game 26.3 (horizon-mod.toml [native])
dependency path: ../../horizon-sdk-probe/sdk-f1bb66f353cf67f2aa4665293fc75c8d91186fc7/api-source/crates/horizon-mod-api
   Compiling pluto-lib-newapi v1.0.0 (/home/hatch/workspace/horizon-newapi-impl/tree)
   Compiling pluto-lib-newapi-pack v1.0.0 (/home/hatch/workspace/horizon-newapi-pack/tree)
warning: unused dependency `pluto-lib-newapi`
  --> Cargo.toml:21:1
   |
21 | pluto-lib-newapi = { path = "../../horizon-newapi-impl/tree" }
   | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |
   = note: `cargo::unused_dependencies` is set to `warn` by default
help: consider removing the dependency on `pluto-lib-newapi`
warning: `pluto-lib-newapi-pack` (manifest) generated 1 warning
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 33.26s
exit=0
```

The package built from this tree (`cargo horizon-mod build`) is
`pluto_lib_pack.hmod`, 53,361 bytes, SHA-256
`635e757800ea7caaf7f95ce543fbfc55b700145b9042ab53ed1b7ff4c0426b4e`.
The pinned registry checker (`cargo horizon-mod check <file> --kind
native-mod --key <entry key> --signature <file>`) reports it as
`signature verified`, exit 0.
