# xbps-rindex - Faithful Rust Reconstruction

This is a faithful Rust reconstruction of the `xbps-rindex` tool from the Void Linux XBPS package manager.

## Overview

| Aspect | Details |
|--------|---------|
| **Original** | void-linux/xbps `bin/xbps-rindex/` |
| **Language** | C → Rust |
| **License** | BSD-2-Clause |
| **Status** | Faithful reconstruction in progress |

## Features

- **Repository index management**: Add, clean, remove obsolete packages
- **Repository signing**: Initialize signed repositories with RSA keys
- **Package signing**: Sign binary package archives
- **Multiple compression formats**: zstd (default), gzip, bzip2, lz4, xz, none
- **Hash verification**: SHA256 verification for package integrity

## Building

```bash
cargo build --release
```

## Usage

```bash
xbps-rindex [OPTIONS] MODE ARGUMENTS

OPTIONS
 -d, --debug                        Debug mode shown to stderr
 -f, --force                        Force mode to overwrite entry in add mode
 -h, --help                         Show usage
 -v, --verbose                      Verbose messages
 -V, --version                      Show XBPS version
 -C, --hashcheck                    Consider file hashes for cleaning up packages
     --compression <fmt>            Compression format: none, gzip, bzip2, lz4, xz, zstd (default)
     --privkey <key>                Path to the private key for signing
     --signedby <string>            Signature details, i.e "name <email>"

MODE
 -a, --add <repodir/file.xbps> ...  Add package(s) to repository index
 -c, --clean <repodir>              Clean repository index
 -r, --remove-obsoletes <repodir>   Removes obsolete packages from repository
 -s, --sign <repodir>               Initialize repository metadata signature
 -S, --sign-pkg <file.xbps> ...     Sign binary package archive
```

## Examples

```bash
# Add packages to repository
xbps-rindex -a /path/to/repo/*.xbps

# Clean repository index (remove missing packages)
xbps-rindex -c /path/to/repo

# Clean with hash verification
xbps-rindex -C -c /path/to/repo

# Remove obsolete packages
xbps-rindex -r /path/to/repo

# Initialize signed repository
xbps-rindex -s /path/to/repo --privkey ~/.ssh/id_rsa --signedby "Name <email@domain>"

# Sign package files
xbps-rindex -S package-1.0_1.x86_64.xbps
```

## Architecture

### Faithful Reconstruction

This implementation follows the [RUSTOS Methodology](../documentation/METHODOLOGY.md):

1. **RECONSTRUCTION** - Faithful semantic reconstruction preserving all behavior
2. **AUDIT** - Critical analysis of flaws and limitations
3. **EVOLUTION** - Optimized implementation with measured improvements

### Module Structure

```
src/
├── main.rs              # Entry point, CLI dispatch
├── lib.rs               # Library exports
├── cli.rs               # Command-line interface (clap)
├── commands.rs          # Command dispatch
├── commands/
│   ├── mod.rs           # Command exports
│   ├── index.rs         # add, clean commands
│   ├── remove_obsoletes.rs
│   └── sign.rs          # sign, sign-pkg commands
├── xbps.rs              # FFI bindings to libxbps
├── crypto.rs            # RSA/SHA256 operations
├── repo.rs              # Repository data flushing (repodata_flush)
├── util.rs              # Utility functions
└── error.rs             # Error types
```

## Dependencies

| Crate | Purpose |
|-------|---------|
| `clap` | Command-line parsing |
| `libarchive-sys` | Archive writing (tar/pax) |
| `openssl` | RSA signing, SHA256 |
| `sha2` | SHA256 hashing |
| `plist` | Property list serialization |
| `thiserror` | Error handling |
| `clap` | CLI parsing |
| `env_logger` | Logging |
| `libc` | C library bindings |

## Testing

```bash
# Run unit tests
cargo test

# Run integration tests (requires test repository)
cargo test --test integration
```

## Verification

Per the RUSTOS methodology, this reconstruction must pass:

1. **Functional parity** - Identical CLI behavior, exit codes, output
2. **Compatibility** - Works with existing XBPS repositories
3. **Security** - No memory safety issues, correct crypto
4. **Performance** - Measured against original C implementation

## Status

See [RECONSTRUCTION_MANIFEST.md](RECONSTRUCTION_MANIFEST.md) for detailed progress tracking.

## License

BSD-2-Clause (same as original XBPS)