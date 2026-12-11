//! Dependency resolution for xbps-install
//!
//! This module implements dependency resolution using the xbps-dgraph algorithms
//! for computing install sets, resolving virtual packages, and detecting conflicts.

use crate::xbps::{pkg_name, pkg_version, pkgpattern_match, pkgpattern_name, Handle, PlistDictionary, cmpver_ordering};
use crate::repodata::{RepoData, RepoPackage};
use crate::error::{Result, XbpsInstallError};
use xbps_depgraph::graph::{DependencyGraph, PackageNode, Dependency, build_graph_from_packages};
use std::collections::{BTreeMap, HashMap, HashSet};
use petgraph::graph::NodeIndex;

/// Resolved dependency set
#[derive(Debug, Clone)]
pub struct ResolvedDeps {
    pub install: Vec<String>,      // pkgvers to install
    pub update: Vec<(String, String)>, // (old_pkgver, new_pkgver) to update
    pub remove: Vec<String>,       // pkgvers to remove
    pub download_size: u64,
    pub installed_size: u64,
}

/// Dependency resolver
pub struct DepResolver<'a> {
    handle: &'a mut Handle,
    repo_data: &'a RepoData,
    installed_packages: BTreeMap<String, String>, // name -> pkgver
    virtual_packages: BTreeMap<String, String>,   // virtual name -> provider pkgver
}

impl<'a> DepResolver<'a> {
    pub fn new(handle: &'a mut Handle, repo_data: &'a RepoData) -> Self {
        let mut installed = BTreeMap::new();
        let _ = handle.pkgdb_init();
        
        if let Some(pkgdb) = &handle.pkgdb {
            for (_key, val) in pkgdb {
                if let Some(dict) = val.as_dictionary() {
                    if dict.get("state").and_then(|v| v.as_string()) == Some("installed") {
                        if let Some(pkgver) = dict.get("pkgver").and_then(|v| v.as_string()) {
                            if let Some(name) = pkg_name(pkgver) {
                                installed.insert(name, pkgver.to_string());
                            }
                        }
                    }
                }
            }
        }
        
        Self {
            handle,
            repo_data,
            installed_packages: installed,
            virtual_packages: BTreeMap::new(),
        }
    }
    
    /// Resolve dependencies for a list of target packages
    pub fn resolve(&mut self, targets: &[String]) -> Result<ResolvedDeps> {
        let mut to_install: Vec<String> = Vec::new();
        let mut to_update: Vec<(String, String)> = Vec::new();
        
        // Build the dependency graph from available packages
        let graph = self.build_graph()?;
        
        // Find target nodes in the graph
        let mut target_nodes = Vec::new();
        for target in targets {
            if let Some(node) = self.find_package_node(&graph, target) {
                target_nodes.push(node);
            } else {
                // Check if it's a virtual package
                if let Some(provider) = self.resolve_virtual_package(target) {
                    if let Some(node) = self.find_package_node(&graph, &provider) {
                        target_nodes.push(node);
                    } else {
                        return Err(XbpsInstallError::PackageNotFound(format!("Package not found: {}", target)));
                    }
                } else {
                    return Err(XbpsInstallError::PackageNotFound(format!("Package not found: {}", target)));
                }
            }
        }
        
        // Compute the install set (transitive closure of dependencies)
        // (ordered: dependencies first)
        let install_order = graph.compute_install_set(&target_nodes)?;
        
        // Resolve virtual packages in the install set
        let mut install_set: HashSet<_> = install_order.iter().copied().collect();
        graph.resolve_virtual_packages(&mut install_set)?;
        
        // Resolve alternatives
        graph.resolve_alternatives(&mut install_set)?;
        
        // Check for conflicts
        let conflicts = graph.check_conflicts(&install_set.iter().copied().collect::<Vec<_>>());
        if !conflicts.is_empty() {
            let msg = conflicts.iter()
                .map(|(a, b, reason)| {
                    let pa = graph.node_weight(*a).map(|p| p.pkgver.as_str()).unwrap_or("?");
                    let pb = graph.node_weight(*b).map(|p| p.pkgver.as_str()).unwrap_or("?");
                    format!("{} vs {}: {}", pa, pb, reason)
                })
                .collect::<Vec<_>>()
                .join("; ");
            return Err(XbpsInstallError::ConflictingPackages(msg));
        }
        
        // Classify packages: install vs update
        let mut total_download = 0u64;
        let mut total_installed = 0u64;
        
        // Keep the dependency order; virtual/alternative resolution may
        // only have removed nodes from the set.
        for node in install_order.into_iter().filter(|n| install_set.contains(n)) {
            if let Some(pkg) = graph.node_weight(node) {
                let pkgver = &pkg.pkgver;
                
                // Check if already installed
                if let Some(installed_ver) = self.installed_packages.get(&pkg.name) {
                    if installed_ver != pkgver {
                        // Different version - update
                        to_update.push((installed_ver.clone(), pkgver.clone()));
                    }
                    // Same version - already installed, skip
                } else {
                    // New package - install
                    to_install.push(pkgver.clone());
                }
                
                // Add sizes
                if let Some(repo_pkg) = self.repo_data.packages.get(pkgver) {
                    total_download += repo_pkg.size;
                    total_installed += repo_pkg.installed_size;
                }
            }
        }
        
        Ok(ResolvedDeps {
            install: to_install,
            update: to_update,
            remove: Vec::new(),
            download_size: total_download,
            installed_size: total_installed,
        })
    }
    
    /// Resolve dependencies for removing packages
    pub fn resolve_remove(&mut self, targets: &[String], recursive: bool) -> Result<ResolvedDeps> {
        let graph = self.build_graph()?;
        let mut to_remove = Vec::new();
        
        for target in targets {
            if let Some(node) = self.find_package_node(&graph, target) {
                if let Some(pkg) = graph.node_weight(node) {
                    to_remove.push(pkg.pkgver.clone());
                    
                    if recursive {
                        // Find reverse dependencies (packages that depend on this)
                        let revdeps = graph.reverse_reachable_from(node);
                        for rev in revdeps {
                            if let Some(rpkg) = graph.node_weight(rev) {
                                // Check if this reverse dependency is installed
                                if self.installed_packages.get(&rpkg.name) == Some(&rpkg.pkgver) {
                                    to_remove.push(rpkg.pkgver.clone());
                                }
                            }
                        }
                    }
                }
            }
        }
        
        // Remove duplicates
        to_remove.sort();
        to_remove.dedup();
        
        let mut total_installed = 0u64;
        for pkgver in &to_remove {
            if let Some(repo_pkg) = self.repo_data.packages.get(pkgver) {
                total_installed += repo_pkg.installed_size;
            }
        }
        
        Ok(ResolvedDeps {
            install: Vec::new(),
            update: Vec::new(),
            remove: to_remove,
            download_size: 0,
            installed_size: total_installed,
        })
    }
    
    /// Build dependency graph from repository and installed packages
    fn build_graph(&self) -> Result<DependencyGraph> {
        let mut packages = Vec::new();
        
        // Add repository packages
        for (_pkgver, repo_pkg) in &self.repo_data.packages {
            let node = self.repo_package_to_node(repo_pkg)?;
            packages.push(node);
        }
        
        // Add installed packages that might not be in repo
        for (_name, pkgver) in &self.installed_packages {
            if !self.repo_data.packages.contains_key(pkgver) {
                // Create a minimal node for installed package
                if let Some(pkgd) = self.handle.pkgd(pkgver) {
                    let node = self.pkgdb_package_to_node(pkgver, pkgd)?;
                    packages.push(node);
                }
            }
        }
        
        let graph = build_graph_from_packages(packages);
        Ok(graph)
    }
    
    /// Convert repository package to graph node
    fn repo_package_to_node(&self, pkg: &RepoPackage) -> Result<PackageNode> {
        let depends = pkg.depends.iter()
            .map(|d| self.parse_dependency(d))
            .collect::<Result<Vec<_>>>()?;
        
        let provides = pkg.provides.iter().cloned().collect();
        let conflicts = pkg.conflicts.iter().cloned().collect();
        let replaces = pkg.replaces.iter().cloned().collect();
        
        Ok(PackageNode {
            pkgver: pkg.pkgver.clone(),
            name: pkg.name.clone(),
            version: pkg.version.clone(),
            depends,
            provides,
            conflicts,
            replaces,
            architecture: pkg.arch.clone(),
            is_virtual: false,
            alternatives: pkg.alternatives.iter().cloned().collect(),
        })
    }
    
    /// Convert pkgdb package to graph node
    fn pkgdb_package_to_node(&self, pkgver: &str, dict: &PlistDictionary) -> Result<PackageNode> {
        let name = dict.get("pkgname").and_then(|v| v.as_string()).unwrap_or("").to_string();
        let version = pkg_version(pkgver).unwrap_or("").to_string();
        let arch = dict.get("architecture").and_then(|v| v.as_string()).unwrap_or("x86_64").to_string();
        
        let depends = dict.get("depends").and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_string()).map(|s| s.to_string()).collect::<Vec<_>>())
            .unwrap_or_default()
            .iter()
            .map(|d| self.parse_dependency(d))
            .collect::<Result<Vec<_>>>()?;
        
        let provides = dict.get("provides").and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_string()).map(|s| s.to_string()).collect())
            .unwrap_or_default();
        let conflicts = dict.get("conflicts").and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_string()).map(|s| s.to_string()).collect())
            .unwrap_or_default();
        let replaces = dict.get("replaces").and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_string()).map(|s| s.to_string()).collect())
            .unwrap_or_default();
        let alternatives = dict.get("alternatives").and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_string()).map(|s| s.to_string()).collect())
            .unwrap_or_default();
        
        Ok(PackageNode {
            pkgver: pkgver.to_string(),
            name,
            version,
            depends,
            provides,
            conflicts,
            replaces,
            architecture: arch,
            is_virtual: false,
            alternatives,
        })
    }
    
    /// Parse a dependency string
    fn parse_dependency(&self, dep: &str) -> Result<Dependency> {
        // Check if it's a virtual package
        let _is_virtual = dep.starts_with("virtual:") || dep.starts_with("cmd:");
        
        // Parse version constraint
        let constraint = if let Some(idx) = dep.find(|c: char| c == '>' || c == '<' || c == '=') {
            dep[idx..].to_string()
        } else {
            String::new()
        };
        
        let name = if constraint.is_empty() {
            dep.to_string()
        } else {
            dep[..dep.len() - constraint.len()].to_string()
        };
        
        Ok(Dependency::new(name, constraint))
    }
    
    /// Find a package node in the graph by pkgver or pattern
    fn find_package_node(&self, graph: &DependencyGraph, pattern: &str) -> Option<NodeIndex> {
        // Try exact pkgver match first
        if let Some(node) = graph.get_node(pattern) {
            return Some(node);
        }
        
        // Try pattern match
        if let Some(name) = pkgpattern_name(pattern) {
            let versions = graph.get_versions(&name);
            for node in versions {
                if let Some(pkg) = graph.node_weight(node) {
                    if pkgpattern_match(&pkg.pkgver, pattern) == 1 {
                        return Some(node);
                    }
                }
            }
        }
        
        // Try by name only
        let versions = graph.get_versions(pattern);
        if let Some(&node) = versions.last() { // Pick highest version
            return Some(node);
        }
        
        None
    }
    
    /// Resolve a virtual package to a provider
    fn resolve_virtual_package(&mut self, virtual_pkg: &str) -> Option<String> {
        // Check cache first
        if let Some(cached) = self.virtual_packages.get(virtual_pkg) {
            return Some(cached.clone());
        }
        
        // Use pkgdb to find virtual package
        if let Some(provider) = self.handle.pkgdb_get_virtualpkg(virtual_pkg) {
            self.virtual_packages.insert(virtual_pkg.to_string(), provider.clone());
            return Some(provider);
        }
        
        // Search in repository
        for (pkgver, pkg) in &self.repo_data.packages {
            for prov in &pkg.provides {
                if pkg_name(prov) == Some(virtual_pkg.to_string()) || prov == virtual_pkg {
                    self.virtual_packages.insert(virtual_pkg.to_string(), pkgver.clone());
                    return Some(pkgver.clone());
                }
            }
        }
        
        None
    }
    
    /// Check if dependencies are satisfied by installed packages
    pub fn check_satisfied(&mut self, pkgver: &str) -> Result<bool> {
        if let Some(repo_pkg) = self.repo_data.packages.get(pkgver) {
            for dep in &repo_pkg.depends {
                if !self.is_dependency_satisfied(dep)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
    
    /// Check if a single dependency is satisfied
    fn is_dependency_satisfied(&mut self, dep: &str) -> Result<bool> {
        let dep_obj = self.parse_dependency(dep)?;
        
        if dep_obj.is_virtual {
            // Virtual package - check if any provider is installed
            if let Some(provider) = self.resolve_virtual_package(&dep_obj.name) {
                return Ok(self.installed_packages.values().any(|v| v == &provider));
            }
            return Ok(false);
        }
        
        // Regular package - check if installed with matching version
        if let Some(installed_ver) = self.installed_packages.get(&dep_obj.name) {
            if dep_obj.constraint.is_empty() {
                return Ok(true);
            }
            // Check version constraint
            let installed_version = pkg_version(installed_ver).unwrap_or("");
            if pkgpattern_match(installed_version, &format!("{}{}", dep_obj.name, dep_obj.constraint)) == 1 {
                return Ok(true);
            }
        }
        
        Ok(false)
    }
}

/// Compute the optimal install order (topological sort)
pub fn compute_install_order(graph: &DependencyGraph, packages: &[NodeIndex]) -> Result<Vec<NodeIndex>> {
    // Get topological order
    let sorted = graph.topological_sort()?;
    
    // Filter to only include requested packages
    let requested: HashSet<_> = packages.iter().copied().collect();
    let result: Vec<_> = sorted.into_iter()
        .filter(|n| requested.contains(n))
        .collect();
    
    Ok(result)
}

/// Check for file conflicts between packages
pub fn check_file_conflicts(
    repo_data: &RepoData,
    to_install: &[String],
    handle: &Handle,
) -> Result<Vec<(String, String, String)>> {
    // Map file -> (pkgver, file_info)
    let mut file_map: HashMap<String, (String, PlistDictionary)> = HashMap::new();
    let mut conflicts = Vec::new();
    
    // Check installed packages first
    if let Some(pkgdb) = &handle.pkgdb {
        for (key, val) in pkgdb {
            if let Some(dict) = val.as_dictionary() {
                if dict.get("state").and_then(|v| v.as_string()) == Some("installed") {
                    if let Some(files_dict) = dict.get("files").and_then(|v| v.as_dictionary()) {
                        for (file, file_info) in files_dict {
                            if let Some(file_dict) = file_info.as_dictionary() {
                                file_map.insert(file.clone(), (key.clone(), file_dict.clone()));
                            }
                        }
                    }
                }
            }
        }
    }
    
    // Check packages to install
    for pkgver in to_install {
        if let Some(repo_pkg) = repo_data.packages.get(pkgver) {
            for (file, file_info) in &repo_pkg.files {
                if let Some(file_dict) = file_info.as_dictionary() {
                    if let Some((existing_pkg, _)) = file_map.get(file) {
                        if existing_pkg != pkgver {
                            conflicts.push((
                                existing_pkg.clone(),
                                pkgver.clone(),
                                file.clone(),
                            ));
                        }
                    } else {
                        file_map.insert(file.clone(), (pkgver.clone(), file_dict.clone()));
                    }
                }
            }
        }
    }
    
    Ok(conflicts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xbps::obj::Dict;
    
    #[test]
    fn test_parse_dependency() {
        let dep = "foo>=1.0";
        let parsed = parse_dependency_string(dep).unwrap();
        assert_eq!(parsed.name, "foo");
        assert_eq!(parsed.constraint, ">=1.0");
        
        let dep2 = "bar";
        let parsed2 = parse_dependency_string(dep2).unwrap();
        assert_eq!(parsed2.name, "bar");
        assert_eq!(parsed2.constraint, "");
        
        let dep3 = "virtual:cmd:sh";
        let parsed3 = parse_dependency_string(dep3).unwrap();
        assert_eq!(parsed3.name, "virtual:cmd:sh");
        assert!(parsed3.is_virtual);
    }
    
    fn parse_dependency_string(dep: &str) -> Result<Dependency> {
        let is_virtual = dep.starts_with("virtual:") || dep.starts_with("cmd:");
        
        let constraint = if let Some(idx) = dep.find(|c: char| c == '>' || c == '<' || c == '=') {
            dep[idx..].to_string()
        } else {
            String::new()
        };
        
        let name = if constraint.is_empty() {
            dep.to_string()
        } else {
            dep[..dep.len() - constraint.len()].to_string()
        };
        
        Ok(Dependency::new(name, constraint))
    }
}