//! Show package information command

use std::path::PathBuf;
use crate::cli::Cli;
use crate::graph::{DependencyGraph, PackageNode, build_graph_from_packages};
use crate::util::{get_repo_packages, extract_pkg_props, extract_pkg_files, get_repo_paths_from_config};
use crate::xbps::Handle;
use crate::error::{Result, XbpsDgraphError};

/// Show package information
pub fn show_package(
    handle: &mut Handle,
    cli: &Cli,
    packages: &[String],
    show_deps: bool,
    show_revdeps: bool,
    show_files: bool,
) -> Result<()> {
    // Determine repositories to use: explicit -r flags, or from config
    let repos = if cli.repositories.is_empty() {
        get_repo_paths_from_config(cli.rootdir.as_deref())?
    } else {
        cli.repositories.clone()
    };
    
    // Load all packages from repositories
    let all_packages = load_all_packages(&repos)?;
    
    // Build dependency graph
    let graph = build_graph_from_packages(all_packages);
    
    for pkg_name in packages {
        let nodes = find_package_nodes(&graph, pkg_name)?;
        if nodes.is_empty() {
            eprintln!("Package '{}' not found", pkg_name);
            continue;
        }
        
        // Show all matching versions or just the highest
        for node in nodes {
            if let Some(pkg) = graph.node_weight(node) {
                print_package_info(pkg, &graph, node, show_deps, show_revdeps, show_files)?;
            }
        }
    }
    
    Ok(())
}

/// Print detailed package information
fn print_package_info(
    pkg: &PackageNode,
    graph: &DependencyGraph,
    node: petgraph::graph::NodeIndex,
    show_deps: bool,
    show_revdeps: bool,
    show_files: bool,
) -> Result<()> {
    println!("Package: {}", pkg.pkgver);
    println!("  Name: {}", pkg.name);
    println!("  Version: {}", pkg.version);
    println!("  Architecture: {}", pkg.architecture);
    if pkg.is_virtual {
        println!("  Type: Virtual package");
    }
    if !pkg.provides.is_empty() {
        println!("  Provides: {}", pkg.provides.join(", "));
    }
    if !pkg.conflicts.is_empty() {
        println!("  Conflicts: {}", pkg.conflicts.join(", "));
    }
    if !pkg.replaces.is_empty() {
        println!("  Replaces: {}", pkg.replaces.join(", "));
    }
    if !pkg.alternatives.is_empty() {
        println!("  Alternatives: {}", pkg.alternatives.join(", "));
    }
    
    if show_deps {
        println!("  Dependencies:");
        for dep in &pkg.depends {
            let constraint = if dep.constraint.is_empty() { "" } else { &dep.constraint };
            println!("    {} {}", dep.name, constraint);
        }
    }
    
    if show_revdeps {
        println!("  Reverse dependencies:");
        let revdeps = graph.reverse_reachable_from(node);
        for revdep in revdeps {
            if let Some(p) = graph.node_weight(revdep) {
                println!("    {}", p.pkgver);
            }
        }
    }
    
    if show_files {
        println!("  Files: (not implemented - would require package archive)");
    }
    
    println!();
    Ok(())
}

/// Find package nodes matching a name
fn find_package_nodes(graph: &DependencyGraph, name: &str) -> Result<Vec<petgraph::graph::NodeIndex>> {
    if let Some(node) = graph.get_node(name) {
        return Ok(vec![node]);
    }
    Ok(graph.get_versions(name))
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