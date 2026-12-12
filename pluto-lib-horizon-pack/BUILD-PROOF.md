# Build proof — pluto_lib_pack 1.0.0 (rebuilt 2026-12-12, launcher-form manifest)

Exact-SDK build proof for the PlutoLib Native Pack (`pluto_lib_pack`)
1.0.0, for the package rebuilt after the registry review of the whole
PlutoLib set: its `Cargo.toml` had named the SDK by a local probe path
(refused by the launcher with `E_SDK_SOURCE`), carried a `[workspace]`
table (refused by the launcher's staged-manifest validation) and
defined the core dependency in `Cargo.toml` (refused as a
`CargoConflict` — the launcher adds that edge itself). The manifest
now names the fetched SDK (`.horizon/sdk/api/crates/horizon-mod-api`),
has no `[workspace]` table and no Cargo.toml mod-dependency entry; no
source code changed. This proof replaces the previous one, which
covered the earlier package (SHA-256 `635e7578…`).

The rebuilt package: `pluto_lib_pack.hmod`, 53,759 bytes, SHA-256
`6dbfba7539351328604fb009c37e987b3a499d66888a76f9d62ec59528af37a1`,
signed with the minisign key registered in the registry entry
(`minisign -V`: verified). Made for Horizon build
`f1bb66f353cf67f2aa4665293fc75c8d91186fc7`, game 26.3.

## 1. Full cargo build of this source tree against the pinned SDK

`cargo build` in this tree (rustc 1.99.1, host
x86_64-unknown-linux-gnu), the SDK named by the tree's own
`.horizon/sdk/` fetch of the pinned build:

```text
   Compiling pluto-lib-newapi-pack v1.0.0 (pluto-lib-horizon-pack source tree)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1m 02s
cargo build exit=0
```

## 2. The shipped package in the launcher's staged arrangement

The shipped `pluto_lib_pack.hmod`, unpacked into a clean directory
beside the shipped `pluto_lib` package (the rebuilt core of PR
#2002), with the one Cargo edge the launcher itself adds at staging
for the `horizon-mod.toml` dependency declaration, passes
`cargo horizon-mod check` (host + wasm32):

```text
    Checking pluto-lib-newapi v1.0.0 (…/pluto_lib)
    Checking pluto-lib-newapi-pack v1.0.0 (…/pluto_lib_pack)
PlutoLib Native Pack is made for exactly one build (f1bb66f); it has no uses table.
exit=0
```

(In the staged copies only, the core sibling names the single shared
SDK copy by absolute path: cargo locks two private `.horizon/sdk`
copies of the same crates as a collision, while the launcher removes
the SDK entries from staged manifests and supplies its own SDK graph —
`registry_generate::rewrite_dependencies`. The shipped packages
themselves carry the `.horizon/sdk/...` spelling untouched.)

## 3. Registry check of the shipped file

```text
cargo horizon-mod check pluto_lib_pack.hmod --key <entry key> --signature pluto_lib_pack.hmod.minisig --json
{"ok": true, "signed": true, "sha256": "6dbfba7539351328604fb009c37e987b3a499d66888a76f9d62ec59528af37a1", "size": 53759, "version": "1.0.0"}
```
