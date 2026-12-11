//! Check conflicts command

use std::collections::HashMap;
use std::path::PathBuf;
use crate::cli::{OutputFormat, Cli};
use crate::graph::{DependencyGraph, PackageNode, build_graph_from_packages};
use crate::util::{get_repo_packages, extract_pkg_props, extract_pkg_files, get_repo_paths_from_config};
use crate::xbps::Handle;
use crate::error::{Result, XbpsDgraphError};

/// Check for conflicts in a set of packages
pub fn check_conflicts(
    handle: &mut Handle,
    cli: &Cli,
    packages: &[String],
    check_files: bool,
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
            return Err(XbpsDgraphError::PackageNotFound(pkg_name.clone()));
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
    
    // Compute install set
    let install_set = graph.compute_install_set(&target_nodes)?;
    
    // Check for conflicts
    let conflicts = graph.check_conflicts(&install_set);
    
    // Check file conflicts if requested
    let mut file_conflicts = Vec::new();
    if check_files {
        file_conflicts = check_file_conflicts(&graph, &install_set, &repos)?;
    }
    
    // Output results
    match format {
        OutputFormat::Text => {
            if conflicts.is_empty() && file_conflicts.is_empty() {
                println!("No conflicts found.");
            } else {
                println!("Conflicts found:");
                for (pkg1, pkg2, reason) in &conflicts {
                    if let (Some(p1), Some(p2)) = (graph.node_weight(*pkg1), graph.node_weight(*pkg2)) {
                        println!("  {} <-> {}: {}", p1.pkgver, p2.pkgver, reason);
                    }
                }
                for (pkg1, pkg2, file, reason) in &file_conflicts {
                    if let (Some(p1), Some(p2)) = (graph.node_weight(*pkg1), graph.node_weight(*pkg2)) {
                        println!("  {} <-> {}: File conflict on '{}': {}", p1.pkgver, p2.pkgver, file, reason);
                    }
                }
            }
        }
        OutputFormat::Json => {
            let mut result = serde_json::Map::new();
            let conflicts_json: Vec<_> = conflicts.iter()
                .filter_map(|(a, b, reason)| {
                    let p1 = graph.node_weight(*a)?;
                    let p2 = graph.node_weight(*b)?;
                    Some(serde_json::json!({
                        "package1": p1.pkgver,
                        "package2": p2.pkgver,
                        "reason": reason,
                    }))
                })
                .collect();
            let file_conflicts_json: Vec<_> = file_conflicts.iter()
                .filter_map(|(a, b, file, reason)| {
                    let p1 = graph.node_weight(*a)?;
                    let p2 = graph.node_weight(*b)?;
                    Some(serde_json::json!({
                        "package1": p1.pkgver,
                        "package2": p2.pkgver,
                        "file": file,
                        "reason": reason,
                    }))
                })
                .collect();
            result.insert("conflicts".to_string(), serde_json::Value::Array(conflicts_json));
            result.insert("file_conflicts".to_string(), serde_json::Value::Array(file_conflicts_json));
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        OutputFormat::Dot => {
            println!("{}", graph.to_dot());
        }
    }
    
    Ok(())
}

/// Check file conflicts between packages
fn check_file_conflicts(
    graph: &DependencyGraph,
    install_set: &[petgraph::graph::NodeIndex],
    repos: &[PathBuf],
) -> Result<Vec<(petgraph::graph::NodeIndex, petgraph::graph::NodeIndex, String, String)>> {
    let mut file_to_pkg: HashMap<String, Vec<petgraph::graph::NodeIndex>> = HashMap::new();
    let mut conflicts = Vec::new();
    
    // Map each file to the packages that own it
    for &node in install_set {
        if let Some(pkg) = graph.node_weight(node) {
            // Find the package file
            let pkg_file = find_package_file(&pkg.pkgver, repos)?;
            if let Ok(files_dict) = extract_pkg_files(&pkg_file) {
                for (file_path, _) in &files_dict {
                    file_to_pkg.entry(file_path.clone()).or_default().push(node);
                }
            }
        }
    }
    
    // Find conflicts (files owned by multiple packages)
    for (file, owners) in file_to_pkg {
        if owners.len() > 1 {
            for i in 0..owners.len() {
                for j in i+1..owners.len() {
                    conflicts.push((
                        owners[i], 
                        owners[j], 
                        file.clone(), 
                        "Both packages install the same file".to_string()
                    ));
                }
            }
        }
    }
    
    Ok(conflicts)
}

/// Find the .xbps file for a package
fn find_package_file(pkgver: &str, repos: &[PathBuf]) -> Result<std::path::PathBuf> {
    for repo in repos {
        let pkg_files = get_repo_packages(repo)?;
        for pkg_file in pkg_files {
            if pkg_file.file_name().and_then(|s| s.to_str()) == Some(&format!("{}.xbps", pkgver)) {
                return Ok(pkg_file);
            }
        }
    }
    Err(crate::error::XbpsDgraphError::PackageNotFound(format!("Package file for {} not found", pkgver)))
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