# Third-party notices

Audited binary dependency notices for the Modn release files (v0.11.0,
target `x86_64-unknown-linux-gnu`, generated from `Cargo.lock` by
`.github/scripts/generate_desktop_notices.py`).

- **Audited Linux non-dev crate count:** 614
- **Scope:** Every direct, transitive, and build-time Rust crate linked or
  executed when building `modn-desktop` and `modn` for Linux (`x86_64-unknown-linux-gnu`).
- **Note on WebKitGTK:** `modn-desktop` loads the GTK 3 and WebKitGTK libraries
  installed on the system. The release files do not contain these libraries.

## License-family summary

| License expression | Crates |
| --- | ---: |
| `(MIT OR Apache-2.0) AND Unicode-3.0` | 1 |
| `0BSD OR MIT OR Apache-2.0` | 1 |
| `Apache-2.0` | 8 |
| `Apache-2.0 / MIT` | 1 |
| `Apache-2.0 AND ISC` | 1 |
| `Apache-2.0 AND MIT` | 1 |
| `Apache-2.0 OR BSL-1.0` | 1 |
| `Apache-2.0 OR GPL-2.0-only` | 1 |
| `Apache-2.0 OR ISC OR MIT` | 3 |
| `Apache-2.0 OR MIT` | 72 |
| `Apache-2.0 WITH LLVM-exception` | 1 |
| `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | 2 |
| `Apache-2.0/MIT` | 5 |
| `BSD-2-Clause` | 1 |
| `BSD-2-Clause OR Apache-2.0 OR MIT` | 2 |
| `BSD-3-Clause` | 6 |
| `BSD-3-Clause AND MIT` | 1 |
| `BSD-3-Clause OR MIT OR Apache-2.0` | 2 |
| `BSD-3-Clause/MIT` | 1 |
| `CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception` | 1 |
| `CC0-1.0 OR MIT-0 OR Apache-2.0` | 2 |
| `CDLA-Permissive-2.0` | 2 |
| `ISC` | 3 |
| `MIT` | 151 |
| `MIT OR Apache-2.0` | 281 |
| `MIT OR Apache-2.0 OR Zlib` | 3 |
| `MIT OR Zlib OR Apache-2.0` | 2 |
| `MIT/Apache-2.0` | 20 |
| `MPL-2.0` | 9 |
| `Unicode-3.0` | 18 |
| `Unlicense OR MIT` | 5 |
| `Unlicense/MIT` | 2 |
| `Zlib` | 3 |
| `Zlib OR Apache-2.0 OR MIT` | 1 |

## MPL-2.0 source code availability

Under Section 3.2(a) of the Mozilla Public License Version 2.0, recipients of
Modn in executable form may obtain the Source Code Form of the
following unmodified MPL-2.0 crates from their upstream repositories:

| Crate | Version | Upstream repository |
| --- | --- | --- |
| `cssparser` | `0.37.0` | https://github.com/servo/rust-cssparser |
| `cssparser-color` | `0.5.0` | https://github.com/servo/rust-cssparser |
| `cssparser-macros` | `0.7.1` | https://github.com/servo/rust-cssparser |
| `dtoa-short` | `0.3.5` | https://github.com/upsuper/dtoa-short |
| `lightningcss` | `1.0.0-alpha.72` | https://github.com/parcel-bundler/lightningcss |
| `lightningcss-derive` | `1.0.0-alpha.43` | https://github.com/parcel-bundler/lightningcss |
| `option-ext` | `0.2.0` | https://github.com/soc/option-ext.git |
| `parcel_selectors` | `0.28.3` | https://github.com/parcel-bundler/lightningcss |
| `selectors` | `0.38.0` | https://github.com/servo/stylo |

## All audited Linux dependencies (614 crates)

| Crate | Version | License | Source |
| --- | --- | --- | --- |
| `adler2` | `2.0.1` | `0BSD OR MIT OR Apache-2.0` | https://github.com/oyvindln/adler2 |
| `aead` | `0.5.2` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `aes` | `0.8.4` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/block-ciphers |
| `aes` | `0.9.4` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/block-ciphers |
| `aes-gcm` | `0.10.3` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/AEADs |
| `ahash` | `0.8.12` | `MIT OR Apache-2.0` | https://github.com/tkaitchuck/ahash |
| `aho-corasick` | `1.1.5` | `Unlicense OR MIT` | https://github.com/BurntSushi/aho-corasick |
| `alloc-no-stdlib` | `3.0.0` | `BSD-3-Clause` | https://github.com/dropbox/rust-alloc-no-stdlib |
| `alloc-stdlib` | `0.3.0` | `BSD-3-Clause` | https://github.com/dropbox/rust-alloc-no-stdlib |
| `anstream` | `1.0.0` | `MIT OR Apache-2.0` | https://github.com/rust-cli/anstyle.git |
| `anstyle` | `1.0.14` | `MIT OR Apache-2.0` | https://github.com/rust-cli/anstyle.git |
| `anstyle-parse` | `1.0.0` | `MIT OR Apache-2.0` | https://github.com/rust-cli/anstyle.git |
| `anstyle-query` | `1.1.5` | `MIT OR Apache-2.0` | https://github.com/rust-cli/anstyle.git |
| `anyhow` | `1.0.104` | `MIT OR Apache-2.0` | https://github.com/dtolnay/anyhow |
| `arc-swap` | `1.9.5` | `MIT OR Apache-2.0` | https://github.com/vorner/arc-swap |
| `arrayvec` | `0.7.8` | `MIT OR Apache-2.0` | https://github.com/bluss/arrayvec |
| `asn1-rs` | `0.7.2` | `MIT OR Apache-2.0` | https://github.com/rusticata/asn1-rs.git |
| `asn1-rs-derive` | `0.6.0` | `MIT OR Apache-2.0` | https://github.com/rusticata/asn1-rs.git |
| `asn1-rs-impl` | `0.2.0` | `MIT/Apache-2.0` | https://github.com/rusticata/asn1-rs.git |
| `async-broadcast` | `0.7.2` | `MIT OR Apache-2.0` | https://github.com/smol-rs/async-broadcast |
| `async-channel` | `2.5.0` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-channel |
| `async-compat` | `0.2.7` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-compat |
| `async-executor` | `1.14.1` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-executor |
| `async-io` | `2.6.0` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-io |
| `async-lock` | `3.5.0` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-lock |
| `async-process` | `2.5.0` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-process |
| `async-recursion` | `1.2.0` | `MIT OR Apache-2.0` | https://github.com/dcchut/async-recursion |
| `async-signal` | `0.2.14` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-signal |
| `async-task` | `4.7.1` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-task |
| `async-trait` | `0.1.92` | `MIT OR Apache-2.0` | https://github.com/dtolnay/async-trait |
| `atk` | `0.18.2` | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `atk-sys` | `0.18.2` | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `atomic-waker` | `1.1.2` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/atomic-waker |
| `autocfg` | `1.5.1` | `Apache-2.0 OR MIT` | https://github.com/cuviper/autocfg |
| `backon` | `1.6.0` | `Apache-2.0` | https://github.com/Xuanwo/backon |
| `bao-tree` | `0.17.0` | `MIT OR Apache-2.0` | https://github.com/n0-computer/bao-tree |
| `base16ct` | `1.0.0` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/formats |
| `base32` | `0.5.1` | `MIT OR Apache-2.0` | https://github.com/andreasots/base32 |
| `base64` | `0.22.1` | `MIT OR Apache-2.0` | https://github.com/marshallpierce/rust-base64 |
| `base64` | `0.23.1` | `MIT OR Apache-2.0` | https://github.com/marshallpierce/rust-base64 |
| `base64ct` | `1.8.3` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/formats |
| `binary-merge` | `0.1.2` | `MIT OR Apache-2.0` | https://github.com/rklaehn/binary-merge |
| `bit-set` | `0.8.0` | `Apache-2.0 OR MIT` | https://github.com/contain-rs/bit-set |
| `bit-vec` | `0.8.0` | `Apache-2.0 OR MIT` | https://github.com/contain-rs/bit-vec |
| `bit-vec` | `0.9.1` | `Apache-2.0 OR MIT` | https://github.com/contain-rs/bit-vec |
| `bitflags` | `1.3.2` | `MIT/Apache-2.0` | https://github.com/bitflags/bitflags |
| `bitflags` | `2.13.2` | `MIT OR Apache-2.0` | https://github.com/bitflags/bitflags |
| `blake3` | `1.8.7` | `CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception` | https://github.com/BLAKE3-team/BLAKE3 |
| `block-buffer` | `0.10.4` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `block-buffer` | `0.12.1` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `block-padding` | `0.4.2` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `blocking` | `1.7.0` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/blocking |
| `brotli` | `9.1.1` | `BSD-3-Clause AND MIT` | https://github.com/dropbox/rust-brotli |
| `brotli-decompressor` | `6.3.1` | `BSD-3-Clause/MIT` | https://github.com/dropbox/rust-brotli-decompressor |
| `bs58` | `0.5.1` | `MIT/Apache-2.0` | https://github.com/Nullus157/bs58-rs |
| `bstr` | `1.13.1` | `MIT OR Apache-2.0` | https://github.com/BurntSushi/bstr |
| `bumpalo` | `3.20.3` | `MIT OR Apache-2.0` | https://github.com/fitzgen/bumpalo |
| `byteorder` | `1.5.0` | `Unlicense OR MIT` | https://github.com/BurntSushi/byteorder |
| `bytes` | `1.12.1` | `MIT` | https://github.com/tokio-rs/bytes |
| `cairo-rs` | `0.18.5` | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `cairo-sys-rs` | `0.18.2` | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `camino` | `1.2.6` | `MIT OR Apache-2.0` | https://github.com/camino-rs/camino |
| `cargo-platform` | `0.1.9` | `MIT OR Apache-2.0` | https://github.com/rust-lang/cargo |
| `cargo_metadata` | `0.19.2` | `MIT` | https://github.com/oli-obk/cargo_metadata |
| `cargo_toml` | `1.0.1` | `Apache-2.0 OR MIT` | https://gitlab.com/lib.rs/cargo_toml |
| `cbc` | `0.2.1` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/block-modes |
| `cc` | `1.10.0` | `MIT OR Apache-2.0` | https://github.com/rust-lang/cc-rs |
| `cfb` | `0.14.0` | `MIT` | https://github.com/mdsteele/rust-cfb |
| `cfg-expr` | `0.15.8` | `MIT OR Apache-2.0` | https://github.com/EmbarkStudios/cfg-expr |
| `cfg-if` | `1.0.5` | `MIT OR Apache-2.0` | https://github.com/rust-lang/cfg-if |
| `cfg_aliases` | `0.2.2` | `MIT` | https://github.com/katharostech/cfg_aliases |
| `chacha20` | `0.10.2` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/stream-ciphers |
| `chrono` | `0.4.45` | `MIT OR Apache-2.0` | https://github.com/chronotope/chrono |
| `cipher` | `0.4.4` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `cipher` | `0.5.2` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `clap` | `4.6.7` | `MIT OR Apache-2.0` | https://github.com/clap-rs/clap |
| `clap_builder` | `4.6.7` | `MIT OR Apache-2.0` | https://github.com/clap-rs/clap |
| `clap_derive` | `4.6.7` | `MIT OR Apache-2.0` | https://github.com/clap-rs/clap |
| `clap_lex` | `1.1.1` | `MIT OR Apache-2.0` | https://github.com/clap-rs/clap |
| `cmov` | `0.5.4` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/utils |
| `cobs` | `0.3.0` | `MIT OR Apache-2.0` | https://github.com/jamesmunns/cobs.rs |
| `colorchoice` | `1.0.5` | `MIT OR Apache-2.0` | https://github.com/rust-cli/anstyle.git |
| `concurrent-queue` | `2.5.0` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/concurrent-queue |
| `const-oid` | `0.10.2` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/formats |
| `const-str` | `1.1.0` | `MIT` | https://github.com/Nugine/const-str |
| `constant_time_eq` | `0.4.2` | `CC0-1.0 OR MIT-0 OR Apache-2.0` | https://github.com/cesarb/constant_time_eq |
| `convert_case` | `0.10.0` | `MIT` | https://github.com/rutrum/convert-case |
| `convert_case` | `0.6.0` | `MIT` | https://github.com/rutrum/convert-case |
| `cookie` | `0.18.2` | `MIT OR Apache-2.0` | https://github.com/SergioBenitez/cookie-rs |
| `cordyceps` | `0.3.5` | `MIT` | https://github.com/hawkw/mycelium |
| `cpubits` | `0.1.1` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `cpufeatures` | `0.2.17` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `cpufeatures` | `0.3.1` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `crc` | `3.4.0` | `MIT OR Apache-2.0` | https://github.com/mrhooray/crc-rs.git |
| `crc-catalog` | `2.5.0` | `MIT OR Apache-2.0` | https://github.com/akhilles/crc-catalog.git |
| `crc32fast` | `1.5.3` | `MIT OR Apache-2.0` | https://github.com/srijs/rust-crc32fast |
| `crossbeam-channel` | `0.5.17` | `MIT OR Apache-2.0` | https://github.com/crossbeam-rs/crossbeam |
| `crossbeam-utils` | `0.8.23` | `MIT OR Apache-2.0` | https://github.com/crossbeam-rs/crossbeam |
| `crypto-common` | `0.1.7` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `crypto-common` | `0.2.2` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `cssparser` | `0.37.0` | `MPL-2.0` | https://github.com/servo/rust-cssparser |
| `cssparser-color` | `0.5.0` | `MPL-2.0` | https://github.com/servo/rust-cssparser |
| `cssparser-macros` | `0.7.1` | `MPL-2.0` | https://github.com/servo/rust-cssparser |
| `ct-codecs` | `1.1.8` | `MIT` | https://github.com/jedisct1/rust-ct-codecs |
| `ctor` | `1.0.13` | `Apache-2.0 OR MIT` | https://github.com/mmastrac/linktime |
| `ctr` | `0.9.2` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/block-modes |
| `ctrlc` | `3.5.3` | `MIT/Apache-2.0` | https://github.com/Detegr/rust-ctrlc.git |
| `ctutils` | `0.4.8` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/utils |
| `curve25519-dalek` | `5.1.0` | `BSD-3-Clause` | https://github.com/dalek-cryptography/curve25519-dalek/tree/main/curve25519-dalek |
| `curve25519-dalek-derive` | `0.1.1` | `MIT/Apache-2.0` | https://github.com/dalek-cryptography/curve25519-dalek |
| `darling` | `0.24.1` | `MIT` | https://github.com/TedDriggs/darling |
| `darling_core` | `0.24.1` | `MIT` | https://github.com/TedDriggs/darling |
| `darling_macro` | `0.24.1` | `MIT` | https://github.com/TedDriggs/darling |
| `data-encoding` | `2.11.1` | `MIT` | https://github.com/ia0/data-encoding |
| `data-encoding-macro` | `0.1.21` | `MIT` | https://github.com/ia0/data-encoding |
| `data-encoding-macro-internal` | `0.1.19` | `MIT` | https://github.com/ia0/data-encoding |
| `dbus` | `0.9.12` | `Apache-2.0/MIT` | https://github.com/diwic/dbus-rs |
| `der` | `0.8.3` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/formats |
| `der-parser` | `10.0.0` | `MIT OR Apache-2.0` | https://github.com/rusticata/der-parser.git |
| `deranged` | `0.5.9` | `MIT OR Apache-2.0` | https://github.com/jhpratt/deranged |
| `derive_more` | `2.1.1` | `MIT` | https://github.com/JelteF/derive_more |
| `derive_more-impl` | `2.1.1` | `MIT` | https://github.com/JelteF/derive_more |
| `diatomic-waker` | `0.2.3` | `MIT OR Apache-2.0` | https://github.com/asynchronics/diatomic-waker |
| `digest` | `0.10.7` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `digest` | `0.11.3` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `dirs` | `7.0.0` | `MIT OR Apache-2.0` | https://codeberg.org/dirs/dirs-rs |
| `dirs-sys` | `0.5.0` | `MIT OR Apache-2.0` | https://github.com/dirs-dev/dirs-sys-rs |
| `displaydoc` | `0.2.7` | `MIT OR Apache-2.0` | https://github.com/yaahc/displaydoc |
| `dlopen2` | `0.8.2` | `MIT` | https://github.com/OpenByteDev/dlopen2 |
| `dlopen2_derive` | `0.4.3` | `MIT` | https://github.com/OpenByteDev/dlopen2 |
| `document-features` | `0.2.12` | `MIT OR Apache-2.0` | https://github.com/slint-ui/document-features |
| `dom_query` | `0.28.0` | `MIT` | https://github.com/niklak/dom_query |
| `dpi` | `0.1.2` | `Apache-2.0 AND MIT` | https://github.com/rust-windowing/winit |
| `dtoa` | `1.0.11` | `MIT OR Apache-2.0` | https://github.com/dtolnay/dtoa |
| `dtoa-short` | `0.3.5` | `MPL-2.0` | https://github.com/upsuper/dtoa-short |
| `dunce` | `1.0.5` | `CC0-1.0 OR MIT-0 OR Apache-2.0` | https://gitlab.com/kornelski/dunce |
| `dyn-clone` | `1.0.20` | `MIT OR Apache-2.0` | https://github.com/dtolnay/dyn-clone |
| `ed25519` | `3.0.0` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/signatures |
| `ed25519-dalek` | `3.0.0` | `BSD-3-Clause` | https://github.com/dalek-cryptography/curve25519-dalek/tree/main/ed25519-dalek |
| `either` | `1.19.0` | `MIT OR Apache-2.0` | https://github.com/rayon-rs/either |
| `embed-resource` | `3.0.12` | `MIT` | https://github.com/nabijaczleweli/rust-embed-resource |
| `embedded-io` | `0.4.0` | `MIT OR Apache-2.0` | https://github.com/embassy-rs/embedded-io |
| `embedded-io` | `0.6.1` | `MIT OR Apache-2.0` | https://github.com/rust-embedded/embedded-hal |
| `endi` | `1.1.1` | `MIT` | https://github.com/zeenix/endi |
| `enum-assoc` | `1.4.2` | `MIT OR Apache-2.0` | https://github.com/Eolu/enum-assoc |
| `enumflags2` | `0.7.12` | `MIT OR Apache-2.0` | https://github.com/meithecatte/enumflags2 |
| `enumflags2_derive` | `0.7.12` | `MIT OR Apache-2.0` | https://github.com/meithecatte/enumflags2 |
| `equivalent` | `1.0.3` | `Apache-2.0 OR MIT` | https://github.com/indexmap-rs/equivalent |
| `erased-serde` | `0.4.11` | `MIT OR Apache-2.0` | https://github.com/dtolnay/erased-serde |
| `errno` | `0.3.14` | `MIT OR Apache-2.0` | https://github.com/lambda-fairy/rust-errno |
| `event-listener` | `5.4.2` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/event-listener |
| `event-listener-strategy` | `0.5.4` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/event-listener-strategy |
| `fallible-iterator` | `0.3.0` | `MIT/Apache-2.0` | https://github.com/sfackler/rust-fallible-iterator |
| `fallible-streaming-iterator` | `0.1.9` | `MIT/Apache-2.0` | https://github.com/sfackler/fallible-streaming-iterator |
| `fastbloom` | `0.17.0` | `MIT OR Apache-2.0` | https://github.com/tomtomwombat/fastbloom/ |
| `fastrand` | `2.5.0` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/fastrand |
| `fdeflate` | `0.3.7` | `MIT OR Apache-2.0` | https://github.com/image-rs/fdeflate |
| `field-offset` | `0.3.6` | `MIT OR Apache-2.0` | https://github.com/Diggsey/rust-field-offset |
| `filetime` | `0.2.30` | `MIT/Apache-2.0` | https://github.com/alexcrichton/filetime |
| `find-msvc-tools` | `0.1.15` | `MIT OR Apache-2.0` | https://github.com/rust-lang/cc-rs |
| `fixedbitset` | `0.5.9` | `MIT OR Apache-2.0` | https://github.com/petgraph/fixedbitset |
| `flate2` | `1.1.10` | `MIT OR Apache-2.0` | https://github.com/rust-lang/flate2-rs |
| `flume` | `0.12.0` | `Apache-2.0/MIT` | https://github.com/zesterer/flume |
| `fnv` | `1.0.7` | `Apache-2.0 / MIT` | https://github.com/servo/rust-fnv |
| `foldhash` | `0.2.0` | `Zlib` | https://github.com/orlp/foldhash |
| `form_urlencoded` | `1.2.2` | `MIT OR Apache-2.0` | https://github.com/servo/rust-url |
| `fs2` | `0.4.3` | `MIT/Apache-2.0` | https://github.com/danburkert/fs2-rs |
| `futures` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-buffered` | `0.2.14` | `MIT` | https://github.com/conradludgate/futures-buffered |
| `futures-channel` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-core` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-executor` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-io` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-lite` | `2.6.1` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/futures-lite |
| `futures-macro` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-sink` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-task` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-util` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `gdk` | `0.18.2` | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `gdk-pixbuf` | `0.18.5` | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `gdk-pixbuf-sys` | `0.18.0` | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `gdk-sys` | `0.18.2` | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `gdkwayland-sys` | `0.18.2` | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `gdkx11` | `0.18.2` | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `gdkx11-sys` | `0.18.2` | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `genawaiter` | `0.99.1` | `MIT` | https://github.com/whatisaphone/genawaiter |
| `genawaiter-macro` | `0.99.1` | `MIT/Apache-2.0` | https://github.com/whatisaphone/genawaiter |
| `genawaiter-proc-macro` | `0.99.1` | `MIT/Apache-2.0` | https://github.com/whatisaphone/genawaiter |
| `generic-array` | `0.14.7` | `MIT` | https://github.com/fizyk20/generic-array.git |
| `getrandom` | `0.2.17` | `MIT OR Apache-2.0` | https://github.com/rust-random/getrandom |
| `getrandom` | `0.3.4` | `MIT OR Apache-2.0` | https://github.com/rust-random/getrandom |
| `getrandom` | `0.4.3` | `MIT OR Apache-2.0` | https://github.com/rust-random/getrandom |
| `ghash` | `0.5.1` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/universal-hashes |
| `gio` | `0.18.4` | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `gio-sys` | `0.18.1` | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `glib` | `0.18.5` | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `glib-macros` | `0.18.5` | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `glib-sys` | `0.18.1` | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `glob` | `0.3.4` | `MIT OR Apache-2.0` | https://github.com/rust-lang/glob |
| `gobject-sys` | `0.18.0` | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `gtk` | `0.18.2` | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `gtk-sys` | `0.18.2` | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `gtk3-macros` | `0.18.2` | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `h2` | `0.4.21` | `MIT` | https://github.com/hyperium/h2 |
| `hash32` | `0.2.1` | `MIT OR Apache-2.0` | https://github.com/japaric/hash32 |
| `hashbrown` | `0.12.3` | `MIT OR Apache-2.0` | https://github.com/rust-lang/hashbrown |
| `hashbrown` | `0.14.5` | `MIT OR Apache-2.0` | https://github.com/rust-lang/hashbrown |
| `hashbrown` | `0.17.1` | `MIT OR Apache-2.0` | https://github.com/rust-lang/hashbrown |
| `hashlink` | `0.9.1` | `MIT OR Apache-2.0` | https://github.com/kyren/hashlink |
| `heapless` | `0.7.17` | `MIT OR Apache-2.0` | https://github.com/japaric/heapless |
| `heck` | `0.4.1` | `MIT OR Apache-2.0` | https://github.com/withoutboats/heck |
| `heck` | `0.5.0` | `MIT OR Apache-2.0` | https://github.com/withoutboats/heck |
| `hex` | `0.4.3` | `MIT OR Apache-2.0` | https://github.com/KokaKiwi/rust-hex |
| `hkdf` | `0.13.0` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/KDFs/ |
| `hmac` | `0.12.1` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/MACs |
| `hmac` | `0.13.0` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/MACs |
| `html5ever` | `0.39.0` | `MIT OR Apache-2.0` | https://github.com/servo/html5ever |
| `http` | `1.5.0` | `MIT OR Apache-2.0` | https://github.com/hyperium/http |
| `http-body` | `1.1.0` | `MIT` | https://github.com/hyperium/http-body |
| `http-body-util` | `0.1.5` | `MIT` | https://github.com/hyperium/http-body |
| `httparse` | `1.10.1` | `MIT OR Apache-2.0` | https://github.com/seanmonstar/httparse |
| `httpdate` | `1.0.3` | `MIT OR Apache-2.0` | https://github.com/pyfisch/httpdate |
| `hybrid-array` | `0.4.15` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/hybrid-array |
| `hyper` | `1.12.0` | `MIT` | https://github.com/hyperium/hyper |
| `hyper-rustls` | `0.27.10` | `Apache-2.0 OR ISC OR MIT` | https://github.com/rustls/hyper-rustls |
| `hyper-util` | `0.1.21` | `MIT` | https://github.com/hyperium/hyper-util |
| `iana-time-zone` | `0.1.65` | `MIT OR Apache-2.0` | https://github.com/strawlab/iana-time-zone |
| `ico` | `0.6.0` | `MIT` | https://github.com/mdsteele/rust-ico |
| `icu_collections` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_locale_core` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_normalizer` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_normalizer_data` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_properties` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_properties_data` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_provider` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `ident_case` | `1.0.1` | `MIT/Apache-2.0` | https://github.com/TedDriggs/ident_case |
| `identity-hash` | `0.1.0` | `Apache-2.0 OR MIT` | https://github.com/offsetting/identity-hash |
| `idna` | `1.1.0` | `MIT OR Apache-2.0` | https://github.com/servo/rust-url/ |
| `idna_adapter` | `1.2.2` | `Apache-2.0 OR MIT` | https://github.com/hsivonen/idna_adapter |
| `igd-next` | `0.18.0` | `MIT` | https://github.com/dariusc93/rust-igd |
| `indexmap` | `1.9.3` | `Apache-2.0 OR MIT` | https://github.com/bluss/indexmap |
| `indexmap` | `2.14.2` | `Apache-2.0 OR MIT` | https://github.com/indexmap-rs/indexmap |
| `infer` | `0.22.0` | `MIT` | https://github.com/bojand/infer |
| `inout` | `0.1.4` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `inout` | `0.2.6` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `inplace-vec-builder` | `0.1.1` | `MIT OR Apache-2.0` | https://github.com/rklaehn/inplace-vec-builder |
| `ipnet` | `2.12.2` | `MIT OR Apache-2.0` | https://github.com/krisprice/ipnet |
| `iroh` | `1.5.0` | `MIT OR Apache-2.0` | https://github.com/n0-computer/iroh |
| `iroh-base` | `1.5.0` | `MIT OR Apache-2.0` | https://github.com/n0-computer/iroh |
| `iroh-blobs` | `0.105.0` | `MIT OR Apache-2.0` | https://github.com/n0-computer/iroh-blobs |
| `iroh-dns` | `1.5.0` | `MIT OR Apache-2.0` | https://github.com/n0-computer/iroh |
| `iroh-io` | `0.6.2` | `Apache-2.0 OR MIT` | https://github.com/n0-computer/iroh |
| `iroh-metrics` | `1.0.3` | `MIT OR Apache-2.0` | https://github.com/n0-computer/iroh-metrics |
| `iroh-metrics-derive` | `1.0.1` | `MIT OR Apache-2.0` | https://github.com/n0-computer/iroh-metrics |
| `iroh-relay` | `1.5.0` | `MIT OR Apache-2.0` | https://github.com/n0-computer/iroh |
| `iroh-tickets` | `1.0.0` | `MIT OR Apache-2.0` | https://github.com/n0-computer/iroh-tickets |
| `iroh-util` | `0.7.0` | `MIT OR Apache-2.0` | https://github.com/n0-computer/iroh-util |
| `irpc` | `1.0.0` | `Apache-2.0/MIT` | https://github.com/n0-computer/irpc |
| `irpc-derive` | `1.0.0` | `Apache-2.0/MIT` | https://github.com/n0-computer/irpc |
| `is_terminal_polyfill` | `1.70.2` | `MIT OR Apache-2.0` | https://github.com/polyfill-rs/is_terminal_polyfill |
| `itertools` | `0.10.5` | `MIT/Apache-2.0` | https://github.com/rust-itertools/itertools |
| `itoa` | `1.0.18` | `MIT OR Apache-2.0` | https://github.com/dtolnay/itoa |
| `javascriptcore-rs` | `1.1.2` | `MIT` | https://github.com/tauri-apps/javascriptcore-rs |
| `javascriptcore-rs-sys` | `1.1.1` | `MIT` | https://github.com/tauri-apps/javascriptcore-rs |
| `jiff` | `0.2.43` | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jiff-core` | `0.1.5` | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `json-patch` | `4.2.0` | `MIT/Apache-2.0` | https://github.com/idubrov/json-patch |
| `jsonptr` | `0.7.1` | `MIT OR Apache-2.0` | https://github.com/chanced/jsonptr |
| `keyboard-types` | `0.8.3` | `MIT OR Apache-2.0` | https://github.com/rust-windowing/keyboard-types |
| `keyring` | `4.2.0` | `MIT OR Apache-2.0` | https://github.com/open-source-cooperative/keyring-rs |
| `keyring-core` | `1.0.1` | `MIT OR Apache-2.0` | https://github.com/open-source-cooperative/keyring-core.git |
| `lazy_static` | `1.5.1` | `MIT OR Apache-2.0` | https://github.com/rust-lang-nursery/lazy-static.rs |
| `libappindicator` | `0.9.0` | `Apache-2.0 OR MIT` | crates.io |
| `libappindicator-sys` | `0.9.0` | `Apache-2.0 OR MIT` | crates.io |
| `libc` | `0.2.191` | `MIT OR Apache-2.0` | https://github.com/rust-lang/libc |
| `libdbus-sys` | `0.2.7` | `Apache-2.0/MIT` | https://github.com/diwic/dbus-rs |
| `libloading` | `0.7.4` | `ISC` | https://github.com/nagisa/rust_libloading/ |
| `libm` | `0.2.16` | `MIT` | https://github.com/rust-lang/compiler-builtins |
| `libsqlite3-sys` | `0.30.1` | `MIT` | https://github.com/rusqlite/rusqlite |
| `lightningcss` | `1.0.0-alpha.72` | `MPL-2.0` | https://github.com/parcel-bundler/lightningcss |
| `lightningcss-derive` | `1.0.0-alpha.43` | `MPL-2.0` | https://github.com/parcel-bundler/lightningcss |
| `linux-raw-sys` | `0.12.1` | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | https://github.com/sunfishcode/linux-raw-sys |
| `litemap` | `0.8.3` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `litrs` | `1.1.0` | `MIT OR Apache-2.0` | https://github.com/LukasKalbertodt/litrs |
| `lock_api` | `0.4.14` | `MIT OR Apache-2.0` | https://github.com/Amanieu/parking_lot |
| `log` | `0.4.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/log |
| `lru` | `0.18.5` | `MIT` | https://github.com/jeromefroe/lru-rs.git |
| `lru` | `0.19.2` | `MIT` | https://github.com/jeromefroe/lru-rs.git |
| `lru-slab` | `0.1.3` | `MIT OR Apache-2.0 OR Zlib` | https://github.com/Ralith/lru-slab |
| `lua-src` | `551.0.2` | `MIT` | https://github.com/mlua-rs/lua-src-rs |
| `luajit-src` | `210.7.4+c6ffc14` | `MIT` | https://github.com/mlua-rs/luajit-src-rs |
| `lzma-rust2` | `0.23.0` | `Apache-2.0` | https://github.com/hasenbanck/lzma-rust2/ |
| `mac-addr` | `0.3.0` | `MIT` | https://github.com/shellrow/mac-addr |
| `mainline` | `8.0.1` | `MIT` | https://github.com/pubky/mainline |
| `markup5ever` | `0.39.0` | `MIT OR Apache-2.0` | https://github.com/servo/html5ever |
| `memchr` | `2.8.3` | `Unlicense OR MIT` | https://github.com/BurntSushi/memchr |
| `memoffset` | `0.9.1` | `MIT` | https://github.com/Gilnaa/memoffset |
| `mime` | `0.3.17` | `MIT OR Apache-2.0` | https://github.com/hyperium/mime |
| `minimal-lexical` | `0.2.1` | `MIT/Apache-2.0` | https://github.com/Alexhuszagh/minimal-lexical |
| `minisign` | `0.10.0` | `MIT` | https://github.com/jedisct1/rust-minisign |
| `minisign-verify` | `0.3.0` | `MIT` | https://github.com/jedisct1/rust-minisign-verify |
| `miniz_oxide` | `0.8.9` | `MIT OR Zlib OR Apache-2.0` | https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide |
| `miniz_oxide` | `0.9.1` | `MIT OR Zlib OR Apache-2.0` | https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide |
| `mio` | `1.2.4` | `MIT` | https://github.com/tokio-rs/mio |
| `mlua` | `0.12.2` | `MIT` | https://github.com/mlua-rs/mlua |
| `mlua-sys` | `0.13.0` | `MIT` | https://github.com/mlua-rs/mlua |
| `muda` | `0.20.0` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/muda |
| `n0-dns-resolver` | `0.1.1` | `MIT OR Apache-2.0` | https://github.com/n0-computer/iroh |
| `n0-error` | `1.0.3` | `MIT OR Apache-2.0` | https://github.com/n0-computer/n0-error |
| `n0-error-macros` | `1.0.3` | `MIT OR Apache-2.0` | https://github.com/n0-computer/n0-error |
| `n0-future` | `0.3.2` | `MIT OR Apache-2.0` | https://github.com/n0-computer/n0-future |
| `n0-watcher` | `1.0.1` | `MIT OR Apache-2.0` | https://github.com/n0-computer/n0-watcher |
| `nested_enum_utils` | `0.2.3` | `MIT OR Apache-2.0` | https://github.com/n0-computer/nested-enum-utils |
| `netdev` | `0.47.0` | `MIT` | https://github.com/shellrow/netdev |
| `netlink-packet-core` | `0.9.0` | `MIT` | https://github.com/rust-netlink/netlink-packet-core |
| `netlink-packet-route` | `0.33.0` | `MIT` | https://github.com/rust-netlink/netlink-packet-route |
| `netlink-proto` | `0.13.0` | `MIT` | https://github.com/rust-netlink/netlink-proto |
| `netlink-sys` | `0.9.0` | `MIT` | https://github.com/rust-netlink/netlink-sys |
| `netwatch` | `0.20.2` | `MIT OR Apache-2.0` | https://github.com/n0-computer/net-tools |
| `new_debug_unreachable` | `1.0.6` | `MIT` | https://github.com/mbrubeck/rust-debug-unreachable |
| `nix` | `0.32.0` | `MIT` | https://github.com/nix-rust/nix |
| `nom` | `7.1.3` | `MIT` | https://github.com/Geal/nom |
| `noq` | `1.5.0` | `MIT OR Apache-2.0` | https://github.com/n0-computer/noq |
| `noq-proto` | `1.5.0` | `MIT OR Apache-2.0` | https://github.com/n0-computer/noq |
| `noq-udp` | `1.5.0` | `MIT OR Apache-2.0` | https://github.com/n0-computer/noq |
| `num` | `0.4.3` | `MIT OR Apache-2.0` | https://github.com/rust-num/num |
| `num-bigint` | `0.4.8` | `MIT OR Apache-2.0` | https://github.com/rust-num/num-bigint |
| `num-complex` | `0.4.6` | `MIT OR Apache-2.0` | https://github.com/rust-num/num-complex |
| `num-conv` | `0.2.2` | `MIT OR Apache-2.0` | https://github.com/jhpratt/num-conv |
| `num-integer` | `0.1.47` | `MIT OR Apache-2.0` | https://github.com/rust-num/num-integer |
| `num-iter` | `0.1.46` | `MIT OR Apache-2.0` | https://github.com/rust-num/num-iter |
| `num-rational` | `0.4.2` | `MIT OR Apache-2.0` | https://github.com/rust-num/num-rational |
| `num-traits` | `0.2.19` | `MIT OR Apache-2.0` | https://github.com/rust-num/num-traits |
| `num_enum` | `0.7.6` | `BSD-3-Clause OR MIT OR Apache-2.0` | https://github.com/illicitonion/num_enum |
| `num_enum_derive` | `0.7.6` | `BSD-3-Clause OR MIT OR Apache-2.0` | https://github.com/illicitonion/num_enum |
| `oid-registry` | `0.8.1` | `MIT OR Apache-2.0` | https://github.com/rusticata/oid-registry.git |
| `once_cell` | `1.21.4` | `MIT OR Apache-2.0` | https://github.com/matklad/once_cell |
| `opaque-debug` | `0.3.1` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `openssl-probe` | `0.2.2` | `MIT OR Apache-2.0` | https://github.com/rustls/openssl-probe |
| `option-ext` | `0.2.0` | `MPL-2.0` | https://github.com/soc/option-ext.git |
| `ordered-stream` | `0.2.0` | `MIT OR Apache-2.0` | https://github.com/danieldg/ordered-stream |
| `pango` | `0.18.3` | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `pango-sys` | `0.18.0` | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `papaya` | `0.2.5` | `MIT` | https://github.com/ibraheemdev/papaya |
| `parcel_selectors` | `0.28.3` | `MPL-2.0` | https://github.com/parcel-bundler/lightningcss |
| `parking` | `2.2.1` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/parking |
| `parking_lot` | `0.12.5` | `MIT OR Apache-2.0` | https://github.com/Amanieu/parking_lot |
| `parking_lot_core` | `0.9.12` | `MIT OR Apache-2.0` | https://github.com/Amanieu/parking_lot |
| `pastey` | `0.1.1` | `MIT OR Apache-2.0` | https://github.com/as1100k/pastey |
| `pathdiff` | `0.2.3` | `MIT/Apache-2.0` | https://github.com/Manishearth/pathdiff |
| `pbkdf2` | `0.12.2` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/password-hashes/tree/master/pbkdf2 |
| `pem` | `4.0.0` | `MIT` | https://github.com/jcreekmore/pem-rs.git |
| `pem-rfc7468` | `1.0.0` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/formats |
| `percent-encoding` | `2.3.2` | `MIT OR Apache-2.0` | https://github.com/servo/rust-url/ |
| `phf` | `0.11.3` | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf` | `0.13.1` | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf_codegen` | `0.11.3` | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf_codegen` | `0.13.1` | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf_generator` | `0.11.3` | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf_generator` | `0.13.1` | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf_macros` | `0.13.1` | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf_shared` | `0.11.3` | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf_shared` | `0.13.1` | `MIT` | https://github.com/rust-phf/rust-phf |
| `pin-project` | `1.2.0` | `Apache-2.0 OR MIT` | https://github.com/taiki-e/pin-project |
| `pin-project-internal` | `1.2.0` | `Apache-2.0 OR MIT` | https://github.com/taiki-e/pin-project |
| `pin-project-lite` | `0.2.17` | `Apache-2.0 OR MIT` | https://github.com/taiki-e/pin-project-lite |
| `piper` | `0.2.5` | `MIT OR Apache-2.0` | https://github.com/smol-rs/piper |
| `pkarr` | `9.0.0` | `MIT` | https://github.com/pubky/pkarr |
| `pkcs8` | `0.11.0` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/formats |
| `pkg-config` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/pkg-config-rs |
| `plist` | `1.10.3` | `MIT` | https://github.com/ebarnard/rust-plist/ |
| `png` | `0.18.1` | `MIT OR Apache-2.0` | https://github.com/image-rs/image-png |
| `polling` | `3.11.0` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/polling |
| `polyval` | `0.6.2` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/universal-hashes |
| `portable-atomic` | `1.15.0` | `Apache-2.0 OR MIT` | https://github.com/taiki-e/portable-atomic |
| `portmapper` | `0.20.2` | `MIT OR Apache-2.0` | https://github.com/n0-computer/net-tools |
| `positioned-io` | `0.3.5` | `MIT` | https://github.com/vasi/positioned-io |
| `postcard` | `1.2.0` | `MIT OR Apache-2.0` | https://github.com/jamesmunns/postcard |
| `postcard-derive` | `0.2.3` | `MIT OR Apache-2.0` | https://github.com/jamesmunns/postcard |
| `potential_utf` | `0.1.6` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `powerfmt` | `0.2.1` | `MIT OR Apache-2.0` | https://github.com/jhpratt/powerfmt |
| `ppv-lite86` | `0.2.21` | `MIT OR Apache-2.0` | https://github.com/cryptocorrosion/cryptocorrosion |
| `precomputed-hash` | `0.1.1` | `MIT` | https://github.com/emilio/precomputed-hash |
| `proc-macro-crate` | `1.3.1` | `MIT OR Apache-2.0` | https://github.com/bkchr/proc-macro-crate |
| `proc-macro-crate` | `2.0.2` | `MIT OR Apache-2.0` | https://github.com/bkchr/proc-macro-crate |
| `proc-macro-crate` | `3.5.0` | `MIT OR Apache-2.0` | https://github.com/bkchr/proc-macro-crate |
| `proc-macro-error` | `0.4.12` | `MIT OR Apache-2.0` | https://gitlab.com/CreepySkeleton/proc-macro-error |
| `proc-macro-error` | `1.0.4` | `MIT OR Apache-2.0` | https://gitlab.com/CreepySkeleton/proc-macro-error |
| `proc-macro-error-attr` | `0.4.12` | `MIT OR Apache-2.0` | https://gitlab.com/CreepySkeleton/proc-macro-error |
| `proc-macro-error-attr` | `1.0.4` | `MIT OR Apache-2.0` | https://gitlab.com/CreepySkeleton/proc-macro-error |
| `proc-macro-hack` | `0.5.20+deprecated` | `MIT OR Apache-2.0` | https://github.com/dtolnay/proc-macro-hack |
| `proc-macro2` | `1.0.107` | `MIT OR Apache-2.0` | https://github.com/dtolnay/proc-macro2 |
| `quick-xml` | `0.42.0` | `MIT` | https://github.com/tafia/quick-xml |
| `quote` | `1.0.47` | `MIT OR Apache-2.0` | https://github.com/dtolnay/quote |
| `rand` | `0.10.3` | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand` | `0.8.8` | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand` | `0.9.5` | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand_chacha` | `0.9.0` | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand_core` | `0.10.1` | `MIT OR Apache-2.0` | https://github.com/rust-random/rand_core |
| `rand_core` | `0.6.4` | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand_core` | `0.9.5` | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand_pcg` | `0.10.3` | `MIT OR Apache-2.0` | https://github.com/rust-random/rngs |
| `range-collections` | `0.4.6` | `MIT OR Apache-2.0` | https://github.com/rklaehn/range-collections |
| `raw-window-handle` | `0.6.2` | `MIT OR Apache-2.0 OR Zlib` | https://github.com/rust-windowing/raw-window-handle |
| `rcgen` | `0.14.10` | `MIT OR Apache-2.0` | https://github.com/rustls/rcgen |
| `redb` | `4.6.0` | `MIT OR Apache-2.0` | https://github.com/cberner/redb |
| `ref-cast` | `1.0.27` | `MIT OR Apache-2.0` | https://github.com/dtolnay/ref-cast |
| `ref-cast-impl` | `1.0.27` | `MIT OR Apache-2.0` | https://github.com/dtolnay/ref-cast |
| `reflink-copy` | `0.1.33` | `MIT/Apache-2.0` | https://github.com/cargo-bins/reflink-copy |
| `regex` | `1.13.1` | `MIT OR Apache-2.0` | https://github.com/rust-lang/regex |
| `regex-automata` | `0.4.18` | `MIT OR Apache-2.0` | https://github.com/rust-lang/regex |
| `regex-syntax` | `0.8.11` | `MIT OR Apache-2.0` | https://github.com/rust-lang/regex |
| `reqwest` | `0.13.5` | `MIT OR Apache-2.0` | https://github.com/seanmonstar/reqwest |
| `rfd` | `0.17.2` | `MIT` | https://github.com/PolyMeilex/rfd |
| `ring` | `0.17.14` | `Apache-2.0 AND ISC` | https://github.com/briansmith/ring |
| `rpassword` | `7.5.4` | `Apache-2.0` | https://github.com/conradkleinespel/rpassword |
| `rtoolbox` | `0.0.6` | `Apache-2.0` | https://github.com/conradkleinespel/rtoolbox |
| `rusqlite` | `0.32.1` | `MIT` | https://github.com/rusqlite/rusqlite |
| `rustc-hash` | `2.1.3` | `Apache-2.0 OR MIT` | https://github.com/rust-lang/rustc-hash |
| `rustc_version` | `0.4.1` | `MIT OR Apache-2.0` | https://github.com/djc/rustc-version-rs |
| `rusticata-macros` | `4.1.0` | `MIT/Apache-2.0` | https://github.com/rusticata/rusticata-macros.git |
| `rustix` | `1.1.6` | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | https://github.com/bytecodealliance/rustix |
| `rustls` | `0.23.46` | `Apache-2.0 OR ISC OR MIT` | https://github.com/rustls/rustls |
| `rustls-native-certs` | `0.8.5` | `Apache-2.0 OR ISC OR MIT` | https://github.com/rustls/rustls-native-certs |
| `rustls-pki-types` | `1.15.1` | `MIT OR Apache-2.0` | https://github.com/rustls/pki-types |
| `rustls-platform-verifier` | `0.7.1` | `MIT OR Apache-2.0` | https://github.com/rustls/rustls-platform-verifier |
| `rustls-webpki` | `0.103.16` | `ISC` | https://github.com/rustls/webpki |
| `rustversion` | `1.0.23` | `MIT OR Apache-2.0` | https://github.com/dtolnay/rustversion |
| `ryu` | `1.0.23` | `Apache-2.0 OR BSL-1.0` | https://github.com/dtolnay/ryu |
| `salsa20` | `0.10.2` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/stream-ciphers |
| `same-file` | `1.0.6` | `Unlicense/MIT` | https://github.com/BurntSushi/same-file |
| `schemars` | `0.8.22` | `MIT` | https://github.com/GREsau/schemars |
| `schemars` | `0.9.0` | `MIT` | https://github.com/GREsau/schemars |
| `schemars` | `1.2.3` | `MIT` | https://github.com/GREsau/schemars |
| `schemars_derive` | `0.8.22` | `MIT` | https://github.com/GREsau/schemars |
| `scopeguard` | `1.2.0` | `MIT OR Apache-2.0` | https://github.com/bluss/scopeguard |
| `scrypt` | `0.11.0` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/password-hashes/tree/master/scrypt |
| `secret-service` | `5.2.0` | `MIT OR Apache-2.0` | https://github.com/hwchen/secret-service-rs.git |
| `seize` | `0.5.1` | `MIT` | https://github.com/ibraheemdev/seize |
| `selectors` | `0.38.0` | `MPL-2.0` | https://github.com/servo/stylo |
| `self_cell` | `1.3.0` | `Apache-2.0 OR GPL-2.0-only` | https://github.com/Voultapher/self_cell |
| `semver` | `1.0.28` | `MIT OR Apache-2.0` | https://github.com/dtolnay/semver |
| `serde` | `1.0.229` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde-untagged` | `0.1.9` | `MIT OR Apache-2.0` | https://github.com/dtolnay/serde-untagged |
| `serde_bencode` | `0.2.4` | `MIT` | https://github.com/toby/serde-bencode |
| `serde_bytes` | `0.11.19` | `MIT OR Apache-2.0` | https://github.com/serde-rs/bytes |
| `serde_core` | `1.0.229` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_derive` | `1.0.229` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_derive_internals` | `0.29.1` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_json` | `1.0.154` | `MIT OR Apache-2.0` | https://github.com/serde-rs/json |
| `serde_repr` | `0.1.21` | `MIT OR Apache-2.0` | https://github.com/dtolnay/serde-repr |
| `serde_spanned` | `0.6.9` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `serde_spanned` | `1.1.2` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `serde_with` | `3.24.0` | `MIT OR Apache-2.0` | https://github.com/jonasbb/serde_with/ |
| `serde_with_macros` | `3.24.0` | `MIT OR Apache-2.0` | https://github.com/jonasbb/serde_with/ |
| `serdect` | `0.4.3` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/formats |
| `serialize-to-javascript` | `0.1.2` | `MIT OR Apache-2.0` | https://github.com/chippers/serialize-to-javascript |
| `serialize-to-javascript-impl` | `0.1.2` | `MIT OR Apache-2.0` | https://github.com/chippers/serialize-to-javascript |
| `servo_arc` | `0.4.3` | `MIT OR Apache-2.0` | https://github.com/servo/stylo |
| `sevenz-rust2` | `0.24.1` | `Apache-2.0` | https://github.com/hasenbanck/sevenz-rust |
| `sha1` | `0.10.7` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/hashes |
| `sha1_smol` | `1.0.1` | `BSD-3-Clause` | https://github.com/mitsuhiko/sha1-smol |
| `sha2` | `0.10.9` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/hashes |
| `sha2` | `0.11.1` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/hashes |
| `shlex` | `2.0.1` | `MIT OR Apache-2.0` | https://github.com/comex/rust-shlex |
| `signal-hook-registry` | `1.4.8` | `MIT OR Apache-2.0` | https://github.com/vorner/signal-hook |
| `signature` | `3.0.0` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/traits |
| `simd-adler32` | `0.3.10` | `MIT` | https://github.com/mcountryman/simd-adler32 |
| `simdutf8` | `0.1.5` | `MIT OR Apache-2.0` | https://github.com/rusticstuff/simdutf8 |
| `simple-dns` | `0.12.0` | `MIT` | https://github.com/balliegojr/simple-dns |
| `simple-dns` | `0.13.1` | `MIT` | https://github.com/balliegojr/simple-dns |
| `siphasher` | `1.0.4` | `MIT OR Apache-2.0` | https://github.com/jedisct1/rust-siphash |
| `slab` | `0.4.12` | `MIT` | https://github.com/tokio-rs/slab |
| `slotmap` | `1.1.1` | `Zlib` | https://github.com/orlp/slotmap |
| `smallvec` | `1.16.4` | `MIT OR Apache-2.0` | https://github.com/servo/rust-smallvec |
| `socket2` | `0.6.5` | `MIT OR Apache-2.0` | https://github.com/rust-lang/socket2 |
| `sorted-index-buffer` | `0.2.1` | `MIT OR Apache-2.0` | https://github.com/n0-computer/iroh |
| `soup3` | `0.5.0` | `MIT` | https://gitlab.gnome.org/World/Rust/soup3-rs |
| `soup3-sys` | `0.5.0` | `MIT` | https://gitlab.gnome.org/World/Rust/soup3-rs |
| `spez` | `0.1.2` | `BSD-2-Clause` | https://github.com/m-ou-se/spez |
| `spin` | `0.10.1` | `MIT` | https://github.com/mvdnes/spin-rs.git |
| `spin` | `0.9.9` | `MIT` | https://github.com/mvdnes/spin-rs.git |
| `spki` | `0.8.1` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/formats |
| `stable_deref_trait` | `1.2.1` | `MIT OR Apache-2.0` | https://github.com/storyyeller/stable_deref_trait |
| `static_vcruntime` | `3.0.0` | `MIT OR Apache-2.0 OR Zlib` | https://github.com/ChrisDenton/static_vcruntime |
| `string_cache` | `0.9.0` | `MIT OR Apache-2.0` | https://github.com/servo/string-cache |
| `string_cache_codegen` | `0.6.1` | `MIT OR Apache-2.0` | https://github.com/servo/string-cache |
| `strsim` | `0.11.1` | `MIT` | https://github.com/rapidfuzz/strsim-rs |
| `strum` | `0.28.0` | `MIT` | https://github.com/Peternator7/strum |
| `strum_macros` | `0.28.0` | `MIT` | https://github.com/Peternator7/strum |
| `subtle` | `2.6.1` | `BSD-3-Clause` | https://github.com/dalek-cryptography/subtle |
| `syn` | `1.0.109` | `MIT OR Apache-2.0` | https://github.com/dtolnay/syn |
| `syn` | `2.0.119` | `MIT OR Apache-2.0` | https://github.com/dtolnay/syn |
| `syn` | `3.0.9` | `MIT OR Apache-2.0` | https://github.com/dtolnay/syn |
| `syn-mid` | `0.5.4` | `Apache-2.0 OR MIT` | https://github.com/taiki-e/syn-mid |
| `sync_wrapper` | `1.0.2` | `Apache-2.0` | https://github.com/Actyx/sync_wrapper |
| `synstructure` | `0.13.2` | `MIT` | https://github.com/mystor/synstructure |
| `synstructure` | `0.14.0` | `MIT` | https://github.com/mystor/synstructure |
| `system-deps` | `6.2.2` | `MIT OR Apache-2.0` | https://github.com/gdesmott/system-deps |
| `tao` | `0.37.2` | `Apache-2.0` | https://github.com/tauri-apps/tao |
| `tar` | `0.4.47` | `MIT OR Apache-2.0` | https://github.com/composefs/tar-rs |
| `target-lexicon` | `0.12.16` | `Apache-2.0 WITH LLVM-exception` | https://github.com/bytecodealliance/target-lexicon |
| `tauri` | `2.12.5` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-build` | `2.7.4` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-codegen` | `2.7.4` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-macros` | `2.7.4` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-plugin` | `2.7.2` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-plugin-dialog` | `2.8.4` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/plugins-workspace |
| `tauri-plugin-fs` | `2.7.1` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/plugins-workspace |
| `tauri-plugin-single-instance` | `2.5.5` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/plugins-workspace |
| `tauri-plugin-updater` | `2.14.1` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/plugins-workspace |
| `tauri-runtime` | `2.12.2` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-runtime-wry` | `2.12.3` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-utils` | `2.10.2` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-winres` | `0.3.7` | `MIT` | https://github.com/tauri-apps/winres |
| `tempfile` | `3.27.0` | `MIT OR Apache-2.0` | https://github.com/Stebalien/tempfile |
| `tendril` | `0.5.1` | `MIT OR Apache-2.0` | https://github.com/servo/html5ever |
| `thiserror` | `1.0.69` | `MIT OR Apache-2.0` | https://github.com/dtolnay/thiserror |
| `thiserror` | `2.0.21` | `MIT OR Apache-2.0` | https://github.com/dtolnay/thiserror |
| `thiserror-impl` | `1.0.69` | `MIT OR Apache-2.0` | https://github.com/dtolnay/thiserror |
| `thiserror-impl` | `2.0.21` | `MIT OR Apache-2.0` | https://github.com/dtolnay/thiserror |
| `time` | `0.3.55` | `MIT OR Apache-2.0` | https://github.com/time-rs/time |
| `time-core` | `0.1.9` | `MIT OR Apache-2.0` | https://github.com/time-rs/time |
| `time-macros` | `0.2.32` | `MIT OR Apache-2.0` | https://github.com/time-rs/time |
| `tinystr` | `0.8.5` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `tinyvec` | `1.13.3` | `Zlib OR Apache-2.0 OR MIT` | https://github.com/Lokathor/tinyvec |
| `tokio` | `1.54.1` | `MIT` | https://github.com/tokio-rs/tokio |
| `tokio-macros` | `2.7.2` | `MIT` | https://github.com/tokio-rs/tokio |
| `tokio-rustls` | `0.26.6` | `MIT OR Apache-2.0` | https://github.com/rustls/tokio-rustls |
| `tokio-stream` | `0.1.19` | `MIT` | https://github.com/tokio-rs/tokio |
| `tokio-util` | `0.7.20` | `MIT` | https://github.com/tokio-rs/tokio |
| `tokio-websockets` | `0.13.3` | `MIT` | https://github.com/Gelbpunkt/tokio-websockets/ |
| `toml` | `0.8.2` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml` | `1.2.0+spec-1.1.0` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_datetime` | `0.6.3` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_datetime` | `1.1.2+spec-1.1.0` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_edit` | `0.19.15` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_edit` | `0.20.2` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_edit` | `0.25.18+spec-1.1.0` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_parser` | `1.1.5+spec-1.1.0` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_writer` | `1.2.0+spec-1.1.0` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `tower` | `0.5.3` | `MIT` | https://github.com/tower-rs/tower |
| `tower-http` | `0.6.11` | `MIT` | https://github.com/tower-rs/tower-http |
| `tower-layer` | `0.3.3` | `MIT` | https://github.com/tower-rs/tower |
| `tower-service` | `0.3.3` | `MIT` | https://github.com/tower-rs/tower |
| `tracing` | `0.1.44` | `MIT` | https://github.com/tokio-rs/tracing |
| `tracing-attributes` | `0.1.31` | `MIT` | https://github.com/tokio-rs/tracing |
| `tracing-core` | `0.1.36` | `MIT` | https://github.com/tokio-rs/tracing |
| `tray-icon` | `0.25.1` | `MIT OR Apache-2.0` | https://github.com/tauri-apps/tray-icon |
| `try-lock` | `0.2.5` | `MIT` | https://github.com/seanmonstar/try-lock |
| `tungstenite` | `0.27.0` | `MIT OR Apache-2.0` | https://github.com/snapview/tungstenite-rs |
| `typeid` | `1.0.3` | `MIT OR Apache-2.0` | https://github.com/dtolnay/typeid |
| `typenum` | `1.20.1` | `MIT OR Apache-2.0` | https://github.com/paholg/typenum |
| `unicode-ident` | `1.0.27` | `(MIT OR Apache-2.0) AND Unicode-3.0` | https://github.com/dtolnay/unicode-ident |
| `unicode-segmentation` | `1.13.3` | `MIT OR Apache-2.0` | https://github.com/unicode-rs/unicode-segmentation |
| `unicode-xid` | `0.2.6` | `MIT OR Apache-2.0` | https://github.com/unicode-rs/unicode-xid |
| `universal-hash` | `0.5.1` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `untrusted` | `0.9.0` | `ISC` | https://github.com/briansmith/untrusted |
| `ureq` | `3.5.0` | `MIT OR Apache-2.0` | https://github.com/algesten/ureq |
| `ureq-proto` | `0.6.5` | `MIT OR Apache-2.0` | https://github.com/algesten/ureq-proto |
| `url` | `2.5.8` | `MIT OR Apache-2.0` | https://github.com/servo/rust-url |
| `urlpattern` | `0.6.0` | `MIT` | https://github.com/denoland/rust-urlpattern |
| `utf-8` | `0.7.6` | `MIT OR Apache-2.0` | https://github.com/SimonSapin/rust-utf8 |
| `utf8-zero` | `0.8.1` | `MIT OR Apache-2.0` | https://github.com/algesten/utf8-zero |
| `utf8_iter` | `1.1.0` | `Apache-2.0 OR MIT` | https://github.com/hsivonen/utf8_iter |
| `utf8parse` | `0.2.2` | `Apache-2.0 OR MIT` | https://github.com/alacritty/vte |
| `utf_types` | `1.0.0` | `Apache-2.0 OR MIT` | https://github.com/hsivonen/utf_types |
| `uuid` | `1.29.0` | `Apache-2.0 OR MIT` | https://github.com/uuid-rs/uuid |
| `vcpkg` | `0.2.15` | `MIT/Apache-2.0` | https://github.com/mcgoo/vcpkg-rs |
| `version-compare` | `0.2.1` | `MIT` | https://gitlab.com/timvisee/version-compare |
| `version_check` | `0.9.5` | `MIT/Apache-2.0` | https://github.com/SergioBenitez/version_check |
| `walkdir` | `2.5.0` | `Unlicense/MIT` | https://github.com/BurntSushi/walkdir |
| `want` | `0.3.2` | `MIT` | https://github.com/seanmonstar/want |
| `web-time` | `1.1.0` | `MIT OR Apache-2.0` | https://github.com/daxpedda/web-time |
| `web_atoms` | `0.2.6` | `MIT OR Apache-2.0` | https://github.com/servo/html5ever |
| `webkit2gtk` | `2.0.2` | `MIT` | https://github.com/tauri-apps/webkit2gtk-rs |
| `webkit2gtk-sys` | `2.0.2` | `MIT` | https://github.com/tauri-apps/webkit2gtk-rs |
| `webpki-roots` | `0.26.11` | `CDLA-Permissive-2.0` | https://github.com/rustls/webpki-roots |
| `webpki-roots` | `1.0.11` | `CDLA-Permissive-2.0` | https://github.com/rustls/webpki-roots |
| `which` | `8.0.6` | `MIT` | https://github.com/harryfei/which-rs.git |
| `winnow` | `0.5.40` | `MIT` | https://github.com/winnow-rs/winnow |
| `winnow` | `1.0.4` | `MIT` | https://github.com/winnow-rs/winnow |
| `writeable` | `0.6.4` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `wry` | `0.57.2` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/wry |
| `x11` | `2.21.0` | `MIT` | https://github.com/AltF02/x11-rs.git |
| `x11-dl` | `2.21.0` | `MIT` | https://github.com/AltF02/x11-rs.git |
| `x509-parser` | `0.18.1` | `MIT OR Apache-2.0` | https://github.com/rusticata/x509-parser.git |
| `xattr` | `1.7.0` | `MIT OR Apache-2.0` | https://github.com/Stebalien/xattr |
| `xml-rs` | `0.8.29` | `MIT` | https://github.com/kornelski/xml-rs |
| `xmltree` | `0.10.3` | `MIT` | https://github.com/eminence/xmltree-rs |
| `yasna` | `0.6.0` | `MIT OR Apache-2.0` | https://github.com/qnighy/yasna.rs |
| `yoke` | `0.8.4` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `yoke-derive` | `0.8.4` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zbus` | `5.19.0` | `MIT` | https://github.com/z-galaxy/zbus/ |
| `zbus-secret-service-keyring-store` | `1.0.1` | `MIT OR Apache-2.0` | https://github.com/open-source-cooperative/zbus-secret-service-keyring-store.git |
| `zbus_macros` | `5.19.0` | `MIT` | https://github.com/z-galaxy/zbus/ |
| `zbus_names` | `4.3.5` | `MIT` | https://github.com/z-galaxy/zbus/ |
| `zcheapstr` | `1.2.0` | `MIT` | https://github.com/z-galaxy/zcheapstr/ |
| `zerocopy` | `0.8.63` | `BSD-2-Clause OR Apache-2.0 OR MIT` | https://github.com/google/zerocopy |
| `zerocopy-derive` | `0.8.63` | `BSD-2-Clause OR Apache-2.0 OR MIT` | https://github.com/google/zerocopy |
| `zerofrom` | `0.1.8` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zerofrom-derive` | `0.1.8` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zeroize` | `1.9.1` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/utils |
| `zeroize_derive` | `1.5.0` | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/utils |
| `zerotrie` | `0.2.5` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zerovec` | `0.11.9` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zerovec-derive` | `0.11.7` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zip` | `2.6.1` | `MIT` | https://github.com/zip-rs/zip2.git |
| `zlib-rs` | `0.6.8` | `Zlib` | https://github.com/trifectatechfoundation/zlib-rs |
| `zmij` | `1.0.23` | `MIT` | https://github.com/dtolnay/zmij |
| `zopfli` | `0.8.4` | `Apache-2.0` | https://github.com/zopfli-rs/zopfli |
| `zvariant` | `5.15.1` | `MIT` | https://github.com/z-galaxy/zbus/ |
| `zvariant_derive` | `5.15.1` | `MIT` | https://github.com/z-galaxy/zbus/ |
| `zvariant_utils` | `4.2.0` | `MIT` | https://github.com/z-galaxy/zbus/ |

## Copyright notices

These lines come from the license files of the crates.

- `adler2 2.0.1`
  - Copyright (C) Jonas Schievink <jonasschievink@gmail.com>
- `aead 0.5.2`
  - Copyright (c) 2019 The RustCrypto Project Developers
  - Copyright (c) 2019 MobileCoin, LLC
- `aes 0.8.4`
  - Copyright (c) 2018 Artyom Pavlov
- `aes 0.9.4`
  - Copyright (c) 2018-2024 The RustCrypto Project Developers
  - Copyright (c) 2018 Artyom Pavlov
- `aes-gcm 0.10.3`
  - Copyright (c) 2019 The RustCrypto Project Developers
- `ahash 0.8.12`
  - Copyright (c) 2018 Tom Kaitchuck
- `aho-corasick 1.1.5`
  - Copyright (c) 2015 Andrew Gallant
- `alloc-no-stdlib 3.0.0`
  - Copyright (c) 2016 Dropbox, Inc.
- `alloc-stdlib 0.3.0`
  - no copyright line found; authors: Daniel Reiter Horn <danielrh@dropbox.com>
- `anstream 1.0.0`
  - Copyright (c) Individual contributors
- `anstyle 1.0.14`
  - Copyright (c) Individual contributors
- `anstyle-parse 1.0.0`
  - Copyright (c) Individual contributors
- `anstyle-query 1.1.5`
  - Copyright (c) Individual contributors
- `anyhow 1.0.104`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `arc-swap 1.9.5`
  - Copyright (c) 2017 arc-swap developers
- `arrayvec 0.7.8`
  - Copyright (c) Ulrik Sverdrup "bluss" 2015-2023
- `asn1-rs 0.7.2`
  - Copyright (c) 2017 Pierre Chifflier
- `asn1-rs-derive 0.6.0`
  - Copyright (c) 2017 Pierre Chifflier
- `asn1-rs-impl 0.2.0`
  - no copyright line found; authors: Pierre Chifflier <chifflier@wzdftpd.net>
- `async-broadcast 0.7.2`
  - Copyright 2020 Yoshua Wuyts
  - Copyright (c) 2020 Yoshua Wuyts
- `async-channel 2.5.0`
  - no copyright line found; authors: Stjepan Glavina <stjepang@gmail.com>
- `async-compat 0.2.7`
  - no copyright line found; authors: Stjepan Glavina <stjepang@gmail.com>
- `async-executor 1.14.1`
  - no copyright line found; authors: Stjepan Glavina <stjepang@gmail.com>, John Nunley <dev@notgull.net>
- `async-io 2.6.0`
  - no copyright line found; authors: Stjepan Glavina <stjepang@gmail.com>
- `async-lock 3.5.0`
  - no copyright line found; authors: Stjepan Glavina <stjepang@gmail.com>
- `async-process 2.5.0`
  - no copyright line found; authors: Stjepan Glavina <stjepang@gmail.com>
- `async-recursion 1.2.0`
  - no copyright line found; authors: Robert Usher <266585+dcchut@users.noreply.github.com>
- `async-signal 0.2.14`
  - no copyright line found; authors: John Nunley <dev@notgull.net>
- `async-task 4.7.1`
  - no copyright line found; authors: Stjepan Glavina <stjepang@gmail.com>
- `async-trait 0.1.92`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `atk 0.18.2`
  - no copyright line found; authors: The gtk-rs Project Developers
- `atk-sys 0.18.2`
  - no copyright line found; authors: The gtk-rs Project Developers
- `atomic-waker 1.1.2`
  - Copyright (c) 2016 Alex Crichton
  - Copyright (c) 2017 The Tokio Authors
- `autocfg 1.5.1`
  - Copyright (c) 2018 Josh Stone
- `backon 1.6.0`
  - Copyright 2021 Datafuse Labs
- `bao-tree 0.17.0`
  - Copyright [2025] [N0, INC]
  - Copyright 2025 N0, INC.
- `base16ct 1.0.0`
  - Copyright (c) 2014 Steve "Sc00bz" Thomas (steve at tobtu dot com)
  - Copyright (c) 2022-2025 The RustCrypto Project Developers
- `base32 0.5.1`
  - Copyright (c) 2015 The base32 Developers
- `base64 0.22.1`
  - Copyright (c) 2015 Alice Maz
- `base64 0.23.1`
  - Copyright (c) 2025 Alice Maz, Marshall Pierce
- `base64ct 1.8.3`
  - Copyright (c) 2014 Steve "Sc00bz" Thomas (steve at tobtu dot com)
  - Copyright (c) 2021-2025 The RustCrypto Project Developers
- `binary-merge 0.1.2`
  - no copyright line found; authors: Rüdiger Klaehn <rklaehn@protonmail.com>
- `bit-set 0.8.0`
  - Copyright (c) 2023 The Rust Project Developers
- `bit-vec 0.8.0`
  - Copyright (c) 2023 The Rust Project Developers
- `bit-vec 0.9.1`
  - Copyright (c) 2023 The Rust Project Developers
- `bitflags 1.3.2`
  - Copyright (c) 2014 The Rust Project Developers
- `bitflags 2.13.2`
  - Copyright (c) 2014 The Rust Project Developers
- `blake3 1.8.7`
  - Copyright 2019 Jack O'Connor and Samuel Neves
- `block-buffer 0.10.4`
  - Copyright (c) 2018-2019 The RustCrypto Project Developers
- `block-buffer 0.12.1`
  - Copyright (c) 2018-2025 The RustCrypto Project Developers
- `block-padding 0.4.2`
  - Copyright (c) 2018-2025 The RustCrypto Project Developers
- `blocking 1.7.0`
  - no copyright line found; authors: not named
- `brotli 9.1.1`
  - Copyright (c) 2016 Dropbox, Inc.
  - Copyright (c) 2009, 2010, 2013-2016 by the Brotli Authors.
- `brotli-decompressor 6.3.1`
  - Copyright (c) 2016 Dropbox, Inc.
- `bs58 0.5.1`
  - Copyright (c) 2016 The roaring-rs developers.
- `bstr 1.13.1`
  - Copyright (c) 2018-2019 Andrew Gallant
- `bumpalo 3.20.3`
  - Copyright (c) 2019 Nick Fitzgerald
- `byteorder 1.5.0`
  - Copyright (c) 2015 Andrew Gallant
- `bytes 1.12.1`
  - Copyright (c) 2018 Carl Lerche
- `cairo-rs 0.18.5`
  - no copyright line found; authors: The gtk-rs Project Developers
- `cairo-sys-rs 0.18.2`
  - no copyright line found; authors: The gtk-rs Project Developers
- `camino 1.2.6`
  - no copyright line found; authors: Without Boats <saoirse@without.boats>, Ashley Williams <ashley666ashley@gmail.com>, Steve Klabnik <steve@steveklabnik.com>, Rain <rain@sunshowers.io>
- `cargo-platform 0.1.9`
  - no copyright line found; authors: not named
- `cargo_metadata 0.19.2`
  - no copyright line found; authors: Oliver Schneider <git-spam-no-reply9815368754983@oli-obk.de>
- `cargo_toml 1.0.1`
  - © Kornel Lesiński
- `cbc 0.2.1`
  - Copyright (c) 2018-2022 RustCrypto Developers
  - Copyright (c) 2018 Artyom Pavlov
- `cc 1.10.0`
  - Copyright (c) 2014 Alex Crichton
- `cfb 0.14.0`
  - Copyright (c) 2017 Matthew D. Steele
- `cfg-expr 0.15.8`
  - Copyright (c) 2019 Embark Studios
- `cfg-if 1.0.5`
  - Copyright (c) 2014 Alex Crichton
- `cfg_aliases 0.2.2`
  - Copyright (c) 2020 Katharos Technology
- `chacha20 0.10.2`
  - Copyright (c) 2019-2026 The RustCrypto Project Developers
- `chrono 0.4.45`
  - Apache 2.0 License [2]. Copyright (c) 2014--2026, Kang Seonghoon and
  - Copyright (c) 2014, Kang Seonghoon.
- `cipher 0.4.4`
  - Copyright (c) 2016-2020 RustCrypto Developers
- `cipher 0.5.2`
  - Copyright (c) 2016-2025 RustCrypto Developers
- `clap 4.6.7`
  - Copyright Individual contributors
  - Copyright (c) Individual contributors
- `clap_builder 4.6.7`
  - Copyright Individual contributors
  - Copyright (c) Individual contributors
- `clap_derive 4.6.7`
  - Copyright Individual contributors
  - Copyright (c) Individual contributors
- `clap_lex 1.1.1`
  - Copyright Individual contributors
  - Copyright (c) Individual contributors
- `cmov 0.5.4`
  - Copyright (c) 2022-2026 The RustCrypto Project Developers
- `cobs 0.3.0`
  - Copyright (c) 2015 The cobs.rs Developers
- `colorchoice 1.0.5`
  - Copyright (c) Individual contributors
- `concurrent-queue 2.5.0`
  - no copyright line found; authors: Stjepan Glavina <stjepang@gmail.com>, Taiki Endo <te316e89@gmail.com>, John Nunley <dev@notgull.net>
- `const-oid 0.10.2`
  - Copyright (c) 2020-2026 The RustCrypto Project Developers
- `const-str 1.1.0`
  - Copyright (c) 2020-2026 Nugine
- `constant_time_eq 0.4.2`
  - no copyright line found; authors: Cesar Eduardo Barros <cesarb@cesarb.eti.br>
- `convert_case 0.10.0`
  - Copyright (c) 2025 rutrum
- `convert_case 0.6.0`
  - Copyright (c) 2020 David Purdum
- `cookie 0.18.2`
  - Copyright 2017 Sergio Benitez
  - Copyright 2014 Alex Chricton
  - Copyright (c) 2017 Sergio Benitez
  - Copyright (c) 2014 Alex Crichton
- `cordyceps 0.3.5`
  - Copyright (c) 2022 Eliza Weisman
- `cpubits 0.1.1`
  - Copyright (c) 2023-2026 The RustCrypto Project Developers
- `cpufeatures 0.2.17`
  - Copyright (c) 2020-2025 The RustCrypto Project Developers
- `cpufeatures 0.3.1`
  - Copyright (c) 2020-2026 The RustCrypto Project Developers
- `crc 3.4.0`
  - Copyright (c) 2017 crc-rs Developers
- `crc-catalog 2.5.0`
  - no copyright line found; authors: Akhil Velagapudi <akhilvelagapudi@gmail.com>
- `crc32fast 1.5.3`
  - Copyright (c) 2018 Sam Rijs, Alex Crichton and contributors
- `crossbeam-channel 0.5.17`
  - Copyright (c) 2019 The Crossbeam Project Developers
  - Copyright (c) 2009 The Go Authors. All rights reserved.
- `crossbeam-utils 0.8.23`
  - Copyright (c) 2019 The Crossbeam Project Developers
- `crypto-common 0.1.7`
  - Copyright (c) 2021 RustCrypto Developers
- `crypto-common 0.2.2`
  - Copyright (c) 2021-2026 RustCrypto Developers
- `cssparser 0.37.0`
  - no copyright line found; authors: Simon Sapin <simon.sapin@exyr.org>
- `cssparser-color 0.5.0`
  - no copyright line found; authors: Emilio Cobos Álvarez <emilio@crisal.io>
- `cssparser-macros 0.7.1`
  - no copyright line found; authors: Simon Sapin <simon.sapin@exyr.org>
- `ct-codecs 1.1.8`
  - Copyright (c) 2020-2026 Frank Denis
- `ctor 1.0.13`
  - no copyright line found; authors: Matt Mastracci <matthew@mastracci.com>
- `ctr 0.9.2`
  - Copyright (c) 2018-2022 RustCrypto Developers
  - Copyright (c) 2018 Artyom Pavlov
- `ctrlc 3.5.3`
  - Copyright 2017 CtrlC developers
- `ctutils 0.4.8`
  - Copyright (c) 2025-2026 The RustCrypto Project Developers
- `curve25519-dalek 5.1.0`
  - Copyright (c) 2016-2021 isis agora lovecruft. All rights reserved.
  - Copyright (c) 2016-2021 Henry de Valence. All rights reserved.
  - Copyright (c) 2025-2026 The Beneficial AI Foundation. All rights reserved.
- `curve25519-dalek-derive 0.1.1`
  - no copyright line found; authors: not named
- `darling 0.24.1`
  - Copyright (c) 2017 Ted Driggs
- `darling_core 0.24.1`
  - Copyright (c) 2017 Ted Driggs
- `darling_macro 0.24.1`
  - Copyright (c) 2017 Ted Driggs
- `data-encoding 2.11.1`
  - Copyright (c) 2015-2020 Julien Cretin
  - Copyright (c) 2017-2020 Google Inc.
- `data-encoding-macro 0.1.21`
  - Copyright (c) 2015-2020 Julien Cretin
  - Copyright (c) 2017-2020 Google Inc.
- `data-encoding-macro-internal 0.1.19`
  - Copyright (c) 2015-2020 Julien Cretin
  - Copyright (c) 2017-2020 Google Inc.
- `dbus 0.9.12`
  - Copyright 2014-2018 David Henningsson <diwic@ubuntu.com> and other contributors
  - Copyright (c) 2014-2018 David Henningsson <diwic@ubuntu.com> and other contributors
- `der 0.8.3`
  - Copyright (c) 2020-2026 The RustCrypto Project Developers
- `der-parser 10.0.0`
  - Copyright (c) 2017 Pierre Chifflier
- `deranged 0.5.9`
  - Copyright 2024 Jacob Pratt et al.
  - Copyright (c) 2024 Jacob Pratt et al.
- `derive_more 2.1.1`
  - Copyright (c) 2016 Jelte Fennema
- `derive_more-impl 2.1.1`
  - Copyright (c) 2016 Jelte Fennema
- `diatomic-waker 0.2.3`
  - Copyright (c) 2024 Asynchronics and contributors
- `digest 0.10.7`
  - Copyright (c) 2017 Artyom Pavlov
- `digest 0.11.3`
  - Copyright (c) 2017-2025 RustCrypto Developers
  - Copyright (c) 2017 Artyom Pavlov
- `dirs 7.0.0`
  - Copyright (c) 2018-2019 dirs-rs contributors
- `dirs-sys 0.5.0`
  - Copyright (c) 2018-2019 dirs-rs contributors
- `displaydoc 0.2.7`
  - no copyright line found; authors: Jane Lusby <jlusby@yaah.dev>
- `dlopen2 0.8.2`
  - no copyright line found; authors: Szymon Wieloch <szymon.wieloch@gmail.com>, Ahmed Masud <ahmed.masud@saf.ai>, OpenByte <development.openbyte@gmail.com>
- `dlopen2_derive 0.4.3`
  - no copyright line found; authors: Szymon Wieloch <szymon.wieloch@gmail.com>, OpenByte <development.openbyte@gmail.com>
- `document-features 0.2.12`
  - Copyright (c) 2020 Olivier Goffart <ogoffart@sixtyfps.io>
- `dom_query 0.28.0`
  - Copyright (c) 2023 Mykola Humanov
- `dpi 0.1.2`
  - Copyright (c) 2018 Jorge Aparicio
  - Copyright © 2005-2020 Rich Felker, et al.
  - Copyright © 1993,2004 Sun Microsystems or
  - Copyright © 2003-2011 David Schultz or
  - Copyright © 2003-2009 Steven G. Kargl or
  - Copyright © 2003-2009 Bruce D. Evans or
  - Copyright © 2008 Stephen L. Moshier or
  - Copyright © 2017-2018 Arm Limited
- `dtoa 1.0.11`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `dtoa-short 0.3.5`
  - no copyright line found; authors: Xidorn Quan <me@upsuper.org>
- `dunce 1.0.5`
  - no copyright line found; authors: Kornel <kornel@geekhood.net>
- `dyn-clone 1.0.20`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `ed25519 3.0.0`
  - Copyright 2018-2022 RustCrypto Developers
  - Copyright (c) 2018-2026 RustCrypto Developers
- `ed25519-dalek 3.0.0`
  - Copyright (c) 2017-2019 isis agora lovecruft. All rights reserved.
- `either 1.19.0`
  - Copyright (c) 2015
- `embed-resource 3.0.12`
  - Copyright (c) 2017 nabijaczleweli
- `embedded-io 0.4.0`
  - Copyright (c) 2022 The embedded-io authors
- `embedded-io 0.6.1`
  - Copyright (c) 2023 The embedded-io authors
- `endi 1.1.1`
  - no copyright line found; authors: Zeeshan Ali Khan <zeenix@gmail.com>
- `enum-assoc 1.4.2`
  - no copyright line found; authors: Griffin O'Neill <gsoneill1003@gmail.com>
- `enumflags2 0.7.12`
  - Copyright 2017-2023 Maik Klein, Maja Kądziołka
  - Copyright (c) 2017-2023 Maik Klein, Maja Kądziołka
- `enumflags2_derive 0.7.12`
  - Copyright [2017] [Maik Klein]
  - Copyright (c) 2017 Maik Klein
- `equivalent 1.0.3`
  - Copyright (c) 2016--2023
- `erased-serde 0.4.11`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `errno 0.3.14`
  - Copyright (c) 2014 Chris Wong
- `event-listener 5.4.2`
  - no copyright line found; authors: Stjepan Glavina <stjepang@gmail.com>, John Nunley <dev@notgull.net>
- `event-listener-strategy 0.5.4`
  - no copyright line found; authors: John Nunley <dev@notgull.net>
- `fallible-iterator 0.3.0`
  - Copyright (c) 2015 The rust-openssl-verify Developers
- `fallible-streaming-iterator 0.1.9`
  - Copyright (c) 2016 The fallible-streaming-iterator Developers
- `fastbloom 0.17.0`
  - Copyright (c) 2023 Thomas Pendock
- `fastrand 2.5.0`
  - no copyright line found; authors: Stjepan Glavina <stjepang@gmail.com>
- `fdeflate 0.3.7`
  - no copyright line found; authors: The image-rs Developers
- `field-offset 0.3.6`
  - Copyright (c) 2016-2021 Diggory Blake, and other contributors.
- `filetime 0.2.30`
  - Copyright (c) 2014 Alex Crichton
- `find-msvc-tools 0.1.15`
  - Copyright (c) 2014 Alex Crichton
- `fixedbitset 0.5.9`
  - Copyright (c) 2015-2017
- `flate2 1.1.10`
  - Copyright (c) 2014-2026 Alex Crichton
- `flume 0.12.0`
  - no copyright line found; authors: Joshua Barretto <joshua.s.barretto@gmail.com>
- `fnv 1.0.7`
  - Copyright (c) 2017 Contributors
- `foldhash 0.2.0`
  - Copyright (c) 2024 Orson Peters
- `form_urlencoded 1.2.2`
  - Copyright (c) 2013-2016 The rust-url developers
- `fs2 0.4.3`
  - Copyright (c) 2015 The Rust Project Developers
- `futures 0.3.34`
  - Copyright (c) 2016 Alex Crichton
  - Copyright (c) 2017 The Tokio Authors
- `futures-buffered 0.2.14`
  - Copyright (c) 2022 Conrad Ludgate
- `futures-channel 0.3.34`
  - Copyright (c) 2016 Alex Crichton
  - Copyright (c) 2017 The Tokio Authors
- `futures-core 0.3.34`
  - Copyright (c) 2016 Alex Crichton
  - Copyright (c) 2017 The Tokio Authors
- `futures-executor 0.3.34`
  - Copyright (c) 2016 Alex Crichton
  - Copyright (c) 2017 The Tokio Authors
- `futures-io 0.3.34`
  - Copyright (c) 2016 Alex Crichton
  - Copyright (c) 2017 The Tokio Authors
- `futures-lite 2.6.1`
  - Copyright (c) 2016 Alex Crichton
  - Copyright (c) 2017 The Tokio Authors
- `futures-macro 0.3.34`
  - Copyright (c) 2016 Alex Crichton
  - Copyright (c) 2017 The Tokio Authors
- `futures-sink 0.3.34`
  - Copyright (c) 2016 Alex Crichton
  - Copyright (c) 2017 The Tokio Authors
- `futures-task 0.3.34`
  - Copyright (c) 2016 Alex Crichton
  - Copyright (c) 2017 The Tokio Authors
- `futures-util 0.3.34`
  - Copyright (c) 2016 Alex Crichton
  - Copyright (c) 2017 The Tokio Authors
- `gdk 0.18.2`
  - no copyright line found; authors: The gtk-rs Project Developers
- `gdk-pixbuf 0.18.5`
  - no copyright line found; authors: The gtk-rs Project Developers
- `gdk-pixbuf-sys 0.18.0`
  - no copyright line found; authors: The gtk-rs Project Developers
- `gdk-sys 0.18.2`
  - no copyright line found; authors: The gtk-rs Project Developers
- `gdkwayland-sys 0.18.2`
  - no copyright line found; authors: The gtk-rs Project Developers
- `gdkx11 0.18.2`
  - no copyright line found; authors: The gtk-rs Project Developers
- `gdkx11-sys 0.18.2`
  - no copyright line found; authors: The gtk-rs Project Developers
- `genawaiter 0.99.1`
  - no copyright line found; authors: John Simon <john@whatisaph.one>
- `genawaiter-macro 0.99.1`
  - no copyright line found; authors: Devin R <devin.ragotzy@gmail.com>
- `genawaiter-proc-macro 0.99.1`
  - no copyright line found; authors: Devin R <devin.ragotzy@gmail.com>
- `generic-array 0.14.7`
  - Copyright (c) 2015 Bartłomiej Kamiński
- `getrandom 0.2.17`
  - Copyright (c) 2018-2024 The rust-random Project Developers
  - Copyright (c) 2014 The Rust Project Developers
- `getrandom 0.3.4`
  - Copyright (c) 2018-2025 The rust-random Project Developers
  - Copyright (c) 2014 The Rust Project Developers
- `getrandom 0.4.3`
  - Copyright (c) 2018-2026 The rust-random Project Developers
  - Copyright (c) 2014 The Rust Project Developers
- `ghash 0.5.1`
  - Copyright (c) 2019 RustCrypto Developers
- `gio 0.18.4`
  - no copyright line found; authors: The gtk-rs Project Developers
- `gio-sys 0.18.1`
  - no copyright line found; authors: The gtk-rs Project Developers
- `glib 0.18.5`
  - no copyright line found; authors: The gtk-rs Project Developers
- `glib-macros 0.18.5`
  - no copyright line found; authors: The gtk-rs Project Developers
- `glib-sys 0.18.1`
  - no copyright line found; authors: The gtk-rs Project Developers
- `glob 0.3.4`
  - Copyright (c) 2014 The Rust Project Developers
- `gobject-sys 0.18.0`
  - no copyright line found; authors: The gtk-rs Project Developers
- `gtk 0.18.2`
  - no copyright line found; authors: The gtk-rs Project Developers
- `gtk-sys 0.18.2`
  - no copyright line found; authors: The gtk-rs Project Developers
- `gtk3-macros 0.18.2`
  - no copyright line found; authors: The gtk-rs Project Developers
- `h2 0.4.21`
  - Copyright (c) 2017 h2 authors
- `hash32 0.2.1`
  - Copyright (c) 2018 Jorge Aparicio
- `hashbrown 0.12.3`
  - Copyright (c) 2016 Amanieu d'Antras
- `hashbrown 0.14.5`
  - Copyright (c) 2016 Amanieu d'Antras
- `hashbrown 0.17.1`
  - Copyright (c) 2016 Amanieu d'Antras
- `hashlink 0.9.1`
  - This work is derived in part from the `linked-hash-map` crate, Copyright (c) 2015 The Rust Project Developers
- `heapless 0.7.17`
  - Copyright (c) 2017 Jorge Aparicio
- `heck 0.4.1`
  - Copyright (c) 2015 The Rust Project Developers
- `heck 0.5.0`
  - Copyright (c) 2015 The Rust Project Developers
- `hex 0.4.3`
  - Copyright (c) 2013-2014 The Rust Project Developers.
  - Copyright (c) 2015-2020 The rust-hex Developers
- `hkdf 0.13.0`
  - Copyright (c) 2015-2018 Vlad Filippov
  - Copyright (c) 2018-2021 RustCrypto Developers
- `hmac 0.12.1`
  - Copyright (c) 2017 Artyom Pavlov
- `hmac 0.13.0`
  - Copyright (c) 2017 Artyom Pavlov
- `html5ever 0.39.0`
  - Copyright (c) 2014 The html5ever Project Developers
- `http 1.5.0`
  - Copyright 2017 http-rs authors
  - Copyright (c) 2017 http-rs authors
- `http-body 1.1.0`
  - Copyright (c) 2019-2026 Sean McArthur & Hyper Contributors
- `http-body-util 0.1.5`
  - Copyright (c) 2019-2026 Sean McArthur & Hyper Contributors
- `httparse 1.10.1`
  - Copyright (c) 2015-2025 Sean McArthur
- `httpdate 1.0.3`
  - Copyright (c) 2016 Pyfisch
- `hybrid-array 0.4.15`
  - Copyright (c) 2022-2026 The RustCrypto Project Developers
- `hyper 1.12.0`
  - Copyright (c) 2014-2026 Sean McArthur
- `hyper-rustls 0.27.10`
  - Copyright (c) 2016, Joseph Birr-Pixton <jpixton@gmail.com>
  - Copyright (c) 2016 Joseph Birr-Pixton <jpixton@gmail.com>
- `hyper-util 0.1.21`
  - Copyright (c) 2023-2025 Sean McArthur
- `iana-time-zone 0.1.65`
  - Copyright 2020 Andrew Straw
  - Copyright (c) 2020 Andrew D. Straw
- `ico 0.6.0`
  - Copyright (c) 2018 Matthew D. Steele
- `icu_collections 2.4.0`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `icu_locale_core 2.4.0`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `icu_normalizer 2.4.0`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `icu_normalizer_data 2.4.0`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `icu_properties 2.4.0`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `icu_properties_data 2.4.0`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `icu_provider 2.4.0`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `ident_case 1.0.1`
  - no copyright line found; authors: Ted Driggs <ted.driggs@outlook.com>
- `identity-hash 0.1.0`
  - Copyright 2018 Parity Technologies (UK) Ltd.
  - Copyright 2023 Team Offsetting
- `idna 1.1.0`
  - Copyright (c) 2013-2025 The rust-url developers
- `idna_adapter 1.2.2`
  - Copyright (c) The rust-url developers
- `igd-next 0.18.0`
  - Copyright (c) 2015 Simon Bernier St-Pierre
- `indexmap 1.9.3`
  - Copyright (c) 2016--2017
- `indexmap 2.14.2`
  - Copyright (c) 2016--2017
- `infer 0.22.0`
  - Copyright (c) 2019 Bojan
- `inout 0.1.4`
  - Copyright (c) 2022 The RustCrypto Project Developers
  - Copyright (c) 2022 Artyom Pavlov
- `inout 0.2.6`
  - Copyright (c) 2022-2025 The RustCrypto Project Developers
  - Copyright (c) 2022 Artyom Pavlov
- `inplace-vec-builder 0.1.1`
  - no copyright line found; authors: Rüdiger Klaehn <rklaehn@protonmail.com>
- `ipnet 2.12.2`
  - Copyright 2017 Juniper Networks, Inc.
- `iroh 1.5.0`
  - Copyright (c) 2020 Tailscale Inc & AUTHORS.
- `iroh-base 1.5.0`
  - no copyright line found; authors: n0 team
- `iroh-blobs 0.105.0`
  - Copyright [2023] [N0, INC]
  - Copyright 2023 N0, INC.
- `iroh-dns 1.5.0`
  - no copyright line found; authors: n0 team
- `iroh-io 0.6.2`
  - Copyright (c) 2023
- `iroh-metrics 1.0.3`
  - Copyright [2026] [N0, INC]
  - Copyright 2026 N0, INC.
- `iroh-metrics-derive 1.0.1`
  - no copyright line found; authors: Frando <franz@n0.computer>, n0 team
- `iroh-relay 1.5.0`
  - Copyright (c) 2020 Tailscale Inc & AUTHORS.
- `iroh-tickets 1.0.0`
  - Copyright [2026] [N0, INC]
  - Copyright 2026 N0, INC.
- `iroh-util 0.7.0`
  - Copyright [2025] [N0, INC]
  - Copyright 2025 N0, INC.
- `irpc 1.0.0`
  - Copyright [2026] [N0, INC]
  - Copyright 2026 N0, INC.
- `irpc-derive 1.0.0`
  - no copyright line found; authors: Rüdiger Klaehn <rklaehn@protonmail.com>
- `is_terminal_polyfill 1.70.2`
  - Copyright (c) Individual contributors
- `itertools 0.10.5`
  - Copyright (c) 2015
- `itoa 1.0.18`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `javascriptcore-rs 1.1.2`
  - Copyright (c) 2013-2021, The Gtk-rs Project Developers.
  - Copyright (c) 2021, Tauri Programme within The Commons Conservancy.
- `javascriptcore-rs-sys 1.1.1`
  - Copyright (c) 2013-2017, The Gtk-rs Project Developers.
- `jiff 0.2.43`
  - Copyright (c) 2015 Andrew Gallant
- `jiff-core 0.1.5`
  - Copyright (c) 2015 Andrew Gallant
- `json-patch 4.2.0`
  - Copyright (c) 2017 Ivan Dubrov
- `jsonptr 0.7.1`
  - Copyright 2024 Chance Dinkins
  - Copyright (c) 2022 Chance Dinkins
- `keyboard-types 0.8.3`
  - Copyright (c) 2017 Pyfisch
- `keyring 4.2.0`
  - Copyright [2017] [keyring developers]
  - Copyright (c) 2016 keyring Developers
- `keyring-core 1.0.1`
  - Copyright [2017] [keyring developers]
  - Copyright (c) 2016 keyring Developers
- `lazy_static 1.5.1`
  - no copyright line found; authors: Marvin Löbel <loebel.marvin@gmail.com>
- `libappindicator 0.9.0`
  - Copyright (c) 2017-2021 qDot
  - Copyright (c) 2021 Tauri Apps Contributors
- `libappindicator-sys 0.9.0`
  - no copyright line found; authors: not named
- `libc 0.2.191`
  - Copyright (c) The Rust Project Developers
- `libdbus-sys 0.2.7`
  - Copyright 2014-2018 David Henningsson <diwic@ubuntu.com> and other contributors
  - Copyright (c) 2014-2018 David Henningsson <diwic@ubuntu.com> and other contributors
- `libloading 0.7.4`
  - Copyright © 2015, Simonas Kazlauskas
- `libm 0.2.16`
  - Copyright (c) 2018 Jorge Aparicio
  - Copyright © 2005-2020 Rich Felker, et al.
  - Copyright © 1993,2004 Sun Microsystems or
  - Copyright © 2003-2011 David Schultz or
  - Copyright © 2003-2009 Steven G. Kargl or
  - Copyright © 2003-2009 Bruce D. Evans or
  - Copyright © 2008 Stephen L. Moshier or
  - Copyright © 2017-2018 Arm Limited
- `libsqlite3-sys 0.30.1`
  - Copyright (c) 2014-2021 The rusqlite developers
- `lightningcss 1.0.0-alpha.72`
  - no copyright line found; authors: Devon Govett <devongovett@gmail.com>
- `lightningcss-derive 1.0.0-alpha.43`
  - no copyright line found; authors: Devon Govett <devongovett@gmail.com>
- `linux-raw-sys 0.12.1`
  - no copyright line found; authors: Dan Gohman <dev@sunfishcode.online>
- `litemap 0.8.3`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `litrs 1.1.0`
  - Copyright (c) 2020 Project Developers
- `lock_api 0.4.14`
  - Copyright (c) 2016 The Rust Project Developers
- `log 0.4.34`
  - Copyright (c) 2014 The Rust Project Developers
- `lru 0.18.5`
  - Copyright (c) 2016 Jerome Froelich
- `lru 0.19.2`
  - Copyright (c) 2016 Jerome Froelich
- `lru-slab 0.1.3`
  - Copyright (c) 2024 The lru-slab Developers
- `lua-src 551.0.2`
  - Copyright (c) 2020 Aleksandr Orlenko
  - Copyright © 1994–2017 Lua.org, PUC-Rio.
  - define LUA_COPYRIGHT LUA_RELEASE " Copyright (C) 1994-2026 Lua.org, PUC-Rio"
  - Copyright (C) 1994-2026 Lua.org, PUC-Rio.
- `luajit-src 210.7.4+c6ffc14`
  - Copyright (c) 2020-2025 Aleksandr Orlenko
- `lzma-rust2 0.23.0`
  - no copyright line found; authors: not named
- `mac-addr 0.3.0`
  - Copyright (c) 2025 shellrow
- `mainline 8.0.1`
  - Copyright (c) 2021 raptorswing
- `markup5ever 0.39.0`
  - Copyright (c) 2014 The html5ever Project Developers
- `memchr 2.8.3`
  - Copyright (c) 2015 Andrew Gallant
- `memoffset 0.9.1`
  - Copyright (c) 2017 Gilad Naaman
- `mime 0.3.17`
  - Copyright (c) 2014 Sean McArthur
- `minimal-lexical 0.2.1`
  - Copyright (c) 2009 The Go Authors. All rights reserved.
- `minisign 0.10.0`
  - Copyright (c) 2019-2025 Frank Denis
  - Copyright (c) 2017 Daniel Rangel
  - Copyright (c) 2006-2009 Graydon Hoare
  - Copyright (c) 2009-2013 Mozilla Foundation
- `minisign-verify 0.3.0`
  - Copyright (c) 2019-2025 Frank Denis
  - Copyright (c) 2006-2009 Graydon Hoare
  - Copyright (c) 2009-2013 Mozilla Foundation
- `miniz_oxide 0.8.9`
  - Copyright 2013-2014 RAD Game Tools and Valve Software
  - Copyright 2010-2014 Rich Geldreich and Tenacious Software LLC
  - Copyright (c) 2017 Frommi
  - Copyright (c) 2017-2024 oyvindln
  - Copyright (c) 2020 Frommi
- `miniz_oxide 0.9.1`
  - Copyright 2013-2014 RAD Game Tools and Valve Software
  - Copyright 2010-2014 Rich Geldreich and Tenacious Software LLC
  - Copyright (c) 2017 Frommi
  - Copyright (c) 2017-2024 oyvindln
  - Copyright (c) 2020 Frommi
- `mio 1.2.4`
  - Copyright (c) 2014 Carl Lerche and other MIO contributors
- `mlua 0.12.2`
  - Copyright (c) 2019-2021 A. Orlenko
  - Copyright (c) 2017 rlua
- `mlua-sys 0.13.0`
  - no copyright line found; authors: Aleksandr Orlenko <zxteam@pm.me>
- `muda 0.20.0`
  - Copyright (c) 2022-2022 Tauri Programme within The Commons Conservancy
  - PackageCopyrightText: 2020-2022, The Tauri Programme in the Commons Conservancy
- `n0-dns-resolver 0.1.1`
  - Copyright [2025] [N0, INC]
  - Copyright 2025 N0, INC.
- `n0-error 1.0.3`
  - Copyright [2026] [N0, INC]
  - Copyright 2026 N0, INC.
- `n0-error-macros 1.0.3`
  - no copyright line found; authors: Frando <franz@n0.computer>, n0 team
- `n0-future 0.3.2`
  - Copyright [2023] [N0, INC]
  - Copyright 2023 N0, INC.
- `n0-watcher 1.0.1`
  - Copyright [2026] [N0, INC]
  - Copyright 2026 N0, INC.
- `nested_enum_utils 0.2.3`
  - Copyright [2023] [N0, INC]
  - Copyright 2023 N0, INC.
- `netdev 0.47.0`
  - Copyright (c) 2021-2026 shellrow
- `netlink-packet-core 0.9.0`
  - no copyright line found; authors: Corentin Henry <corentinhenry@gmail.com>
- `netlink-packet-route 0.33.0`
  - no copyright line found; authors: Corentin Henry <corentinhenry@gmail.com>
- `netlink-proto 0.13.0`
  - no copyright line found; authors: Corentin Henry <corentinhenry@gmail.com>
- `netlink-sys 0.9.0`
  - no copyright line found; authors: Corentin Henry <corentinhenry@gmail.com>
- `netwatch 0.20.2`
  - no copyright line found; authors: n0 team
- `new_debug_unreachable 1.0.6`
  - Copyright (c) 2015 Jonathan Reem
- `nix 0.32.0`
  - Copyright (c) 2015 Carl Lerche + nix-rust Authors
- `nom 7.1.3`
  - Copyright (c) 2014-2019 Geoffroy Couprie
- `noq 1.5.0`
  - Copyright [2025] [The quinn developers]
  - Copyright [2025] [N0, Inc]
  - Copyright (c) 2018-2025 The quinn Developers
  - Copyright (c) 2025 N0, Inc.
- `noq-proto 1.5.0`
  - Copyright [2025] [The quinn developers]
  - Copyright [2025] [N0, Inc]
  - Copyright (c) 2018-2025 The quinn Developers
  - Copyright (c) 2025 N0, Inc.
- `noq-udp 1.5.0`
  - Copyright [2025] [The quinn developers]
  - Copyright [2025] [N0, Inc]
  - Copyright (c) 2018-2025 The quinn Developers
  - Copyright (c) 2025 N0, Inc.
- `num 0.4.3`
  - Copyright (c) 2014 The Rust Project Developers
- `num-bigint 0.4.8`
  - Copyright (c) 2014 The Rust Project Developers
- `num-complex 0.4.6`
  - Copyright (c) 2014 The Rust Project Developers
- `num-conv 0.2.2`
  - Copyright (c) Jacob Pratt
- `num-integer 0.1.47`
  - Copyright (c) 2014 The Rust Project Developers
- `num-iter 0.1.46`
  - Copyright (c) 2014 The Rust Project Developers
- `num-rational 0.4.2`
  - Copyright (c) 2014 The Rust Project Developers
- `num-traits 0.2.19`
  - Copyright (c) 2014 The Rust Project Developers
- `num_enum 0.7.6`
  - Copyright (c) 2018, Daniel Wagner-Hall
- `num_enum_derive 0.7.6`
  - Copyright (c) 2018, Daniel Wagner-Hall
- `oid-registry 0.8.1`
  - Copyright (c) 2017 Pierre Chifflier
- `once_cell 1.21.4`
  - no copyright line found; authors: Aleksey Kladov <aleksey.kladov@gmail.com>
- `opaque-debug 0.3.1`
  - Copyright (c) 2018-2024 The RustCrypto Project Developers
- `openssl-probe 0.2.2`
  - Copyright (c) 2014 Alex Crichton
- `option-ext 0.2.0`
  - no copyright line found; authors: Simon Ochsenreither <simon@ochsenreither.de>
- `ordered-stream 0.2.0`
  - no copyright line found; authors: Daniel De Graaf <code@danieldg.net>, Zeeshan Ali Khan <zeeshanak@gnome.org>
- `pango 0.18.3`
  - no copyright line found; authors: The gtk-rs Project Developers
- `pango-sys 0.18.0`
  - no copyright line found; authors: The gtk-rs Project Developers
- `papaya 0.2.5`
  - no copyright line found; authors: Ibraheem Ahmed <ibraheem@ibraheem.ca>
- `parcel_selectors 0.28.3`
  - no copyright line found; authors: The Servo Project Developers
- `parking 2.2.1`
  - Copyright 2014-2020 The Rust Project Developers
- `parking_lot 0.12.5`
  - Copyright (c) 2016 The Rust Project Developers
- `parking_lot_core 0.9.12`
  - Copyright (c) 2016 The Rust Project Developers
- `pastey 0.1.1`
  - no copyright line found; authors: Aditya Kumar <git@adityais.dev>, David Tolnay <dtolnay@gmail.com>
- `pathdiff 0.2.3`
  - Copyright 2017 The Rust Project Developers
- `pbkdf2 0.12.2`
  - Copyright (c) 2017 Artyom Pavlov
  - Copyright (c) 2018-2023 The RustCrypto Project Developers
- `pem 4.0.0`
  - Copyright (c) 2016 Jonathan Creekmore
- `pem-rfc7468 1.0.0`
  - Copyright (c) 2021-2025 The RustCrypto Project Developers
- `percent-encoding 2.3.2`
  - Copyright (c) 2013-2025 The rust-url developers
- `phf 0.11.3`
  - Copyright (c) 2014-2022 Steven Fackler, Yuki Okushi
- `phf 0.13.1`
  - Copyright (c) 2014-2022 Steven Fackler, Yuki Okushi
- `phf_codegen 0.11.3`
  - Copyright (c) 2014-2022 Steven Fackler, Yuki Okushi
- `phf_codegen 0.13.1`
  - Copyright (c) 2014-2022 Steven Fackler, Yuki Okushi
- `phf_generator 0.11.3`
  - Copyright (c) 2014-2022 Steven Fackler, Yuki Okushi
- `phf_generator 0.13.1`
  - Copyright (c) 2014-2022 Steven Fackler, Yuki Okushi
- `phf_macros 0.13.1`
  - Copyright (c) 2014-2022 Steven Fackler, Yuki Okushi
- `phf_shared 0.11.3`
  - Copyright (c) 2014-2022 Steven Fackler, Yuki Okushi
- `phf_shared 0.13.1`
  - Copyright (c) 2014-2022 Steven Fackler, Yuki Okushi
- `pin-project 1.2.0`
  - no copyright line found; authors: not named
- `pin-project-internal 1.2.0`
  - no copyright line found; authors: not named
- `pin-project-lite 0.2.17`
  - no copyright line found; authors: not named
- `piper 0.2.5`
  - no copyright line found; authors: Stjepan Glavina <stjepang@gmail.com>, John Nunley <dev@notgull.net>
- `pkarr 9.0.0`
  - Copyright (c) 2023
- `pkcs8 0.11.0`
  - Copyright (c) 2020-2026 The RustCrypto Project Developers
- `pkg-config 0.3.34`
  - Copyright (c) 2014 Alex Crichton
- `plist 1.10.3`
  - Copyright (c) 2015 Edward Barnard
- `png 0.18.1`
  - Copyright (c) 2015 nwin
- `polling 3.11.0`
  - no copyright line found; authors: Stjepan Glavina <stjepang@gmail.com>, John Nunley <dev@notgull.net>
- `polyval 0.6.2`
  - Copyright (c) 2019-2023 RustCrypto Developers
- `portable-atomic 1.15.0`
  - no copyright line found; authors: not named
- `portmapper 0.20.2`
  - no copyright line found; authors: n0 team
- `positioned-io 0.3.5`
  - Copyright (c) 2016 Dave Vasilevsky
- `postcard 1.2.0`
  - Copyright (c) 2019 Anthony James Munns
- `postcard-derive 0.2.3`
  - Copyright (c) 2019 Anthony James Munns
- `potential_utf 0.1.6`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `powerfmt 0.2.1`
  - Copyright 2023 Jacob Pratt et al.
  - Copyright (c) 2023 Jacob Pratt et al.
- `ppv-lite86 0.2.21`
  - Copyright 2019 The CryptoCorrosion Contributors
  - Copyright (c) 2019 The CryptoCorrosion Contributors
- `precomputed-hash 0.1.1`
  - Copyright (c) 2017 Emilio Cobos Álvarez
- `proc-macro-crate 1.3.1`
  - no copyright line found; authors: Bastian Köcher <git@kchr.de>
- `proc-macro-crate 2.0.2`
  - no copyright line found; authors: Bastian Köcher <git@kchr.de>
- `proc-macro-crate 3.5.0`
  - no copyright line found; authors: Bastian Köcher <git@kchr.de>
- `proc-macro-error 0.4.12`
  - Copyright 2019 CreepySkeleton <creepy-skeleton@yandex.ru>
  - Copyright (c) 2019 CreepySkeleton
- `proc-macro-error 1.0.4`
  - Copyright 2019-2020 CreepySkeleton <creepy-skeleton@yandex.ru>
  - Copyright (c) 2019-2020 CreepySkeleton
- `proc-macro-error-attr 0.4.12`
  - Copyright 2019-2020 CreepySkeleton <creepy-skeleton@yandex.ru>
  - Copyright (c) 2019-2020 CreepySkeleton
- `proc-macro-error-attr 1.0.4`
  - Copyright 2019-2020 CreepySkeleton <creepy-skeleton@yandex.ru>
  - Copyright (c) 2019-2020 CreepySkeleton
- `proc-macro-hack 0.5.20+deprecated`
  - Copyright (c) 2018 David Tolnay
- `proc-macro2 1.0.107`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>, Alex Crichton <alex@alexcrichton.com>
- `quick-xml 0.42.0`
  - Copyright (c) 2016 Johann Tuffe
- `quote 1.0.47`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `rand 0.10.3`
  - Copyright 2018 Developers of the Rand project
  - Copyright (c) 2014 The Rust Project Developers
- `rand 0.8.8`
  - Copyright 2018 Developers of the Rand project
  - Copyright (c) 2014 The Rust Project Developers
- `rand 0.9.5`
  - Copyright 2018 Developers of the Rand project
  - Copyright (c) 2014 The Rust Project Developers
- `rand_chacha 0.9.0`
  - Copyright 2018 Developers of the Rand project
  - Copyright (c) 2014 The Rust Project Developers
- `rand_core 0.10.1`
  - Copyright (c) 2018-2026 The Rand Project Developers
- `rand_core 0.6.4`
  - Copyright 2018 Developers of the Rand project
  - Copyright (c) 2014 The Rust Project Developers
- `rand_core 0.9.5`
  - Copyright 2018 Developers of the Rand project
  - Copyright (c) 2014 The Rust Project Developers
- `rand_pcg 0.10.3`
  - Copyright (c) 2014-2017 Melissa O'Neill and PCG Project contributors
  - Copyright 2018 Developers of the Rand project
- `range-collections 0.4.6`
  - Copyright (c) 2019 Rüdiger Klaehn
- `raw-window-handle 0.6.2`
  - Copyright (c) 2019 Osspial
  - Copyright (c) 2020 Osspial
- `rcgen 0.14.10`
  - Copyright (c) 2019-2026 est31 <MTest31@outlook.com> and contributors
- `redb 4.6.0`
  - Copyright (c) 2021 Christopher Berner
- `ref-cast 1.0.27`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `ref-cast-impl 1.0.27`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `reflink-copy 0.1.33`
  - no copyright line found; authors: Jiahao XU <Jiahao_XU@outlook.com>
- `regex 1.13.1`
  - Copyright (c) 2014 The Rust Project Developers
- `regex-automata 0.4.18`
  - Copyright (c) 2014 The Rust Project Developers
- `regex-syntax 0.8.11`
  - Copyright (c) 2014 The Rust Project Developers
- `reqwest 0.13.5`
  - Copyright 2016 Sean McArthur
  - Copyright (c) 2016-2026 Sean McArthur
- `rfd 0.17.2`
  - Copyright (c) 2022 Bartłomiej Maryńczak
- `ring 0.17.14`
  - Copyright (c) 2009 The Go Authors. All rights reserved.
  - Copyright 2015 The Chromium Authors. All rights reserved.
  - Copyright 2015-2025 Brian Smith.
- `rpassword 7.5.4`
  - no copyright line found; authors: Conrad Kleinespel <conradk@conradk.com>
- `rtoolbox 0.0.6`
  - no copyright line found; authors: Conrad Kleinespel <conradk@conradk.com>
- `rusqlite 0.32.1`
  - Copyright (c) 2014-2021 The rusqlite developers
- `rustc-hash 2.1.3`
  - no copyright line found; authors: The Rust Project Developers
- `rustc_version 0.4.1`
  - Copyright (c) 2016 The Rust Project Developers
- `rusticata-macros 4.1.0`
  - Copyright (c) 2017 Pierre Chifflier
- `rustix 1.1.6`
  - no copyright line found; authors: Dan Gohman <dev@sunfishcode.online>, Jakub Konka <kubkon@jakubkonka.com>
- `rustls 0.23.46`
  - Copyright (c) 2016, Joseph Birr-Pixton <jpixton@gmail.com>
  - Copyright (c) 2016 Joseph Birr-Pixton <jpixton@gmail.com>
- `rustls-native-certs 0.8.5`
  - Copyright (c) 2016, Joseph Birr-Pixton <jpixton@gmail.com>
  - Copyright (c) 2016 Joseph Birr-Pixton <jpixton@gmail.com>
- `rustls-pki-types 1.15.1`
  - Copyright 2023 Dirkjan Ochtman
  - Copyright (c) 2023 Dirkjan Ochtman <dirkjan@ochtman.nl>
- `rustls-platform-verifier 0.7.1`
  - Copyright (c) 2022 1Password
- `rustls-webpki 0.103.16`
  - Copyright 2015 Brian Smith.
- `rustversion 1.0.23`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `ryu 1.0.23`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `salsa20 0.10.2`
  - Copyright (c) 2019 Eric McCorkle
- `same-file 1.0.6`
  - Copyright (c) 2017 Andrew Gallant
- `schemars 0.8.22`
  - Copyright (c) 2019 Graham Esau
- `schemars 0.9.0`
  - Copyright (c) 2019 Graham Esau
- `schemars 1.2.3`
  - Copyright (c) 2019 Graham Esau
- `schemars_derive 0.8.22`
  - Copyright (c) 2019 Graham Esau
- `scopeguard 1.2.0`
  - Copyright (c) 2016-2019 Ulrik Sverdrup "bluss" and scopeguard developers
- `scrypt 0.11.0`
  - Copyright (c) 2021-2023 The RustCrypto Project Developers
- `secret-service 5.2.0`
  - Copyright (c) 2025 secret-service Developers
- `seize 0.5.1`
  - Copyright (c) 2022 Ibraheem Ahmed
- `selectors 0.38.0`
  - no copyright line found; authors: The Servo Project Developers
- `self_cell 1.3.0`
  - no copyright line found; authors: Lukas Bergdoll <lukas.bergdoll@gmail.com>
- `semver 1.0.28`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `serde 1.0.229`
  - no copyright line found; authors: Erick Tryzelaar <erick.tryzelaar@gmail.com>, David Tolnay <dtolnay@gmail.com>
- `serde-untagged 0.1.9`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `serde_bencode 0.2.4`
  - Copyright (c) 2014 Ty Overby
- `serde_bytes 0.11.19`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `serde_core 1.0.229`
  - no copyright line found; authors: Erick Tryzelaar <erick.tryzelaar@gmail.com>, David Tolnay <dtolnay@gmail.com>
- `serde_derive 1.0.229`
  - no copyright line found; authors: Erick Tryzelaar <erick.tryzelaar@gmail.com>, David Tolnay <dtolnay@gmail.com>
- `serde_derive_internals 0.29.1`
  - no copyright line found; authors: Erick Tryzelaar <erick.tryzelaar@gmail.com>, David Tolnay <dtolnay@gmail.com>
- `serde_json 1.0.154`
  - no copyright line found; authors: not named
- `serde_repr 0.1.21`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `serde_spanned 0.6.9`
  - Copyright (c) Individual contributors
- `serde_spanned 1.1.2`
  - Copyright Individual contributors
  - Copyright (c) Individual contributors
- `serde_with 3.24.0`
  - Copyright (c) 2015
- `serde_with_macros 3.24.0`
  - Copyright (c) 2015
- `serdect 0.4.3`
  - Copyright (c) 2022-2025 The RustCrypto Project Developers
- `serialize-to-javascript 0.1.2`
  - Copyright (c) 2021 Chip Reed
- `serialize-to-javascript-impl 0.1.2`
  - Copyright (c) 2021 Chip Reed
- `servo_arc 0.4.3`
  - no copyright line found; authors: The Servo Project Developers
- `sevenz-rust2 0.24.1`
  - no copyright line found; authors: not named
- `sha1 0.10.7`
  - Copyright (c) 2006-2009 Graydon Hoare
  - Copyright (c) 2009-2013 Mozilla Foundation
  - Copyright (c) 2016 Artyom Pavlov
- `sha1_smol 1.0.1`
  - Copyright (c) 2018, the respective contributors, as shown by the AUTHORS file.
  - Copyright (c) 2006-2009 Graydon Hoare
  - Copyright (c) 2009-2013 Mozilla Foundation
- `sha2 0.10.9`
  - Copyright (c) 2006-2009 Graydon Hoare
  - Copyright (c) 2009-2013 Mozilla Foundation
  - Copyright (c) 2016 Artyom Pavlov
- `sha2 0.11.1`
  - Copyright (c) 2016-2026 The RustCrypto Project Developers
  - Copyright (c) 2016 Artyom Pavlov
  - Copyright (c) 2009-2013 Mozilla Foundation
  - Copyright (c) 2006-2009 Graydon Hoare
- `shlex 2.0.1`
  - Copyright 2015 Nicholas Allegra (comex).
  - Copyright (c) 2015 Nicholas Allegra (comex).
- `signal-hook-registry 1.4.8`
  - Copyright (c) 2017 tokio-jsonrpc developers
- `signature 3.0.0`
  - Copyright (c) 2018-2026 RustCrypto Developers
- `simd-adler32 0.3.10`
  - Copyright (c) [2021] [Marvin Countryman]
- `simdutf8 0.1.5`
  - no copyright line found; authors: Hans Kratz <hans@appfour.com>
- `simple-dns 0.12.0`
  - Copyright (c) 2021 Ilson Roberto Balliego Junior
- `simple-dns 0.13.1`
  - Copyright (c) 2021 Ilson Roberto Balliego Junior
- `siphasher 1.0.4`
  - Copyright 2012-2016 The Rust Project Developers.
  - Copyright 2016-2026 Frank Denis.
- `slab 0.4.12`
  - Copyright (c) 2019 Carl Lerche
- `slotmap 1.1.1`
  - Copyright (c) 2021 Orson Peters <orsonpeters@gmail.com>
- `smallvec 1.16.4`
  - Copyright (c) 2018 The Servo Project Developers
- `socket2 0.6.5`
  - Copyright (c) 2014 Alex Crichton
- `sorted-index-buffer 0.2.1`
  - Copyright [2025] [N0, INC]
  - Copyright 2025 N0, INC.
- `soup3 0.5.0`
  - Copyright (c) 2013-2017, The Gtk-rs Project Developers.
- `soup3-sys 0.5.0`
  - Copyright (c) 2013-2017, The Gtk-rs Project Developers.
- `spez 0.1.2`
  - Copyright (c) 2020, Mara Bos <m-ou.se@m-ou.se>
- `spin 0.10.1`
  - Copyright (c) 2014 Mathijs van de Nes
- `spin 0.9.9`
  - Copyright (c) 2014 Mathijs van de Nes
- `spki 0.8.1`
  - Copyright (c) 2021-2026 The RustCrypto Project Developers
- `stable_deref_trait 1.2.1`
  - Copyright (c) 2017 Robert Grosse
- `static_vcruntime 3.0.0`
  - Copyright (c) 2021 Chris Denton.
- `string_cache 0.9.0`
  - Copyright (c) 2012-2013 Mozilla Foundation
- `string_cache_codegen 0.6.1`
  - Copyright (c) 2012-2013 Mozilla Foundation
- `strsim 0.11.1`
  - Copyright (c) 2015 Danny Guo
  - Copyright (c) 2016 Titus Wormer <tituswormer@gmail.com>
  - Copyright (c) 2018 Akash Kurdekar
- `strum 0.28.0`
  - Copyright (c) 2019 Peter Glotfelty
- `strum_macros 0.28.0`
  - Copyright (c) 2019 Peter Glotfelty
- `subtle 2.6.1`
  - Copyright (c) 2016-2017 Isis Agora Lovecruft, Henry de Valence. All rights reserved.
  - Copyright (c) 2016-2024 Isis Agora Lovecruft. All rights reserved.
- `syn 1.0.109`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `syn 2.0.119`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `syn 3.0.9`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `syn-mid 0.5.4`
  - no copyright line found; authors: not named
- `sync_wrapper 1.0.2`
  - no copyright line found; authors: Actyx AG <developer@actyx.io>
- `synstructure 0.13.2`
  - Copyright 2016 Nika Layzell
- `synstructure 0.14.0`
  - Copyright 2016 Nika Layzell
- `system-deps 6.2.2`
  - no copyright line found; authors: Guillaume Desmottes <guillaume.desmottes@collabora.com>, Josh Triplett <josh@joshtriplett.org>
- `tao 0.37.2`
  - PackageCopyrightText: 2021-2023, The Tauri Programme in the Commons Conservancy
- `tar 0.4.47`
  - Copyright (c) The tar-rs Project Contributors
- `target-lexicon 0.12.16`
  - no copyright line found; authors: Dan Gohman <sunfish@mozilla.com>
- `tauri 2.12.5`
  - Copyright (c) 2017 - Present Tauri Apps Contributors
- `tauri-build 2.7.4`
  - Copyright (c) 2017 - Present Tauri Apps Contributors
- `tauri-codegen 2.7.4`
  - Copyright (c) 2017 - Present Tauri Apps Contributors
- `tauri-macros 2.7.4`
  - Copyright (c) 2017 - Present Tauri Apps Contributors
- `tauri-plugin 2.7.2`
  - no copyright line found; authors: Tauri Programme within The Commons Conservancy
- `tauri-plugin-dialog 2.8.4`
  - PackageCopyrightText: 2019-2022, The Tauri Programme in the Commons Conservancy
  - Copyright (c) 2017 - Present Tauri Apps Contributors
- `tauri-plugin-fs 2.7.1`
  - PackageCopyrightText: 2019-2022, The Tauri Programme in the Commons Conservancy
  - Copyright (c) 2017 - Present Tauri Apps Contributors
- `tauri-plugin-single-instance 2.5.5`
  - PackageCopyrightText: 2019-2022, The Tauri Programme in the Commons Conservancy
  - Copyright (c) 2017 - Present The Tauri Programme in the Commons Conservancy
- `tauri-plugin-updater 2.14.1`
  - PackageCopyrightText: 2019-2022, The Tauri Programme in the Commons Conservancy
  - Copyright (c) 2017 - Present Tauri Apps Contributors
- `tauri-runtime 2.12.2`
  - Copyright (c) 2017 - Present Tauri Apps Contributors
- `tauri-runtime-wry 2.12.3`
  - Copyright (c) 2017 - Present Tauri Apps Contributors
- `tauri-utils 2.10.2`
  - Copyright (c) 2017 - Present Tauri Apps Contributors
- `tauri-winres 0.3.7`
  - Copyright (c) 2023 - Present Tauri Apps Contributors
  - Copyright (c) 2016 Max Resch
- `tempfile 3.27.0`
  - Copyright (c) 2015 Steven Allen
- `tendril 0.5.1`
  - Copyright (c) 2015 Keegan McAllister
- `thiserror 1.0.69`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `thiserror 2.0.21`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `thiserror-impl 1.0.69`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `thiserror-impl 2.0.21`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `time 0.3.55`
  - Copyright (c) Jacob Pratt et al.
- `time-core 0.1.9`
  - Copyright (c) Jacob Pratt et al.
- `time-macros 0.2.32`
  - Copyright (c) Jacob Pratt et al.
- `tinystr 0.8.5`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `tinyvec 1.13.3`
  - Copyright (c) 2019 Daniel "Lokathor" Gee.
- `tokio 1.54.1`
  - Copyright (c) Tokio Contributors
- `tokio-macros 2.7.2`
  - Copyright (c) 2019 Yoshua Wuyts
  - Copyright (c) Tokio Contributors
- `tokio-rustls 0.26.6`
  - Copyright 2017 quininer kel
  - Copyright (c) 2017 quininer kel
- `tokio-stream 0.1.19`
  - Copyright (c) Tokio Contributors
- `tokio-util 0.7.20`
  - Copyright (c) Tokio Contributors
- `tokio-websockets 0.13.3`
  - Copyright (c) 2021 Jens Reidel
- `toml 0.8.2`
  - Copyright (c) Individual contributors
- `toml 1.2.0+spec-1.1.0`
  - Copyright Individual contributors
  - Copyright (c) Individual contributors
- `toml_datetime 0.6.3`
  - Copyright (c) 2014 Alex Crichton
- `toml_datetime 1.1.2+spec-1.1.0`
  - Copyright Individual contributors
  - Copyright (c) Individual contributors
- `toml_edit 0.19.15`
  - Copyright (c) Individual contributors
- `toml_edit 0.20.2`
  - Copyright (c) Individual contributors
- `toml_edit 0.25.18+spec-1.1.0`
  - Copyright Individual contributors
  - Copyright (c) Individual contributors
- `toml_parser 1.1.5+spec-1.1.0`
  - Copyright Individual contributors
  - Copyright (c) Individual contributors
- `toml_writer 1.2.0+spec-1.1.0`
  - Copyright Individual contributors
  - Copyright (c) Individual contributors
- `tower 0.5.3`
  - Copyright (c) 2019 Tower Contributors
- `tower-http 0.6.11`
  - Copyright (c) 2019-2021 Tower Contributors
- `tower-layer 0.3.3`
  - Copyright (c) 2019 Tower Contributors
- `tower-service 0.3.3`
  - Copyright (c) 2019 Tower Contributors
- `tracing 0.1.44`
  - Copyright (c) 2019 Tokio Contributors
- `tracing-attributes 0.1.31`
  - Copyright (c) 2019 Tokio Contributors
- `tracing-core 0.1.36`
  - Copyright (c) 2019 Tokio Contributors
- `tray-icon 0.25.1`
  - Copyright (c) 2022-2022 Tauri Programme within The Commons Conservancy
  - PackageCopyrightText: 2020-2022, The Tauri Programme in the Commons Conservancy
- `try-lock 0.2.5`
  - Copyright (c) 2018-2023 Sean McArthur
  - Copyright (c) 2016 Alex Crichton
- `tungstenite 0.27.0`
  - Copyright (c) 2017 Alexey Galakhov
  - Copyright (c) 2016 Jason Housley
- `typeid 1.0.3`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `typenum 1.20.1`
  - Copyright 2014 Paho Lurie-Gregg
  - Copyright (c) 2014 Paho Lurie-Gregg
- `unicode-ident 1.0.27`
  - Copyright © 1991-2023 Unicode, Inc.
- `unicode-segmentation 1.13.3`
  - Copyright (c) 2015 The Rust Project Developers
- `unicode-xid 0.2.6`
  - Copyright (c) 2015 The Rust Project Developers
- `universal-hash 0.5.1`
  - Copyright (c) 2019-2020 RustCrypto Developers
- `untrusted 0.9.0`
  - Copyright 2015-2016 Brian Smith.
- `ureq 3.5.0`
  - Copyright (c) 2019 Martin Algesten
- `ureq-proto 0.6.5`
  - Copyright 2022 Martin Algesten
- `url 2.5.8`
  - Copyright (c) 2013-2025 The rust-url developers
- `urlpattern 0.6.0`
  - Copyright (c) 2021 the Deno authors
- `utf-8 0.7.6`
  - no copyright line found; authors: Simon Sapin <simon.sapin@exyr.org>
- `utf8-zero 0.8.1`
  - no copyright line found; authors: Simon Sapin <simon.sapin@exyr.org>, Martin Algesten <martin@algesten.se>
- `utf8_iter 1.1.0`
  - Copyright Mozilla Foundation
- `utf8parse 0.2.2`
  - Copyright (c) 2016 Joe Wilm
- `utf_types 1.0.0`
  - Copyright Mozilla Foundation
- `uuid 1.29.0`
  - Copyright (c) 2014 The Rust Project Developers
  - Copyright (c) 2018 Ashley Mannix, Christopher Armstrong, Dylan DPC, Hunar Roop Kahlon
- `vcpkg 0.2.15`
  - Copyright (c) 2017 Jim McGrath
- `version-compare 0.2.1`
  - Copyright (c) 2017 Tim Visée
- `version_check 0.9.5`
  - Copyright (c) 2017-2018 Sergio Benitez
- `walkdir 2.5.0`
  - Copyright (c) 2015 Andrew Gallant
- `want 0.3.2`
  - Copyright (c) 2018-2019 Sean McArthur
- `web-time 1.1.0`
  - Copyright 2023 dAxpeDDa
  - Copyright (c) 2023 dAxpeDDa
- `web_atoms 0.2.6`
  - Copyright (c) 2014 The html5ever Project Developers
- `webkit2gtk 2.0.2`
  - Copyright (c) 2016 Boucher, Antoni <bouanto@zoho.com>
  - Copyright (c) 2017-2021, The Gtk-rs Project Developers.
  - Copyright (c) 2021, Tauri Programme within The Commons Conservancy
- `webkit2gtk-sys 2.0.2`
  - Copyright (c) 2016 Boucher, Antoni <bouanto@zoho.com>
- `webpki-roots 0.26.11`
  - no copyright line found; authors: not named
- `webpki-roots 1.0.11`
  - no copyright line found; authors: not named
- `which 8.0.6`
  - Copyright (c) 2015 fangyuanziti
- `winnow 0.5.40`
  - no copyright line found; authors: not named
- `winnow 1.0.4`
  - no copyright line found; authors: not named
- `writeable 0.6.4`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `wry 0.57.2`
  - Copyright (c) 2020-2023 Ngo Iok Ui & Tauri Programme within The Commons Conservancy
  - PackageCopyrightText: 2020-2023, The Tauri Programme in the Commons Conservancy
- `x11 2.21.0`
  - no copyright line found; authors: daggerbot <daggerbot@gmail.com>, Erle Pereira <erle@erlepereira.com>, AltF02 <contact@altf2.dev>
- `x11-dl 2.21.0`
  - no copyright line found; authors: daggerbot <daggerbot@gmail.com>, Erle Pereira <erle@erlepereira.com>, AltF02 <contact@altf2.dev>
- `x509-parser 0.18.1`
  - Copyright (c) 2017 Pierre Chifflier
- `xattr 1.7.0`
  - Copyright (c) 2015 Steven Allen
- `xml-rs 0.8.29`
  - Copyright (c) 2014 Vladimir Matveev
- `xmltree 0.10.3`
  - Copyright (c) 2015 Andrew Chin
- `yasna 0.6.0`
  - Copyright (c) 2016 Masaki Hara
- `yoke 0.8.4`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `yoke-derive 0.8.4`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `zbus 5.19.0`
  - Copyright (c) 2024 Zeeshan Ali Khan & zbus contributors
- `zbus-secret-service-keyring-store 1.0.1`
  - Copyright [2017] [keyring developers]
  - Copyright (c) 2016 keyring Developers
- `zbus_macros 5.19.0`
  - Copyright (c) 2024 Zeeshan Ali Khan & zbus contributors
- `zbus_names 4.3.5`
  - Copyright (c) 2024 Zeeshan Ali Khan & zbus contributors
- `zcheapstr 1.2.0`
  - Copyright (c) 2026 Zeeshan Ali Khan & zcheapstr contributors
- `zerocopy 0.8.63`
  - Copyright 2023 The Fuchsia Authors
  - Copyright 2019 The Fuchsia Authors.
- `zerocopy-derive 0.8.63`
  - Copyright 2023 The Fuchsia Authors
  - Copyright 2019 The Fuchsia Authors.
- `zerofrom 0.1.8`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `zerofrom-derive 0.1.8`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `zeroize 1.9.1`
  - Copyright (c) 2018-2026 The RustCrypto Project Developers
- `zeroize_derive 1.5.0`
  - Copyright (c) 2019-2026 The RustCrypto Project Developers
- `zerotrie 0.2.5`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `zerovec 0.11.9`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `zerovec-derive 0.11.7`
  - Copyright © 2020-2024 Unicode, Inc.
  - ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
- `zip 2.6.1`
  - Copyright (c) 2014 Mathijs van de Nes
- `zlib-rs 0.6.8`
  - (C) 2024 Trifecta Tech Foundation
- `zmij 1.0.23`
  - no copyright line found; authors: David Tolnay <dtolnay@gmail.com>
- `zopfli 0.8.4`
  - Copyright 2011 Google Inc.
- `zvariant 5.15.1`
  - Copyright (c) 2024 Zeeshan Ali Khan & zbus contributors
- `zvariant_derive 5.15.1`
  - Copyright (c) 2024 Zeeshan Ali Khan & zbus contributors
- `zvariant_utils 4.2.0`
  - no copyright line found; authors: Zeeshan Ali Khan <zeeshanak@gnome.org>, turbocooler <turbocooler@cocaine.ninja>
- `cfg_aliases@0.2.2/NOTICES.md`: code from `tectonic_cfg_support`, under the MIT license below

## License texts

### Apache-2.0

```text
Apache License
Version 2.0, January 2004
http://www.apache.org/licenses/

TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

1. Definitions.

   "License" shall mean the terms and conditions for use, reproduction,
   and distribution as defined by Sections 1 through 9 of this document.

   "Licensor" shall mean the copyright owner or entity authorized by
   the copyright owner that is granting the License.

   "Legal Entity" shall mean the union of the acting entity and all
   other entities that control, are controlled by, or are under common
   control with that entity. For the purposes of this definition,
   "control" means (i) the power, direct or indirect, to cause the
   direction or management of such entity, whether by contract or
   otherwise, or (ii) ownership of fifty percent (50%) or more of the
   outstanding shares, or (iii) beneficial ownership of such entity.

   "You" (or "Your") shall mean an individual or Legal Entity
   exercising permissions granted by this License.

   "Source" form shall mean the preferred form for making modifications,
   including but not limited to software source code, documentation
   source, and configuration files.

   "Object" form shall mean any form resulting from mechanical
   transformation or translation of a Source form, including but
   not limited to compiled object code, generated documentation,
   and conversions to other media types.

   "Work" shall mean the work of authorship, whether in Source or
   Object form, made available under the License, as indicated by a
   copyright notice that is included in or attached to the work
   (an example is provided in the Appendix below).

   "Derivative Works" shall mean any work, whether in Source or Object
   form, that is based on (or derived from) the Work and for which the
   editorial revisions, annotations, elaborations, or other modifications
   represent, as a whole, an original work of authorship. For the purposes
   of this License, Derivative Works shall not include works that remain
   separable from, or merely link (or bind by name) to the interfaces of,
   the Work and Derivative Works thereof.

   "Contribution" shall mean any work of authorship, including
   the original version of the Work and any modifications or additions
   to that Work or Derivative Works thereof, that is intentionally
   submitted to Licensor for inclusion in the Work by the copyright owner
   or by an individual or Legal Entity authorized to submit on behalf of
   the copyright owner. For the purposes of this definition, "submitted"
   means any form of electronic, verbal, or written communication sent
   to the Licensor or its representatives, including but not limited to
   communication on electronic mailing lists, source code control systems,
   and issue tracking systems that are managed by, or on behalf of, the
   Licensor for the purpose of discussing and improving the Work, but
   excluding communication that is conspicuously marked or otherwise
   designated in writing by the copyright owner as "Not a Contribution."

   "Contributor" shall mean Licensor and any individual or Legal Entity
   on behalf of whom a Contribution has been received by Licensor and
   subsequently incorporated within the Work.

2. Grant of Copyright License. Subject to the terms and conditions of
   this License, each Contributor hereby grants to You a perpetual,
   worldwide, non-exclusive, no-charge, royalty-free, irrevocable
   copyright license to reproduce, prepare Derivative Works of,
   publicly display, publicly perform, sublicense, and distribute the
   Work and such Derivative Works in Source or Object form.

3. Grant of Patent License. Subject to the terms and conditions of
   this License, each Contributor hereby grants to You a perpetual,
   worldwide, non-exclusive, no-charge, royalty-free, irrevocable
   (except as stated in this section) patent license to make, have made,
   use, offer to sell, sell, import, and otherwise transfer the Work,
   where such license applies only to those patent claims licensable
   by such Contributor that are necessarily infringed by their
   Contribution(s) alone or by combination of their Contribution(s)
   with the Work to which such Contribution(s) was submitted. If You
   institute patent litigation against any entity (including a
   cross-claim or counterclaim in a lawsuit) alleging that the Work
   or a Contribution incorporated within the Work constitutes direct
   or contributory patent infringement, then any patent licenses
   granted to You under this License for that Work shall terminate
   as of the date such litigation is filed.

4. Redistribution. You may reproduce and distribute copies of the
   Work or Derivative Works thereof in any medium, with or without
   modifications, and in Source or Object form, provided that You
   meet the following conditions:

   (a) You must give any other recipients of the Work or
       Derivative Works a copy of this License; and

   (b) You must cause any modified files to carry prominent notices
       stating that You changed the files; and

   (c) You must retain, in the Source form of any Derivative Works
       that You distribute, all copyright, patent, trademark, and
       attribution notices from the Source form of the Work,
       excluding those notices that do not pertain to any part of
       the Derivative Works; and

   (d) If the Work includes a "NOTICE" text file as part of its
       distribution, then any Derivative Works that You distribute must
       include a readable copy of the attribution notices contained
       within such NOTICE file, excluding those notices that do not
       pertain to any part of the Derivative Works, in at least one
       of the following places: within a NOTICE text file distributed
       as part of the Derivative Works; within the Source form or
       documentation, if provided along with the Derivative Works; or,
       within a display generated by the Derivative Works, if and
       wherever such third-party notices normally appear. The contents
       of the NOTICE file are for informational purposes only and
       do not modify the License. You may add Your own attribution
       notices within Derivative Works that You distribute, alongside
       or as an addendum to the NOTICE text from the Work, provided
       that such additional attribution notices cannot be construed
       as modifying the License.

   You may add Your own copyright statement to Your modifications and
   may provide additional or different license terms and conditions
   for use, reproduction, or distribution of Your modifications, or
   for any such Derivative Works as a whole, provided Your use,
   reproduction, and distribution of the Work otherwise complies with
   the conditions stated in this License.

5. Submission of Contributions. Unless You explicitly state otherwise,
   any Contribution intentionally submitted for inclusion in the Work
   by You to the Licensor shall be under the terms and conditions of
   this License, without any additional terms or conditions.
   Notwithstanding the above, nothing herein shall supersede or modify
   the terms of any separate license agreement you may have executed
   with Licensor regarding such Contributions.

6. Trademarks. This License does not grant permission to use the trade
   names, trademarks, service marks, or product names of the Licensor,
   except as required for reasonable and customary use in describing the
   origin of the Work and reproducing the content of the NOTICE file.

7. Disclaimer of Warranty. Unless required by applicable law or
   agreed to in writing, Licensor provides the Work (and each
   Contributor provides its Contributions) on an "AS IS" BASIS,
   WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
   implied, including, without limitation, any warranties or conditions
   of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
   PARTICULAR PURPOSE. You are solely responsible for determining the
   appropriateness of using or redistributing the Work and assume any
   risks associated with Your exercise of permissions under this License.

8. Limitation of Liability. In no event and under no legal theory,
   whether in tort (including negligence), contract, or otherwise,
   unless required by applicable law (such as deliberate and grossly
   negligent acts) or agreed to in writing, shall any Contributor be
   liable to You for damages, including any direct, indirect, special,
   incidental, or consequential damages of any character arising as a
   result of this License or out of the use or inability to use the
   Work (including but not limited to damages for loss of goodwill,
   work stoppage, computer failure or malfunction, or any and all
   other commercial damages or losses), even if such Contributor
   has been advised of the possibility of such damages.

9. Accepting Warranty or Additional Liability. While redistributing
   the Work or Derivative Works thereof, You may choose to offer,
   and charge a fee for, acceptance of support, warranty, indemnity,
   or other liability obligations and/or rights consistent with this
   License. However, in accepting such obligations, You may act only
   on Your own behalf and on Your sole responsibility, not on behalf
   of any other Contributor, and only if You agree to indemnify,
   defend, and hold each Contributor harmless for any liability
   incurred by, or claims asserted against, such Contributor by reason
   of your accepting any such warranty or additional liability.
```

### MPL-2.0

```text
Mozilla Public License Version 2.0
==================================

1. Definitions
--------------

1.1. "Contributor"
    means each individual or legal entity that creates, contributes to
    the creation of, or owns Covered Software.

1.2. "Contributor Version"
    means the combination of the Contributions of others (if any) used
    by a Contributor and that particular Contributor's Contribution.

1.3. "Contribution"
    means Covered Software of a particular Contributor.

1.4. "Covered Software"
    means Source Code Form to which the initial Contributor has attached
    the notice in Exhibit A, the Executable Form of such Source Code
    Form, and Modifications of such Source Code Form, in each case
    including portions thereof.

1.5. "Incompatible With Secondary Licenses"
    means

    (a) that the initial Contributor has attached the notice described
        in Exhibit B to the Covered Software; or

    (b) that the Covered Software was made available under the terms of
        version 1.1 or earlier of the License, but not also under the
        terms of a Secondary License.

1.6. "Executable Form"
    means any form of the work other than Source Code Form.

1.7. "Larger Work"
    means a work that combines Covered Software with other material, in
    a separate file or files, that is not Covered Software.

1.8. "License"
    means this document.

1.9. "Licensable"
    means having the right to grant, to the maximum extent possible,
    whether at the time of the initial grant or subsequently, any and
    all of the rights conveyed by this License.

1.10. "Modifications"
    means any of the following:

    (a) any file in Source Code Form that results from an addition to,
        deletion from, or modification of the contents of Covered
        Software; or

    (b) any new file in Source Code Form that contains any Covered
        Software.

1.11. "Patent Claims" of a Contributor
    means any patent claim(s), including without limitation, method,
    process, and apparatus claims, in any patent Licensable by such
    Contributor that would be infringed, but for the grant of the
    License, by the making, using, selling, offering for sale, having
    made, import, or transfer of either its Contributions or its
    Contributor Version.

1.12. "Secondary License"
    means either the GNU General Public License, Version 2.0, the GNU
    Lesser General Public License, Version 2.1, the GNU Affero General
    Public License, Version 3.0, or any later versions of those
    licenses.

1.13. "Source Code Form"
    means the form of the work preferred for making modifications.

1.14. "You" (or "Your")
    means an individual or a legal entity exercising rights under this
    License. For legal entities, "You" includes any entity that
    controls, is controlled by, or is under common control with You. For
    purposes of this definition, "control" means (a) the power, direct
    or indirect, to cause the direction or management of such entity,
    whether by contract or otherwise, or (b) ownership of more than
    fifty percent (50%) of the outstanding shares or beneficial
    ownership of such entity.

2. License Grants and Conditions
--------------------------------

2.1. Grants

Each Contributor hereby grants You a world-wide, royalty-free,
non-exclusive license:

(a) under intellectual property rights (other than patent or trademark)
    Licensable by such Contributor to use, reproduce, make available,
    modify, display, perform, distribute, and otherwise exploit its
    Contributions, either on an unmodified basis, with Modifications, or
    as part of a Larger Work; and

(b) under Patent Claims of such Contributor to make, use, sell, offer
    for sale, have made, import, and otherwise transfer either its
    Contributions or its Contributor Version.

2.2. Effective Date

The licenses granted in Section 2.1 with respect to any Contribution
become effective for each Contribution on the date the Contributor first
distributes such Contribution.

2.3. Limitations on Grant Scope

The licenses granted in this Section 2 are the only rights granted under
this License. No additional rights or licenses will be implied from the
distribution or licensing of Covered Software under this License.
Notwithstanding Section 2.1(b) above, no patent license is granted by a
Contributor:

(a) for any code that a Contributor has removed from Covered Software;
    or

(b) for infringements caused by: (i) Your and any other third party's
    modifications of Covered Software, or (ii) the combination of its
    Contributions with other software (except as part of its Contributor
    Version); or

(c) under Patent Claims infringed by Covered Software in the absence of
    its Contributions.

This License does not grant any rights in the trademarks, service marks,
or logos of any Contributor (except as may be necessary to comply with
the notice requirements in Section 3.4).

2.4. Subsequent Licenses

No Contributor makes additional grants as a result of Your choice to
distribute the Covered Software under a subsequent version of this
License (see Section 10.2) or under the terms of a Secondary License (if
permitted under the terms of Section 3.3).

2.5. Representation

Each Contributor represents that the Contributor believes its
Contributions are its original creation(s) or it has sufficient rights
to grant the rights to its Contributions conveyed by this License.

2.6. Fair Use

This License is not intended to limit any rights You have under
applicable copyright doctrines of fair use, fair dealing, or other
equivalents.

2.7. Conditions

Sections 3.1, 3.2, 3.3, and 3.4 are conditions of the licenses granted
in Section 2.1.

3. Responsibilities
-------------------

3.1. Distribution of Source Form

All distribution of Covered Software in Source Code Form, including any
Modifications that You create or to which You contribute, must be under
the terms of this License. You must inform recipients that the Source
Code Form of the Covered Software is governed by the terms of this
License, and how they can obtain a copy of this License. You may not
attempt to alter or restrict the recipients' rights in the Source Code
Form.

3.2. Distribution of Executable Form

If You distribute Covered Software in Executable Form then:

(a) such Covered Software must also be made available in Source Code
    Form, as described in Section 3.1, and You must inform recipients of
    the Executable Form how they can obtain a copy of such Source Code
    Form by reasonable means in a timely manner, at a charge no more
    than the cost of distribution to the recipient; and

(b) You may distribute such Executable Form under the terms of this
    License, or sublicense it under different terms, provided that the
    license for the Executable Form does not attempt to limit or alter
    the recipients' rights in the Source Code Form under this License.

3.3. Distribution of a Larger Work

You may create and distribute a Larger Work under terms of Your choice,
provided that You also comply with the requirements of this License for
the Covered Software. If the Larger Work is a combination of Covered
Software with a work governed by one or more Secondary Licenses, and the
Covered Software is not Incompatible With Secondary Licenses, this
License permits You to additionally distribute such Covered Software
under the terms of such Secondary License(s), so that the recipient of
the Larger Work may, at their option, further distribute the Covered
Software under the terms of either this License or such Secondary
License(s).

3.4. Notices

You may not remove or alter the substance of any license notices
(including copyright notices, patent notices, disclaimers of warranty,
or limitations of liability) contained within the Source Code Form of
the Covered Software, except that You may alter any license notices to
the extent required to remedy known factual inaccuracies.

3.5. Application of Additional Terms

You may choose to offer, and to charge a fee for, warranty, support,
indemnity or liability obligations to one or more recipients of Covered
Software. However, You may do so only on Your own behalf, and not on
behalf of any Contributor. You must make it absolutely clear that any
such warranty, support, indemnity, or liability obligation is offered by
You alone, and You hereby agree to indemnify every Contributor for any
liability incurred by such Contributor as a result of warranty, support,
indemnity or liability terms You offer. You may include additional
disclaimers of warranty and limitations of liability specific to any
jurisdiction.

4. Inability to Comply Due to Statute or Regulation
---------------------------------------------------

If it is impossible for You to comply with any of the terms of this
License with respect to some or all of the Covered Software due to
statute, judicial order, or regulation then You must: (a) comply with
the terms of this License to the maximum extent possible; and (b)
describe the limitations and the code they affect. Such description must
be placed in a text file included with all distributions of the Covered
Software under this License. Except to the extent prohibited by statute
or regulation, such description must be sufficiently detailed for a
recipient of ordinary skill to be able to understand it.

5. Termination
--------------

5.1. The rights granted under this License will terminate automatically
if You fail to comply with any of its terms. However, if You become
compliant, then the rights granted under this License from a particular
Contributor are reinstated (a) provisionally, unless and until such
Contributor explicitly and finally terminates Your grants, and (b) on an
ongoing basis, if such Contributor fails to notify You of the
non-compliance by some reasonable means prior to 60 days after You have
come back into compliance. Moreover, Your grants from a particular
Contributor are reinstated on an ongoing basis if such Contributor
notifies You of the non-compliance by some reasonable means, this is the
first time You have received notice of non-compliance with this License
from such Contributor, and You become compliant prior to 30 days after
Your receipt of the notice.

5.2. If You initiate litigation against any entity by asserting a patent
infringement claim (excluding declaratory judgment actions,
counter-claims, and cross-claims) alleging that a Contributor Version
directly or indirectly infringes any patent, then the rights granted to
You by any and all Contributors for the Covered Software under Section
2.1 of this License shall terminate.

5.3. In the event of termination under Sections 5.1 or 5.2 above, all
end user license agreements (excluding distributors and resellers) which
have been validly granted by You or Your distributors under this License
prior to termination shall survive termination.

6. Disclaimer of Warranty
-------------------------

Covered Software is provided under this License on an "as is"
basis, without warranty of any kind, either expressed, implied, or
statutory, including, without limitation, warranties that the
Covered Software is free of defects, merchantable, fit for a
particular purpose or non-infringing. The entire risk as to the
quality and performance of the Covered Software is with You.
Should any Covered Software prove defective in any respect, You
(not any Contributor) assume the cost of any necessary servicing,
repair, or correction. This disclaimer of warranty constitutes an
essential part of this License. No use of any Covered Software is
authorized under this License except under this disclaimer.

7. Limitation of Liability
--------------------------

Under no circumstances and under no legal theory, whether tort
(including negligence), contract, or otherwise, shall any
Contributor, or anyone who distributes Covered Software as
permitted above, be liable to You for any direct, indirect,
special, incidental, or consequential damages of any character
including, without limitation, damages for lost profits, loss of
goodwill, work stoppage, computer failure or malfunction, or any
and all other commercial damages or losses, even if such party
shall have been informed of the possibility of such damages. This
limitation of liability shall not apply to liability for death or
personal injury resulting from such party's negligence to the
extent applicable law prohibits such limitation. Some
jurisdictions do not allow the exclusion or limitation of
incidental or consequential damages, so this exclusion and
limitation may not apply to You.

8. Litigation
-------------

Any litigation relating to this License may be brought only in the
courts of a jurisdiction where the defendant maintains its principal
place of business and such litigation shall be governed by laws of that
jurisdiction, without reference to its conflict-of-law provisions.
Nothing in this Section shall prevent a party's ability to bring
cross-claims or counter-claims.

9. Miscellaneous
----------------

This License represents the complete agreement concerning the subject
matter hereof. If any provision of this License is held to be
unenforceable, such provision shall be reformed only to the extent
necessary to make it enforceable. Any law or regulation which provides
that the language of a contract shall be construed against the drafter
shall not be used to construe this License against a Contributor.

10. Versions of the License
---------------------------

10.1. New Versions

Mozilla Foundation is the license steward. Except as provided in Section
10.3, no one other than the license steward has the right to modify or
publish new versions of this License. Each version will be given a
distinguishing version number.

10.2. Effect of New Versions

You may distribute the Covered Software under the terms of the version
of the License under which You originally received the Covered Software,
or under the terms of any subsequent version published by the license
steward.

10.3. Modified Versions

If you create software not governed by this License, and you want to
create a new license for such software, you may create and use a
modified version of this License if you rename the license and remove
any references to the name of the license steward (except to note that
such modified license differs from this License).

10.4. Distributing Source Code Form that is Incompatible With Secondary
Licenses

If You choose to distribute Source Code Form that is Incompatible With
Secondary Licenses under the terms of this version of this License, the
notice described in Exhibit B of this License must be attached.
```

### BSD-2-Clause

```text
Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### BSD-3-Clause

```text
Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

1. Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright
notice, this list of conditions and the following disclaimer in the
documentation and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
contributors may be used to endorse or promote products derived from
this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS
IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED
TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A
PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED
TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF
LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### BSL-1.0

```text
Boost Software License - Version 1.0 - August 17th, 2003

Permission is hereby granted, free of charge, to any person or organization
obtaining a copy of the software and accompanying documentation covered by
this license (the "Software") to use, reproduce, display, distribute,
execute, and transmit the Software, and to prepare derivative works of the
Software, and to permit third-parties to whom the Software is furnished to
do so, all subject to the following:

The copyright notices in the Software and this entire statement, including
the above license grant, this restriction and the following disclaimer,
must be included in all copies of the Software, in whole or in part, and
all derivative works of the Software, unless such copies or derivative
works are solely in the form of machine-executable object code generated by
a source language processor.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE, TITLE AND NON-INFRINGEMENT. IN NO EVENT
SHALL THE COPYRIGHT HOLDERS OR ANYONE DISTRIBUTING THE SOFTWARE BE LIABLE
FOR ANY DAMAGES OR OTHER LIABILITY, WHETHER IN CONTRACT, TORT OR OTHERWISE,
ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### CDLA-Permissive-2.0

```text
# Community Data License Agreement - Permissive - Version 2.0

This is the Community Data License Agreement - Permissive, Version
2.0 (the "agreement"). Data Provider(s) and Data Recipient(s) agree
as follows:

## 1. Provision of the Data

1.1. A Data Recipient may use, modify, and share the Data made
available by Data Provider(s) under this agreement if that Data
Recipient follows the terms of this agreement.

1.2. This agreement does not impose any restriction on a Data
Recipient's use, modification, or sharing of any portions of the
Data that are in the public domain or that may be used, modified,
or shared under any other legal exception or limitation.

## 2. Conditions for Sharing Data

2.1. A Data Recipient may share Data, with or without modifications, so
long as the Data Recipient makes available the text of this agreement
with the shared Data.

## 3. No Restrictions on Results

3.1. This agreement does not impose any restriction or obligations
with respect to the use, modification, or sharing of Results.

## 4. No Warranty; Limitation of Liability

4.1. All Data Recipients receive the Data subject to the following
terms:

THE DATA IS PROVIDED ON AN "AS IS" BASIS, WITHOUT REPRESENTATIONS,
WARRANTIES OR CONDITIONS OF ANY KIND, EITHER EXPRESS OR IMPLIED
INCLUDING, WITHOUT LIMITATION, ANY WARRANTIES OR CONDITIONS OF TITLE,
NON-INFRINGEMENT, MERCHANTABILITY OR FITNESS FOR A PARTICULAR PURPOSE.

NO DATA PROVIDER SHALL HAVE ANY LIABILITY FOR ANY DIRECT, INDIRECT,
INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING
WITHOUT LIMITATION LOST PROFITS), HOWEVER CAUSED AND ON ANY THEORY OF
LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE DATA OR RESULTS,
EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGES.

## 5. Definitions

5.1. "Data" means the material received by a Data Recipient under
this agreement.

5.2. "Data Provider" means any person who is the source of Data
provided under this agreement and in reliance on a Data Recipient's
agreement to its terms.

5.3. "Data Recipient" means any person who receives Data directly
or indirectly from a Data Provider and agrees to the terms of this
agreement.

5.4. "Results" means any outcome obtained by computational analysis
of Data, including for example machine learning models and models'
insights.
```

### Unicode-3.0

```text
UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright (c) 2020-2024 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.

SPDX-License-Identifier: Unicode-3.0
```

### MIT

```text
Permission is hereby granted, free of charge, to any person obtaining a
copy of this software and associated documentation files (the "Software"),
to deal in the Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, sublicense,
and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS
OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL
THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### Zlib

```text
This software is provided 'as-is', without any express or implied warranty. In
no event will the authors be held liable for any damages arising from the use of
this software.

Permission is granted to anyone to use this software for any purpose, including
commercial applications, and to alter it and redistribute it freely, subject to
the following restrictions:

1. The origin of this software must not be misrepresented; you must not claim
   that you wrote the original software. If you use this software in a product,
   an acknowledgment in the product documentation would be appreciated but is
   not required.

2. Altered source versions must be plainly marked as such, and must not be
   misrepresented as being the original software.

3. This notice may not be removed or altered from any source distribution.
```

### CC0-1.0

```text
Creative Commons Legal Code - CC0 1.0 Universal

The person who associated a work with this deed has dedicated the work to
the public domain by waiving all of his or her rights to the work worldwide
under copyright law, including all related and neighboring rights, to the
extent allowed by law. You can copy, modify, distribute and perform the
work, even for commercial purposes, all without asking permission.

Full legal text: https://creativecommons.org/publicdomain/zero/1.0/legalcode
```

### ISC

```text
Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
```

### Unlicense

```text
This is free and unencumbered software released into the public domain.

Anyone is free to copy, modify, publish, use, compile, sell, or
distribute this software, either in source code form or as a compiled
binary, for any purpose, commercial or non-commercial, and by any
means.

In jurisdictions that recognize copyright laws, the author or authors
of this software dedicate any and all copyright interest in the
software to the public domain. We make this dedication for the benefit
of the public at large and to the detriment of our heirs and
successors. We intend this dedication to be an overt act of
relinquishment in perpetuity of all present and future rights to this
software under copyright law.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS
OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL
THE AUTHORS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF
OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### LLVM-exception

```text
--- LLVM Exceptions to the Apache 2.0 License ----

As an exception, if, as a result of your compiling your source code, portions
of this Software are embedded into an Object form of such source code, you
may redistribute such embedded portions in such Object form without complying
with the conditions of Sections 4(a), 4(b) and 4(d) of the License.

In addition, if you combine or link compiled forms of this Software with
software that is licensed under the GPLv2 ("Combined Software") and if a
court of competent jurisdiction determines that the patent provision (Section
3), the indemnity provision (Section 9) or other Section of the License
conflicts with the conditions of the GPLv2, you may retroactively and
prospectively choose to deem waived or otherwise exclude such Section(s) of
the License, but only in their entirety and only with respect to the Combined
Software.
```
