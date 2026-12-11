//! List packages command

use std::path::PathBuf;
use crate::cli::Cli;
use crate::graph::PackageNode;
use crate::util::{get_repo_packages, extract_pkg_props, get_repo_paths_from_config};
use crate::xbps::Handle;
use crate::error::{Result, XbpsDgraphError};

/// List all available packages in repositories
pub fn list_packages(
    handle: &mut Handle,
    cli: &Cli,
    pattern: Option<String>,
    show_versions: bool,
) -> Result<()> {
    // Determine repositories to use: explicit -r flags, or from config
    let repos = if cli.repositories.is_empty() {
        get_repo_paths_from_config(cli.rootdir.as_deref())?
    } else {
        cli.repositories.clone()
    };
    
    // Load all packages from repositories
    let all_packages = load_all_packages(&repos)?;
    
    // Filter by pattern if provided
    let filtered: Vec<_> = if let Some(pat) = pattern {
        all_packages.into_iter()
            .filter(|p| p.name.contains(&pat) || p.pkgver.contains(&pat))
            .collect()
    } else {
        all_packages
    };
    
    // Group by name
    let mut by_name: std::collections::BTreeMap<String, Vec<PackageNode>> = std::collections::BTreeMap::new();
    for pkg in filtered {
        by_name.entry(pkg.name.clone()).or_default().push(pkg);
    }
    
    // Output
    for (name, versions) in by_name {
        if show_versions {
            // Sort versions (highest first)
            let mut sorted = versions;
            sorted.sort_by(|a, b| crate::util::cmpver(&b.version, &a.version));
            for pkg in sorted {
                println!("{}-{}", pkg.name, pkg.version);
            }
        } else {
            println!("{}", name);
        }
    }
    
    Ok(())
}

/// Load all packages from repository directories
fn load_all_packages(repos: &[PathBuf]) -> Result<Vec<PackageNode>> {
    let mut packages = Vec::new();
    
    for repo in repos {
        let pkg_files = get_repo_packages(repo)?;
        for pkg_file in pkg_files {
            match extract_pkg_props(&pkg_file) {
                Ok(props) => {
                    if let Some(pkg) = parse_package_props(&props) {
                        packages.push(pkg);
                    }
                }
                Err(e) => {
                    eprintln!("Warning: Failed to read package {}: {}", pkg_file.display(), e);
                }
            }
        }
    }
    
    Ok(packages)
}

/// Parse package properties from plist dictionary
fn parse_package_props(props: &plist::Dictionary) -> Option<PackageNode> {
    let pkgver = props.get("pkgver")?.as_string()?.to_string();
    let name = crate::util::pkg_name(&pkgver);
    let version = crate::util::pkg_version(&pkgver);
    
    let depends = props.get("run_depends")
        .or_else(|| props.get("depends"))
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_string()).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|dep| crate::util::parse_dependency(&dep))
        .map(|(name, constraint)| crate::graph::Dependency::new(name, constraint))
        .collect();
    
    let provides = props.get("provides")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_string()).map(|s| s.to_string()).collect::<Vec<_>>())
        .unwrap_or_default();
    
    let conflicts = props.get("conflicts")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_string()).map(|s| s.to_string()).collect::<Vec<_>>())
        .unwrap_or_default();
    
    let replaces = props.get("replaces")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_string()).map(|s| s.to_string()).collect::<Vec<_>>())
        .unwrap_or_default();
    
    let architecture = props.get("architecture")
        .and_then(|v| v.as_string())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "x86_64".to_string());
    
    let alternatives = props.get("alternatives")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_string()).map(|s| s.to_string()).collect::<Vec<_>>())
        .unwrap_or_default();
    
    let is_virtual = props.get("virtual")
        .and_then(|v| v.as_boolean())
        .unwrap_or(false);
    
    Some(PackageNode {
        pkgver,
        name,
        version,
        depends,
        provides,
        conflicts,
        replaces,
        architecture,
        is_virtual,
        alternatives,
    })
}