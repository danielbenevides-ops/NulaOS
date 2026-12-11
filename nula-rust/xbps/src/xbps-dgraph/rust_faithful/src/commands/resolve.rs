//! Resolve dependencies command

use std::collections::HashSet;
use std::path::PathBuf;
use crate::cli::{OutputFormat, Cli};
use crate::graph::{DependencyGraph, PackageNode, Dependency, build_graph_from_packages};
use crate::util::{get_repo_packages, extract_pkg_props, get_repo_paths_from_config};
use crate::xbps::Handle;
use crate::error::{Result, XbpsDgraphError};

/// Resolve dependencies for a list of target packages
pub fn resolve_dependencies(
    handle: &mut Handle,
    cli: &Cli,
    packages: &[String],
    list_only: bool,
    ignore_missing: bool,
    format: OutputFormat,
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
    
    // Find target package nodes
    let mut target_nodes = Vec::new();
    for pkg_name in packages {
        let nodes = find_package_nodes(&graph, pkg_name)?;
        if nodes.is_empty() {
            if ignore_missing {
                eprintln!("Warning: Package '{}' not found, ignoring", pkg_name);
                continue;
            } else {
                return Err(XbpsDgraphError::PackageNotFound(pkg_name.clone()));
            }
        }
        // Use the highest version by default
        let best = nodes.iter()
            .max_by(|a, b| {
                let va = graph.node_weight(**a).unwrap().version.clone();
                let vb = graph.node_weight(**b).unwrap().version.clone();
                crate::util::cmpver(&va, &vb)
            });
        if let Some(&node) = best {
            target_nodes.push(node);
        }
    }
    
    if target_nodes.is_empty() {
        return Err(XbpsDgraphError::PackageNotFound("No valid target packages".to_string()));
    }
    
    // Compute install set (transitive closure of dependencies)
    let mut install_set = graph.compute_install_set(&target_nodes)?;
    
    // Resolve virtual packages
    let mut install_set_hash: HashSet<_> = install_set.iter().copied().collect();
    graph.resolve_virtual_packages(&mut install_set_hash)?;
    install_set = install_set_hash.into_iter().collect();
    
    // Sort by topological order
    let sorted = graph.topological_sort()?;
    let install_set_filtered: HashSet<_> = install_set.iter().copied().collect();
    install_set.retain(|n| install_set_filtered.contains(n));
    install_set.sort_by_key(|n| sorted.iter().position(|&x| x == *n).unwrap_or(usize::MAX));
    
    // Output results
    match format {
        OutputFormat::Text => {
            if list_only {
                for node in &install_set {
                    if let Some(pkg) = graph.node_weight(*node) {
                        println!("{}", pkg.pkgver);
                    }
                }
            } else {
                for node in &install_set {
                    if let Some(pkg) = graph.node_weight(*node) {
                        let deps: Vec<String> = pkg.depends.iter()
                            .map(|d| if d.constraint.is_empty() { d.name.clone() } else { format!("{} {}", d.name, d.constraint) })
                            .collect();
                        println!("{} -> [{}]", pkg.pkgver, deps.join(", "));
                    }
                }
            }
        }
        OutputFormat::Json => {
            let result: Vec<_> = install_set.iter()
                .filter_map(|n| graph.node_weight(*n))
                .map(|p| serde_json::json!({
                    "pkgver": p.pkgver,
                    "name": p.name,
                    "version": p.version,
                    "depends": p.depends.iter().map(|d| if d.constraint.is_empty() { d.name.clone() } else { format!("{} {}", d.name, d.constraint) }).collect::<Vec<_>>(),
                    "provides": p.provides,
                    "conflicts": p.conflicts,
                    "architecture": p.architecture,
                }))
                .collect();
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        OutputFormat::Dot => {
            println!("{}", graph.to_dot());
        }
    }
    
    Ok(())
}

/// Find package nodes matching a name (can be pkgver or just name)
fn find_package_nodes(graph: &DependencyGraph, name: &str) -> Result<Vec<petgraph::graph::NodeIndex>> {
    // Try exact pkgver match first
    if let Some(node) = graph.get_node(name) {
        return Ok(vec![node]);
    }
    
    // Otherwise find by package name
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
        .map(|(name, constraint)| Dependency::new(name, constraint))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::PackageNode;
    
    #[test]
    fn test_parse_package_props() {
        // Test would require a real plist dictionary
    }
}