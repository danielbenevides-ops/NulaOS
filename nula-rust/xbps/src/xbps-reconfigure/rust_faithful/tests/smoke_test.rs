//! Smoke test for xbps-reconfigure fixture
//! Creates a package in "unpacked" state with INSTALL script (ACTION=post)
//! Runs reconfigure and verifies unpacked->installed transition and script execution.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

const XBPS_META_PATH: &str = "var/db/xbps";
const XBPS_PKGDB: &str = "pkgdb-0.38.plist";

fn get_binary_path() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let release_exe = manifest_dir.join("target/release/xbps-reconfigure.exe");
    if release_exe.exists() {
        return release_exe;
    }
    let release_unix = manifest_dir.join("target/release/xbps-reconfigure");
    if release_unix.exists() {
        return release_unix;
    }
    let debug_exe = manifest_dir.join("target/debug/xbps-reconfigure.exe");
    if debug_exe.exists() {
        return debug_exe;
    }
    manifest_dir.join("target/debug/xbps-reconfigure")
}

fn run_reconfigure(binary: &PathBuf, rootdir: &PathBuf, pkgver: &str) -> Result<(), Box<dyn std::error::Error>> {
    println!("\n=== Running xbps-reconfigure ===");
    println!("Binary: {}", binary.display());
    println!("Rootdir: {}", rootdir.display());
    println!("Package: {}", pkgver);

    let output = Command::new(binary)
        .args(["-r", &rootdir.to_string_lossy(), pkgver])
        .output()?;

    println!("Exit code: {}", output.status.code().unwrap_or(-1));
    println!("Stdout:\n{}", String::from_utf8_lossy(&output.stdout));
    if !output.stderr.is_empty() {
        println!("Stderr:\n{}", String::from_utf8_lossy(&output.stderr));
    }

    if !output.status.success() {
        return Err(format!("xbps-reconfigure failed with exit code {}", output.status.code().unwrap_or(-1)).into());
    }

    // Verify output contains expected messages
    let stdout = String::from_utf8_lossy(&output.stdout);
    if stdout.contains("configuring ...") && stdout.contains("configured successfully") {
        println!("✓ Expected output messages found");
    } else {
        return Err("✗ Expected output messages not found".into());
    }

    Ok(())
}

#[test]
fn smoke_test_unpacked_to_installed() -> Result<(), Box<dyn std::error::Error>> {
    // Create a temporary directory for the test
    let test_dir = std::env::temp_dir().join(format!("xbps-reconfigure-test-{}", std::process::id()));
    fs::create_dir_all(&test_dir)?;

    let metadir = test_dir.join(XBPS_META_PATH);
    fs::create_dir_all(&metadir)?;

    let pkgdb_path = metadir.join(XBPS_PKGDB);

    // Create pkgdb.plist with a package in "unpacked" state with install-script
    let pkgver = "testpkg-1.0_1";
    let pkgname = "testpkg";

    // The install script that will be executed - it writes a marker file to prove execution
    let marker_file = test_dir.join("post_install_ran.txt");
    let marker_path = marker_file.to_string_lossy().replace('\\', "/");

    let install_script = format!(r#"#!/bin/sh
# INSTALL script for testpkg
# ACTION=post should be passed as argument
ACTION="$1"
shift
PKGNAME="$1"
shift
VERSION="$1"
shift
UPDATE="$1"
shift
CONFFILE="$1"
shift
ARCH="$1"

if [ "$ACTION" = "post" ]; then
    echo "post-install ran for $PKGNAME-$VERSION (update=$UPDATE)" > "{}"
    exit 0
fi
exit 0
"#, marker_path);

    // Create the plist XML
    // The install-script needs to be stored as base64-encoded data
    use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
    let script_b64 = BASE64.encode(install_script.as_bytes());

    let plist_content = format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>{}</key>
	<dict>
		<key>pkgver</key>
		<string>{}</string>
		<key>pkgname</key>
		<string>{}</string>
		<key>state</key>
		<string>unpacked</string>
		<key>install-script</key>
		<data>
{}
		</data>
	</dict>
</dict>
</plist>
"#, pkgname, pkgver, pkgname, script_b64.lines().collect::<Vec<_>>().join("\n\t\t\t"));

    fs::write(&pkgdb_path, plist_content)?;
    println!("Created test fixture at: {}", test_dir.display());
    println!("pkgdb.plist written to: {}", pkgdb_path.display());
    println!("Marker file will be: {}", marker_file.display());

    // Run xbps-reconfigure
    let binary_path = get_binary_path();
    run_reconfigure(&binary_path, &test_dir, pkgver)?;

    // Verify results
    println!("\n=== Verifying results ===");

    // 1. Check marker file exists (script ran)
    if marker_file.exists() {
        let content = fs::read_to_string(&marker_file)?;
        println!("✓ Marker file exists: {}", content.trim());
    } else {
        return Err("✗ Marker file NOT found - post-install script did not run!".into());
    }

    // 2. Check pkgdb.plist state changed to "installed"
    let updated_plist = fs::read_to_string(&pkgdb_path)?;
    if updated_plist.contains("<string>installed</string>") {
        println!("✓ Package state changed to 'installed'");
    } else {
        return Err("✗ Package state did not change to 'installed'".into());
    }

    // 3. Verify the package is still there with correct pkgver
    if updated_plist.contains("<string>testpkg-1.0_1</string>") {
        println!("✓ Package version preserved");
    } else {
        return Err("✗ Package version not preserved".into());
    }

    println!("\n=== All smoke tests PASSED ===");

    // Cleanup
    fs::remove_dir_all(&test_dir)?;

    Ok(())
}