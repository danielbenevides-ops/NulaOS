# Build Notes for xbps-rindex Faithful Reconstruction

## Dependencies Required

### System Dependencies
- **Rust 1.75+** (stable)
- **libarchive development headers** (for libarchive-sys)
- **OpenSSL development headers** (for openssl crate)
- **pkg-config** (for finding C libraries)

### Cargo Dependencies (from Cargo.toml)
```toml
[dependencies]
libc = "0.2"
libarchive-sys = "0.1"
openssl = { version = "0.10", features = ["vendored"] }
clap = { version = "4", features = ["derive", "cargo"] }
thiserror = "1.0"
anyhow = "1.0"
env_logger = "0.10"
log = "0.4"
walkdir = "2"
tempfile = "3"
plist = { version = "1.3", features = ["serde"] }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
sha2 = "0.10"
hex = "0.4"
regex = "1"
pathdiff = "0.2"
fs2 = "0.4"
atomicwrites = "0.4"
```

## Build Commands

```bash
# Standard build
cargo build --release

# With all features
cargo build --release --all-features

# Check only (no binary output)
cargo check

# Run tests
cargo test

# Run with logging
RUST_LOG=debug cargo run -- --help
```

## Expected Build Issues & Fixes

### 1. libarchive-sys
May require `pkg-config` and libarchive development files:
```bash
# Ubuntu/Debian
apt-get install libarchive-dev pkg-config

# Fedora/RHEL
dnf install libarchive-devel pkg-config

# macOS
brew install libarchive pkg-config
```

### 2. OpenSSL
The `vendored` feature compiles OpenSSL from source, which takes time but avoids system dependency issues.

### 3. FFI Bindings (xbps.rs)
The `xbps.rs` file contains extensive FFI bindings to libxbps. These need to match the exact C API. If compilation fails:
- Check that the C function signatures match exactly
- Verify struct layouts with `#[repr(C)]`
- Ensure correct integer types (c_int, c_uint, etc.)

## Testing Strategy

### Unit Tests
```bash
cargo test --lib
```

### Integration Tests
```bash
# Create test repository
mkdir -p /tmp/test-repo
# Build test packages (or use existing .xbps files)
# Run xbps-rindex commands
./target/release/xbps-rindex -a /tmp/test-repo/*.xbps
./target/release/xbps-rindex -c /tmp/test-repo
./target/release/xbps-rindex -r /tmp/test-repo
```

### Comparative Testing
```bash
# Compare with original C implementation
# 1. Create identical test repository
# 2. Run both implementations
# 3. Compare repodata output (byte-for-byte if possible)
# 4. Compare exit codes and stderr output
```

## Known Limitations (Faithful Reconstruction)

### Intentional Deviations from C
1. **Memory Management**: Rust uses RAII/Drop instead of manual refcounting
2. **Error Handling**: Rust uses `Result<T, E>` instead of errno/return codes
3. **String Handling**: Rust uses owned `String` with `CString` conversion for FFI
4. **Threading**: Rust uses `std::thread` or `rayon` instead of pthreads

These are **intentional improvements** that maintain semantic equivalence while improving safety.

### Missing Features (Future Work)
- [ ] Full `libfetch` support (optional in original)
- [ ] Multi-threaded callbacks (`xbps_array_foreach_cb_multi`)
- [ ] Progress callbacks for fetch/unpack
- [ ] Plugin system for custom compression filters

## Cross-Compilation

### For Linux from Windows
```bash
rustup target add x86_64-unknown-linux-gnu
cargo build --release --target x86_64-unknown-linux-gnu
```

Requires:
- `x86_64-unknown-linux-gnu` toolchain
- Cross-compilation linker (e.g., `x86_64-linux-gnu-gcc`)
- Target libraries (libarchive, openssl, libc)

## Verification Checklist

- [ ] `cargo check` passes
- [ ] `cargo build --release` succeeds
- [ ] Binary runs: `./target/release/xbps-rindex --version`
- [ ] Help output matches original: `./target/release/xbps-rindex --help`
- [ ] All 5 modes work: add, clean, remove-obsoletes, sign, sign-pkg
- [ ] Exit codes match original for error conditions
- [ ] Output format matches (stdout/stderr)
- [ ] Performance within acceptable range (< 2x original)

## Troubleshooting

### "undefined reference to `xbps_init`"
- Ensure libxbps is installed and pkg-config can find it
- Check `PKG_CONFIG_PATH` includes libxbps.pc location

### "failed to link libarchive"
- Install libarchive development headers
- Verify `pkg-config --libs libarchive` works

### "OpenSSL not found"
- Use `vendored` feature: `openssl = { version = "0.10", features = ["vendored"] }`
- Or install OpenSSL dev headers

### FFI signature mismatch
- Compare Rust `extern "C"` declarations with C headers
- Use `bindgen` to auto-generate bindings from C headers
- Verify struct layout with `#[repr(C)]` and field order

## Next Steps After Build

1. **Run comparative tests** against original C implementation
2. **Security audit** - check for memory safety, crypto correctness
3. **Performance benchmarking** - measure against original
4. **Document findings** in `AUDIT_REPORT.md`
5. **Plan optimized version** per METHODOLOGY.md Stage G