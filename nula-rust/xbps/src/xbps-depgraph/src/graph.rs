//! Dependency graph implementation for xbps-dgraph

use std::collections::{HashMap, HashSet, VecDeque};
use petgraph::graph::{DiGraph, NodeIndex};
use petgraph::algo::{toposort, kosaraju_scc};
use petgraph::visit::EdgeRef;
use crate::error::{Result, DepGraphError};

/// Package node in the dependency graph
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PackageNode {
    pub pkgver: String,
    pub name: String,
    pub version: String,
    pub depends: Vec<Dependency>,
    pub provides: Vec<String>,
    pub conflicts: Vec<String>,
    pub replaces: Vec<String>,
    pub architecture: String,
    pub is_virtual: bool,
    pub alternatives: Vec<String>,
}

/// Dependency specification
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Dependency {
    pub name: String,
    pub constraint: String,  // e.g., ">=1.0", "=1.0.0", ""
    pub is_virtual: bool,
}

impl Dependency {
    pub fn new(name: String, constraint: String) -> Self {
        let is_virtual = name.starts_with("virtual:") || name.starts_with("cmd:");
        Self { name, constraint, is_virtual }
    }

    pub fn matches(&self, pkg: &PackageNode) -> bool {
        crate::version::check_version_constraint(&pkg.version, &self.constraint)
    }
}

/// Dependency graph using petgraph
#[derive(Debug, Clone)]
pub struct DependencyGraph {
    graph: DiGraph<PackageNode, DependencyEdge>,
    node_map: HashMap<String, NodeIndex>,  // pkgver -> node index
    name_to_versions: HashMap<String, Vec<NodeIndex>>,  // name -> list of versions
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencyEdge {
    pub dep: Dependency,
    pub is_reverse: bool,  // true for reverse dependencies (revdeps)
}

impl DependencyGraph {
    /// Create a new empty dependency graph
    pub fn new() -> Self {
        Self {
            graph: DiGraph::new(),
            node_map: HashMap::new(),
            name_to_versions: HashMap::new(),
        }
    }

    /// Add a package to the graph
    pub fn add_package(&mut self, pkg: PackageNode) -> NodeIndex {
        let pkgver = pkg.pkgver.clone();
        let name = pkg.name.clone();
        let idx = self.graph.add_node(pkg);
        self.node_map.insert(pkgver, idx);
        self.name_to_versions.entry(name).or_default().push(idx);
        idx
    }

    /// Get node index by pkgver
    pub fn get_node(&self, pkgver: &str) -> Option<NodeIndex> {
        self.node_map.get(pkgver).copied()
    }

    /// Get all versions of a package by name
    pub fn get_versions(&self, name: &str) -> Vec<NodeIndex> {
        self.name_to_versions.get(name).cloned().unwrap_or_default()
    }

    /// Add a dependency edge
    pub fn add_dependency(&mut self, from: NodeIndex, to: NodeIndex, dep: Dependency) {
        self.graph.add_edge(from, to, DependencyEdge { dep, is_reverse: false });
    }

    /// Add a reverse dependency edge
    pub fn add_revdep(&mut self, from: NodeIndex, to: NodeIndex, dep: Dependency) {
        self.graph.add_edge(from, to, DependencyEdge { dep, is_reverse: true });
    }

    /// Get the underlying petgraph
    pub fn graph(&self) -> &DiGraph<PackageNode, DependencyEdge> {
        &self.graph
    }

    /// Get mutable reference to the graph
    pub fn graph_mut(&mut self) -> &mut DiGraph<PackageNode, DependencyEdge> {
        &mut self.graph
    }

    /// Number of nodes
    pub fn node_count(&self) -> usize {
        self.graph.node_count()
    }

    /// Number of edges
    pub fn edge_count(&self) -> usize {
        self.graph.edge_count()
    }

    /// Get all node indices
    pub fn nodes(&self) -> impl Iterator<Item = NodeIndex> + '_ {
        self.graph.node_indices()
    }

    /// Get package node by index
    pub fn node_weight(&self, idx: NodeIndex) -> Option<&PackageNode> {
        self.graph.node_weight(idx)
    }

    /// Get mutable package node by index
    pub fn node_weight_mut(&mut self, idx: NodeIndex) -> Option<&mut PackageNode> {
        self.graph.node_weight_mut(idx)
    }

    /// Kahn's algorithm for topological sort
    /// Returns topological order or error if cycle detected
    pub fn topological_sort(&self) -> Result<Vec<NodeIndex>> {
        let sorted = toposort(&self.graph, None)
            .map_err(|_| DepGraphError::CircularDependency("Cycle detected in dependency graph".to_string()))?;
        Ok(sorted)
    }

    /// Detect cycles using Kosaraju's algorithm
    /// Returns list of strongly connected components (SCCs) with size > 1
    pub fn detect_cycles(&self) -> Vec<Vec<NodeIndex>> {
        let sccs = kosaraju_scc(&self.graph);
        sccs.into_iter()
            .filter(|scc| scc.len() > 1)
            .collect()
    }

    /// Find all nodes reachable from a given node (transitive dependencies).
    ///
    /// Edges point from a dependency (provider) to the package that needs it
    /// (see `build_graph_from_packages`), so dependencies are the *sources*
    /// of incoming edges.
    pub fn reachable_from(&self, start: NodeIndex) -> HashSet<NodeIndex> {
        let mut visited = HashSet::new();
        let mut stack = vec![start];

        while let Some(node) = stack.pop() {
            if visited.insert(node) {
                for edge in self.graph.edges_directed(node, petgraph::Direction::Incoming) {
                    if !edge.weight().is_reverse {
                        stack.push(edge.source());
                    }
                }
            }
        }
        visited
    }

    /// Find all nodes that (transitively) depend on a given node
    /// (reverse dependencies): the targets of outgoing edges.
    pub fn reverse_reachable_from(&self, start: NodeIndex) -> HashSet<NodeIndex> {
        let mut visited = HashSet::new();
        let mut stack = vec![start];

        while let Some(node) = stack.pop() {
            if visited.insert(node) {
                for edge in self.graph.edges_directed(node, petgraph::Direction::Outgoing) {
                    if !edge.weight().is_reverse {
                        stack.push(edge.target());
                    }
                }
            }
        }
        visited
    }

    /// Compute the optimal install set for a list of target packages
    /// This includes all transitive dependencies, resolving virtual packages and alternatives
    pub fn compute_install_set(&self, targets: &[NodeIndex]) -> Result<Vec<NodeIndex>> {
        let mut install_set = HashSet::new();
        let mut to_process: VecDeque<NodeIndex> = targets.iter().copied().collect();

        while let Some(node) = to_process.pop_front() {
            if install_set.insert(node) {
                // Dependencies are the sources of incoming edges. When several
                // versions satisfy the same dependency, take the newest one
                // (libxbps picks the best match from the repository pool).
                let mut best: HashMap<&str, NodeIndex> = HashMap::new();
                for edge in self.graph.edges_directed(node, petgraph::Direction::Incoming) {
                    if edge.weight().is_reverse {
                        continue;
                    }
                    let cand = edge.source();
                    let name = edge.weight().dep.name.as_str();
                    match best.get(name) {
                        Some(&cur) => {
                            let (a, b) = (&self.graph[cand].version, &self.graph[cur].version);
                            if crate::version::cmpver(a, b) > 0 {
                                best.insert(name, cand);
                            }
                        }
                        None => {
                            best.insert(name, cand);
                        }
                    }
                }
                to_process.extend(best.into_values());
            }
        }

        // Dependencies first (topological order of the whole graph,
        // restricted to the install set).
        let mut sorted = self.topological_sort()?;
        sorted.retain(|n| install_set.contains(n));

        Ok(sorted)
    }

    /// Check for conflicts in the install set
    /// Returns list of (pkg1, pkg2, conflict_reason) tuples
    pub fn check_conflicts(&self, install_set: &[NodeIndex]) -> Vec<(NodeIndex, NodeIndex, String)> {
        let mut conflicts = Vec::new();
        let install_set: HashSet<_> = install_set.iter().copied().collect();
        let nodes: Vec<_> = install_set.iter().copied().collect();
        
        // Check each pair only once
        for i in 0..nodes.len() {
            let node1 = nodes[i];
            if let Some(pkg1) = self.node_weight(node1) {
                // Check explicit conflicts
                for conflict_name in &pkg1.conflicts {
                    for j in i+1..nodes.len() {
                        let node2 = nodes[j];
                        if let Some(pkg2) = self.node_weight(node2) {
                            if pkg2.name == *conflict_name {
                                conflicts.push((node1, node2, format!("Explicit conflict: {} conflicts with {}", pkg1.name, pkg2.name)));
                            }
                        }
                    }
                }
                
                // Check version conflicts (same package name, different versions)
                for j in i+1..nodes.len() {
                    let node2 = nodes[j];
                    if let Some(pkg2) = self.node_weight(node2) {
                        if pkg1.name == pkg2.name && pkg1.version != pkg2.version {
                            conflicts.push((node1, node2, format!("Version conflict: {} {} vs {}", pkg1.name, pkg1.version, pkg2.version)));
                        }
                    }
                }
            }
        }
        
        conflicts
    }

    /// Resolve virtual package dependencies
    /// For each virtual dependency, find the best matching provider
    pub fn resolve_virtual_packages(&self, install_set: &mut HashSet<NodeIndex>) -> Result<()> {
        let mut to_add = Vec::new();
        
        for &node in install_set.iter() {
            if let Some(pkg) = self.node_weight(node) {
                for dep in &pkg.depends {
                    if dep.is_virtual {
                        // Find providers for this virtual package
                        let providers: Vec<_> = self.nodes()
                            .filter(|&n| {
                                if let Some(p) = self.node_weight(n) {
                                    p.provides.iter().any(|prov| prov == &dep.name)
                                } else { false }
                            })
                            .filter(|&n| dep.matches(self.node_weight(n).unwrap()))
                            .collect();
                        
                        if providers.is_empty() {
                            return Err(DepGraphError::VirtualPackageError(
                                format!("No provider found for virtual package: {}", dep.name)
                            ));
                        }
                        
                        // Pick the best provider (highest version by default)
                        let best = providers.iter()
                            .max_by(|a, b| {
                                let va = self.node_weight(**a).unwrap().version.clone();
                                let vb = self.node_weight(**b).unwrap().version.clone();
                                crate::version::cmpver_ordering(&va, &vb)
                            });
                        
                        if let Some(&best_node) = best {
                            to_add.push(best_node);
                        }
                    }
                }
            }
        }
        
        // Add transitive dependencies of virtual package providers
        for node in to_add {
            let deps = self.reachable_from(node);
            install_set.extend(deps);
        }
        
        Ok(())
    }

    /// Handle alternative packages
    /// Alternative packages provide the same functionality but only one can be installed
    pub fn resolve_alternatives(&self, install_set: &mut HashSet<NodeIndex>) -> Result<()> {
        // Group packages by alternative group
        let mut alt_groups: HashMap<String, Vec<NodeIndex>> = HashMap::new();
        
        for &node in install_set.iter() {
            if let Some(pkg) = self.node_weight(node) {
                for alt in &pkg.alternatives {
                    alt_groups.entry(alt.clone()).or_default().push(node);
                }
            }
        }
        
        // For each alternative group, ensure only one is selected
        for members in alt_groups.into_values() {
            if members.len() > 1 {
                // Keep the first one (could be smarter - prefer installed, higher version, etc.)
                for &remove in &members[1..] {
                    install_set.remove(&remove);
                    // Also need to remove its dependencies that are no longer needed
                }
            }
        }
        
        Ok(())
    }

    /// Output graph in DOT format for visualization
    pub fn to_dot(&self) -> String {
        let mut dot = String::new();
        dot.push_str("digraph dependencies {\n");
        dot.push_str("  rankdir=LR;\n");
        dot.push_str("  node [shape=box];\n");
        
        for node in self.graph.node_indices() {
            if let Some(pkg) = self.graph.node_weight(node) {
                let label = format!("{}\\n{}", pkg.name, pkg.version);
                let color = if pkg.is_virtual { "lightblue" } else { "lightgray" };
                dot.push_str(&format!("  \"{}\" [label=\"{}\", style=filled, fillcolor={}];\n", 
                    pkg.pkgver, label, color));
            }
        }
        
        for edge in self.graph.edge_references() {
            let from = self.graph.node_weight(edge.source()).map(|p| p.pkgver.as_str()).unwrap_or("");
            let to = self.graph.node_weight(edge.target()).map(|p| p.pkgver.as_str()).unwrap_or("");
            let dep = &edge.weight().dep;
            let style = if edge.weight().is_reverse { "dashed" } else { "solid" };
            let label = if dep.constraint.is_empty() {
                dep.name.clone()
            } else {
                format!("{} {}", dep.name, dep.constraint)
            };
            dot.push_str(&format!("  \"{}\" -> \"{}\" [label=\"{}\", style={}];\n", from, to, label, style));
        }
        
        dot.push_str("}\n");
        dot
    }
}

impl Default for DependencyGraph {
    fn default() -> Self {
        Self::new()
    }
}

/// Build a dependency graph from a list of package property dictionaries
pub fn build_graph_from_packages(packages: Vec<PackageNode>) -> DependencyGraph {
    let mut graph = DependencyGraph::new();
    
    // First pass: add all packages
    let mut pkg_nodes = HashMap::new();
    for pkg in packages {
        let idx = graph.add_package(pkg.clone());
        pkg_nodes.insert(pkg.pkgver.clone(), idx);
    }
    
    // Second pass: add dependency edges
    // First collect all edges to add to avoid borrow checker issues
    let mut edges_to_add = Vec::new();
    
    for (_, &idx) in &pkg_nodes {
        if let Some(pkg) = graph.node_weight(idx) {
            for dep in &pkg.depends {
                // Find matching providers
                let providers: Vec<_> = pkg_nodes.iter()
                    .filter(|(_, &provider_idx)| {
                        if let Some(p) = graph.node_weight(provider_idx) {
                            p.name == dep.name && dep.matches(p)
                        } else { false }
                    })
                    .collect();
                
                for (_, &provider_idx) in providers {
                    // Edge from provider (dependency) to dependent (package)
                    // This ensures dependencies come before dependents in topological sort
                    edges_to_add.push((provider_idx, idx, dep.clone()));
                }
            }
        }
    }
    
    // Now add all edges
    for (from, to, dep) in edges_to_add {
        graph.add_dependency(from, to, dep);
    }
    
    graph
}

/// Simplified SAT solver for version constraints
/// Given a set of packages and constraints, find a valid assignment
pub fn solve_version_constraints(
    packages: &[PackageNode],
    constraints: &[(String, String)],  // (package_name, constraint)
) -> Result<HashMap<String, String>> {  // package_name -> selected_version
    // This is a simplified version - real SAT solving is NP-complete
    // We use a greedy approach: for each package, pick the highest version
    // that satisfies all constraints
    
    let mut result = HashMap::new();
    let packages_by_name: HashMap<_, _> = packages.iter()
        .map(|p| (p.name.clone(), p))
        .collect();
    
    for (name, constraint) in constraints {
        if let Some(pkg) = packages_by_name.get(name) {
            if crate::version::check_version_constraint(&pkg.version, constraint) {
                result.insert(name.clone(), pkg.version.clone());
            } else {
                // Try to find another version
                let matching: Vec<_> = packages.iter()
                    .filter(|p| p.name == *name && crate::version::check_version_constraint(&p.version, constraint))
                    .collect();
                
                if let Some(best) = matching.iter()
                    .max_by(|a, b| crate::version::cmpver_ordering(&a.version, &b.version)) {
                    result.insert(name.clone(), best.version.clone());
                } else {
                    return Err(DepGraphError::UnsatisfiableDependency(
                        format!("No version of {} satisfies constraint {}", name, constraint)
                    ));
                }
            }
        } else {
            return Err(DepGraphError::PackageNotFound(
                format!("Package {} not found", name)
            ));
        }
    }
    
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_dependency_graph_basic() {
        let mut graph = DependencyGraph::new();
        
        let pkg_a = PackageNode {
            pkgver: "a-1.0_1".to_string(),
            name: "a".to_string(),
            version: "1.0_1".to_string(),
            depends: vec![Dependency::new("b".to_string(), ">=1.0".to_string())],
            provides: vec![],
            conflicts: vec![],
            replaces: vec![],
            architecture: "x86_64".to_string(),
            is_virtual: false,
            alternatives: vec![],
        };
        
        let pkg_b = PackageNode {
            pkgver: "b-1.0_1".to_string(),
            name: "b".to_string(),
            version: "1.0_1".to_string(),
            depends: vec![],
            provides: vec![],
            conflicts: vec![],
            replaces: vec![],
            architecture: "x86_64".to_string(),
            is_virtual: false,
            alternatives: vec![],
        };
        
        let idx_a = graph.add_package(pkg_a);
        let idx_b = graph.add_package(pkg_b);
        
        // Edge from dependency (b) to dependent (a)
        graph.add_dependency(idx_b, idx_a, Dependency::new("b".to_string(), ">=1.0".to_string()));
        
        let sorted = graph.topological_sort().unwrap();
        assert_eq!(sorted.len(), 2);
        // b should come before a
        assert!(sorted.iter().position(|&n| n == idx_b).unwrap() < 
                sorted.iter().position(|&n| n == idx_a).unwrap());
    }
    
    #[test]
    fn test_cycle_detection() {
        let mut graph = DependencyGraph::new();
        
        let pkg_a = PackageNode {
            pkgver: "a-1.0_1".to_string(),
            name: "a".to_string(),
            version: "1.0_1".to_string(),
            depends: vec![Dependency::new("b".to_string(), "".to_string())],
            provides: vec![],
            conflicts: vec![],
            replaces: vec![],
            architecture: "x86_64".to_string(),
            is_virtual: false,
            alternatives: vec![],
        };
        
        let pkg_b = PackageNode {
            pkgver: "b-1.0_1".to_string(),
            name: "b".to_string(),
            version: "1.0_1".to_string(),
            depends: vec![Dependency::new("a".to_string(), "".to_string())],
            provides: vec![],
            conflicts: vec![],
            replaces: vec![],
            architecture: "x86_64".to_string(),
            is_virtual: false,
            alternatives: vec![],
        };
        
        let idx_a = graph.add_package(pkg_a);
        let idx_b = graph.add_package(pkg_b);
        
        graph.add_dependency(idx_a, idx_b, Dependency::new("b".to_string(), "".to_string()));
        graph.add_dependency(idx_b, idx_a, Dependency::new("a".to_string(), "".to_string()));
        
        let cycles = graph.detect_cycles();
        assert_eq!(cycles.len(), 1);
        assert_eq!(cycles[0].len(), 2);
    }
    
    #[test]
    fn test_conflict_detection() {
        let mut graph = DependencyGraph::new();
        
        let pkg_a1 = PackageNode {
            pkgver: "a-1.0_1".to_string(),
            name: "a".to_string(),
            version: "1.0_1".to_string(),
            depends: vec![],
            provides: vec![],
            conflicts: vec![],
            replaces: vec![],
            architecture: "x86_64".to_string(),
            is_virtual: false,
            alternatives: vec![],
        };
        
        let pkg_a2 = PackageNode {
            pkgver: "a-2.0_1".to_string(),
            name: "a".to_string(),
            version: "2.0_1".to_string(),
            depends: vec![],
            provides: vec![],
            conflicts: vec![],
            replaces: vec![],
            architecture: "x86_64".to_string(),
            is_virtual: false,
            alternatives: vec![],
        };
        
        let idx_a1 = graph.add_package(pkg_a1);
        let idx_a2 = graph.add_package(pkg_a2);
        
        let conflicts = graph.check_conflicts(&[idx_a1, idx_a2]);
        assert_eq!(conflicts.len(), 1);
        assert!(conflicts[0].2.contains("Version conflict"));
    }
    
    #[test]
    fn test_dot_output() {
        let mut graph = DependencyGraph::new();
        
        let pkg_a = PackageNode {
            pkgver: "a-1.0_1".to_string(),
            name: "a".to_string(),
            version: "1.0_1".to_string(),
            depends: vec![],
            provides: vec![],
            conflicts: vec![],
            replaces: vec![],
            architecture: "x86_64".to_string(),
            is_virtual: false,
            alternatives: vec![],
        };
        
        graph.add_package(pkg_a);
        
        let dot = graph.to_dot();
        assert!(dot.contains("digraph dependencies"));
        assert!(dot.contains("a-1.0_1"));
    }
}
#[cfg(test)]
mod install_set_tests {
    use super::*;

    fn node(pkgver: &str, deps: &[(&str, &str)]) -> PackageNode {
        let (name, version) = pkgver.rsplit_once('-').unwrap();
        PackageNode {
            pkgver: pkgver.into(),
            name: name.into(),
            version: version.into(),
            depends: deps.iter().map(|(n, c)| Dependency::new(n.to_string(), c.to_string())).collect(),
            provides: vec![],
            conflicts: vec![],
            replaces: vec![],
            architecture: "x86_64".into(),
            is_virtual: false,
            alternatives: vec![],
        }
    }

    #[test]
    fn transitive_deps_in_dependency_order() {
        let g = build_graph_from_packages(vec![
            node("app-2.0_1", &[("liba", ">=1.0_1")]),
            node("liba-1.0_1", &[("libb", ">=0.5_1")]),
            node("libb-0.5_1", &[]),
            node("libb-0.6_1", &[]),
            node("other-1.0_1", &[]),
        ]);
        let app = g.get_node("app-2.0_1").unwrap();
        let set: Vec<String> = g
            .compute_install_set(&[app])
            .unwrap()
            .into_iter()
            .map(|n| g.node_weight(n).unwrap().pkgver.clone())
            .collect();
        // newest libb wins, deps come before dependents, unrelated pkgs excluded
        assert_eq!(set, vec!["libb-0.6_1", "liba-1.0_1", "app-2.0_1"]);
        let libb = g.get_node("libb-0.6_1").unwrap();
        let rev: HashSet<String> = g
            .reverse_reachable_from(libb)
            .into_iter()
            .map(|n| g.node_weight(n).unwrap().pkgver.clone())
            .collect();
        assert!(rev.contains("app-2.0_1") && rev.contains("liba-1.0_1"));
    }
}
