//! Output DOT format command

use std::path::PathBuf;
use std::fs;
use petgraph::visit::EdgeRef;
use crate::cli::{Cli, RankDir};
use crate::graph::{DependencyGraph, PackageNode, build_graph_from_packages};
use crate::util::{get_repo_packages, extract_pkg_props, get_repo_paths_from_config};
use crate::xbps::Handle;
use crate::error::{Result, XbpsDgraphError};

/// Output dependency graph in DOT format
pub fn output_dot(
    handle: &mut Handle,
    cli: &Cli,
    packages: &[String],
    include_revdeps: bool,
    output: Option<PathBuf>,
    rankdir: RankDir,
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
    let mut graph = build_graph_from_packages(all_packages);
    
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
    
    // Compute install set (transitive closure)
    let install_set = graph.compute_install_set(&target_nodes)?;
    
    // Generate DOT output with custom rankdir
    let dot = generate_dot(&graph, &install_set, include_revdeps, rankdir);
    
    // Output to file or stdout
    if let Some(path) = output {
        fs::write(path, dot)?;
    } else {
        println!("{}", dot);
    }
    
    Ok(())
}

/// Generate DOT format with custom options
fn generate_dot(
    graph: &DependencyGraph,
    install_set: &[petgraph::graph::NodeIndex],
    include_revdeps: bool,
    rankdir: RankDir,
) -> String {
    let mut dot = String::new();
    dot.push_str("digraph dependencies {\n");
    dot.push_str(&format!("  rankdir={};\n", <RankDir as Into<&'static str>>::into(rankdir)));
    dot.push_str("  node [shape=box, fontname=\"DejaVu Sans\"];\n");
    dot.push_str("  edge [fontname=\"DejaVu Sans\"];\n");
    
    let install_set: std::collections::HashSet<_> = install_set.iter().copied().collect();
    
    // Add nodes
    for node in graph.nodes() {
        if !install_set.contains(&node) { continue; }
        if let Some(pkg) = graph.node_weight(node) {
            let label = format!("{}\\n{}", pkg.name, pkg.version);
            let color = if pkg.is_virtual { "lightblue" } else { "lightgray" };
            let style = if pkg.is_virtual { "filled,dashed" } else { "filled" };
            dot.push_str(&format!("  \"{}\" [label=\"{}\", style={}, fillcolor={}];\n", 
                pkg.pkgver, label, style, color));
        }
    }
    
    // Add edges
    for edge in graph.graph().edge_references() {
        let from = graph.node_weight(edge.source()).map(|p| p.pkgver.as_str()).unwrap_or("");
        let to = graph.node_weight(edge.target()).map(|p| p.pkgver.as_str()).unwrap_or("");
        
        if !install_set.contains(&edge.source()) || !install_set.contains(&edge.target()) {
            continue;
        }
        
        let dep = &edge.weight().dep;
        let style = if edge.weight().is_reverse { "dashed" } else { "solid" };
        let color = if edge.weight().is_reverse { "gray" } else { "black" };
        let label = if dep.constraint.is_empty() {
            dep.name.clone()
        } else {
            format!("{} {}", dep.name, dep.constraint)
        };
        
        if edge.weight().is_reverse && !include_revdeps {
            continue;
        }
        
        dot.push_str(&format!("  \"{}\" -> \"{}\" [label=\"{}\", style={}, color={}];\n", 
            from, to, label, style, color));
    }
    
    dot.push_str("}\n");
    dot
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