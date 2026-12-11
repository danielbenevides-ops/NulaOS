#![allow(dead_code)]
//! Pure-Rust subset of libxbps needed by xbps-alternatives.
//!
//! Mirrors lib/initend.c, lib/log.c, lib/pkgdb.c, lib/util.c,
//! lib/plist_find.c, lib/plist_remove.c and lib/package_alternatives.c
//! (void-linux/xbps b834536). The implementation lives in `xbps_impl.rs`
//! and is `include!`d here, following the xbps-uhelper reconstruction layout.

include!("xbps_impl.rs");
