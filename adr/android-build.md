# Android gets a binary of its own

## Context

Termux starts programs through Android's `linker64`. It refuses the static musl binary for arm64
Linux, also when that is linked as static-pie: it wants a `PT_PHDR` header and a TLS segment aligned
to 64 bytes, and with both patched in, the musl binary still crashes at start.

## Decision

**CI builds `yate-android-arm64` with Rust's `aarch64-linux-android` target and the Android NDK.**

- The NDK comes with the GitHub runner (`ANDROID_NDK_LATEST_HOME`). The API level is 24 (Android 7),
  the oldest that Termux supports.
- `rquickjs` ships no bindings for Android. CI copies the ones for arm64 musl, which declare the same
  types. The `bindgen` feature would add a dozen crates to `Cargo.lock`.
- CI runs the binary in QEMU with the `linker64` and libc of Android 16, a Google prebuilt pinned by
  commit and SHA-256. Starting it directly would pass also for a binary that Termux refuses.
- `install.sh` picks the binary when `uname -o` prints `Android`. A Linux distribution inside Termux
  (proot) prints `GNU/Linux` and gets the Linux binary.
- In Termux the running executable is the linker, so `yate update` takes its own path from
  `TERMUX_EXEC__PROC_SELF_EXE`, which termux-exec sets.

## Consequences

- One more build job and one more asset, about as large as the others.
- The Linux binary for arm64 is linked the default way again.
- There is no Android build for x64 or 32-bit ARM. The install script says so.
- CI depends on the NDK of the runner and on `android.googlesource.com`. When one is not there, the
  release fails and nothing is published.
