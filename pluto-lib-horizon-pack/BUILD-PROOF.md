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
date (UTC): 2026-12-12T09:10:25Z
command: cargo build (in the pluto-lib-horizon-pack source tree)
rustc 1.99.1 (58cf8f9c3 2026-10-13)
binary: rustc
commit-hash: 58cf8f9c35b355199727627d07ae34a4e2846d67
commit-date: 2026-10-13
host: x86_64-unknown-linux-gnu
release: 1.99.1
LLVM version: 23.1.1
cargo: cargo 1.99.1 (5f94df478 2026-08-27)
SDK pin: horizon f1bb66f353cf67f2aa4665293fc75c8d91186fc7, game 26.3 (horizon-mod.toml [native])
dependency path: ../../horizon-sdk-probe/sdk-f1bb66f353cf67f2aa4665293fc75c8d91186fc7/api-source/crates/horizon-mod-api
   Compiling phf_shared v0.11.3
   Compiling serde_core v1.0.230
   Compiling phf_generator v0.11.3
   Compiling phf_codegen v0.11.3
   Compiling unicode_names2_generator v2.0.0
   Compiling unicode_names2 v2.0.0
   Compiling phf v0.11.3
   Compiling zmij v1.0.23
   Compiling memchr v2.8.4
   Compiling itoa v1.0.19
   Compiling serde_json v1.0.157
   Compiling serde v1.0.230
   Compiling libm v0.2.16
   Compiling bytemuck v1.25.2
   Compiling glam v0.30.10
   Compiling horizon-core v0.1.0 (/home/hatch/workspace/horizon-sdk-probe/sdk-f1bb66f353cf67f2aa4665293fc75c8d91186fc7/api-source/crates/horizon-core)
   Compiling horizon-mod-runtime v0.1.0 (/home/hatch/workspace/horizon-sdk-probe/sdk-f1bb66f353cf67f2aa4665293fc75c8d91186fc7/api-source/crates/horizon-mod-runtime)
   Compiling log v0.4.35
   Compiling horizon-mod-vocab v0.1.0 (/home/hatch/workspace/horizon-sdk-probe/sdk-f1bb66f353cf67f2aa4665293fc75c8d91186fc7/api-source/crates/horizon-mod-vocab)
   Compiling horizon-mod-api v0.1.0 (/home/hatch/workspace/horizon-sdk-probe/sdk-f1bb66f353cf67f2aa4665293fc75c8d91186fc7/api-source/crates/horizon-mod-api)
   Compiling pluto-lib-newapi v1.0.0 (/home/hatch/workspace/horizon-newapi-impl/tree)
   Compiling pluto-lib-newapi-pack v1.0.0 (/home/hatch/workspace/horizon-newapi-pack/tree)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1m 48s
exit=0
```

The package built from this tree (`cargo horizon-mod build`) is
`pluto_lib_pack.hmod`, 53,361 bytes, SHA-256
`635e757800ea7caaf7f95ce543fbfc55b700145b9042ab53ed1b7ff4c0426b4e`.
The pinned registry checker (`cargo horizon-mod check <file> --kind
native-mod --key <entry key> --signature <file>`) reports it as
`signature verified`, exit 0.
