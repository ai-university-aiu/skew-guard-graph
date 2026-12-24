// Import the graph types - Purpose: Build and check graphs
use crate::data_model::{data_model_normalize_node, GuardEdge, GuardGraph, GuardNode, ModelReference, Relation};
// Import the error helpers - Purpose: Report graph faults
use crate::error_model::{error_model_from_json, error_model_new, ErrorKind, GuardResult};
// Import the repeated key checker - Purpose: Refuse a repeated key before parsing
use crate::repeated_json_key_checking::repeated_json_key_checking_check;
// Import the sorted collections - Purpose: Keep every walk in a fixed order
use std::collections::{BTreeMap, BTreeSet};

// Define a function called graph_feature_of with a node identifier - Purpose: Cut the stage off a node identifier
pub fn graph_feature_of(node_identifier: &str) -> &str {
    // Return the text before the at sign - Purpose: Give the feature name
    node_identifier.split('@').next().unwrap_or(node_identifier)
}

// Define a function called graph_find_cycle with a graph - Purpose: Find nodes that sit on or behind a feeds_feature cycle
pub fn graph_find_cycle(graph: &GuardGraph) -> Vec<String> {
    // Create a map called incoming counting feeds_feature links into each node - Purpose: Start the removal procedure
    let mut incoming: BTreeMap<String, usize> = graph.nodes.iter().map(|node| (node.node_identifier.clone(), 0)).collect();
    // Create a list called links of the feeds_feature links - Purpose: Ignore other relations
    let links: Vec<&GuardEdge> = graph.edges.iter().filter(|edge| edge.relation == Relation::FeedsFeature).collect();
    // Loop block: For each link - Purpose: Count incoming links
    for link in &links {
        // Add one to the count of the target when it exists - Purpose: Fill the map
        if let Some(count) = incoming.get_mut(&link.target_node_identifier) { *count += 1; }
    }
    // Create an empty map called outgoing from each node to its targets - Purpose: Find the links leaving a node without scanning every link
    let mut outgoing: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    // Add every link to the map - Purpose: Build the adjacency list once
    for link in &links { outgoing.entry(link.source_node_identifier.as_str()).or_default().push(link.target_node_identifier.as_str()); }
    // Create a list called ready of nodes with no incoming link - Purpose: Begin removing from the top
    let mut ready: Vec<String> = incoming.iter().filter(|(_, count)| **count == 0).map(|(name, _)| name.clone()).collect();
    // Loop block: While a node with no incoming link remains - Purpose: Remove it and its outgoing links
    while let Some(name) = ready.pop() {
        // Remove the node from the map - Purpose: Mark it as processed
        incoming.remove(&name);
        // Loop block: For each link leaving the node - Purpose: Free its targets
        for target in outgoing.get(name.as_str()).into_iter().flatten() {
            // Conditional block: If the target remains then perform the following actions - Purpose: Update its count
            if let Some(count) = incoming.get_mut(*target) {
                // Subtract one from the count - Purpose: Record the removed link
                *count -= 1;
                // Queue the target when its count reaches zero - Purpose: Continue the removal
                if *count == 0 { ready.push(target.to_string()); }
            }
        }
    }
    // Return the remaining node identifiers - Purpose: A non-empty list means a cycle exists
    incoming.keys().cloned().collect()
}

// Define a function called graph_build with an identifier, nodes, edges and models - Purpose: Make a checked, sorted guard graph
pub fn graph_build(graph_identifier: &str, mut nodes: Vec<GuardNode>, mut edges: Vec<GuardEdge>, mut models: Vec<ModelReference>) -> GuardResult<GuardGraph> {
    // Fill the derived fields of every node - Purpose: Make identifiers consistent
    nodes.iter_mut().for_each(data_model_normalize_node);
    // Create an empty sorted set called known - Purpose: Detect duplicates
    let mut known: BTreeSet<String> = BTreeSet::new();
    // Loop block: For each node - Purpose: Reject duplicate identifiers
    for node in &nodes {
        // Conditional block: If the identifier was already present then perform the following actions - Purpose: Refuse the duplicate
        if !known.insert(node.node_identifier.clone()) {
            // Return a configuration_invalid error - Purpose: Name the duplicate
            return Err(error_model_new(ErrorKind::ConfigurationInvalid, &format!("Node {} appears twice", node.node_identifier), "nodes", "Keep one node per feature and stage"));
        }
    }
    // Create a set called model_names - Purpose: Check consumed_by_model targets
    let model_names: BTreeSet<&str> = models.iter().map(|model| model.model_identifier.as_str()).collect();
    // Loop block: For each edge - Purpose: Reject dangling links
    for edge in &edges {
        // Create a flag called target_known - Purpose: Allow a model as the target of consumed_by_model
        let target_known = known.contains(&edge.target_node_identifier) || (edge.relation == Relation::ConsumedByModel && model_names.contains(edge.target_node_identifier.as_str()));
        // Conditional block: If either end is unknown then perform the following actions - Purpose: Refuse dangling links
        if !known.contains(&edge.source_node_identifier) || !target_known {
            // Return a configuration_invalid error - Purpose: Name the dangling link
            return Err(error_model_new(ErrorKind::ConfigurationInvalid, &format!("Link {} to {} names an unknown node or model", edge.source_node_identifier, edge.target_node_identifier), "edges", "Add the missing node or remove the link"));
        }
    }
    // Sort nodes by identifier - Purpose: Keep output deterministic
    nodes.sort_by(|left, right| left.node_identifier.cmp(&right.node_identifier));
    // Sort edges by source then target - Purpose: Keep output deterministic
    edges.sort_by(|left, right| (&left.source_node_identifier, &left.target_node_identifier).cmp(&(&right.source_node_identifier, &right.target_node_identifier)));
    // Sort models by identifier - Purpose: Keep output deterministic
    models.sort_by(|left, right| left.model_identifier.cmp(&right.model_identifier));
    // Create the graph from the sorted parts - Purpose: Hold the result
    let graph = GuardGraph { schema_name: "guard_graph".to_string(), schema_version: "1".to_string(), graph_identifier: graph_identifier.to_string(), nodes, edges, models };
    // Create a list called cycle from the cycle finder - Purpose: Reject cyclic graphs
    let cycle = graph_find_cycle(&graph);
    // Conditional block: If a cycle exists then perform the following actions - Purpose: Refuse the graph
    if !cycle.is_empty() {
        // Return a graph_cycle_detected error naming the nodes - Purpose: Show where the cycle is
        return Err(error_model_new(ErrorKind::GraphCycleDetected, &format!("The feeds_feature links form a cycle through: {}", cycle.join(", ")), "edges", "Remove one feeds_feature link from the cycle"));
    }
    // Return the graph - Purpose: Hand it to the caller
    Ok(graph)
}

// Define a function called graph_load with bytes and a location - Purpose: Read and recheck a guard_graph file
pub fn graph_load(bytes: &[u8], location: &str) -> GuardResult<GuardGraph> {
    // Refuse a repeated key first - Purpose: Never let the last value silently win
    repeated_json_key_checking_check(bytes, location)?;
    // Parse the bytes as a guard graph - Purpose: Reject malformed files
    let graph: GuardGraph = serde_json::from_slice(bytes).map_err(|error| error_model_from_json(&error, location))?;
    // Conditional block: If the schema name is wrong then perform the following actions - Purpose: Refuse other files
    if graph.schema_name != "guard_graph" {
        // Return a schema_invalid error - Purpose: Tell the user what to fix
        return Err(error_model_new(ErrorKind::SchemaInvalid, "schema_name must be guard_graph", location, "Use a file written by build_graph"));
    }
    // Return the rebuilt and rechecked graph - Purpose: Enforce the same rules on loaded graphs
    graph_build(&graph.graph_identifier, graph.nodes, graph.edges, graph.models)
}

// Define a function called graph_feature_links with a graph - Purpose: Collapse feeds_feature links to feature level
pub fn graph_feature_links(graph: &GuardGraph) -> BTreeMap<String, BTreeSet<String>> {
    // Create an empty sorted map called links - Purpose: Hold each feature and the features it feeds
    let mut links: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // Loop block: For each feeds_feature link - Purpose: Record it at feature level
    for edge in graph.edges.iter().filter(|edge| edge.relation == Relation::FeedsFeature) {
        // Create the source and target feature names - Purpose: Ignore stages
        let (source, target) = (graph_feature_of(&edge.source_node_identifier), graph_feature_of(&edge.target_node_identifier));
        // Record the link unless it joins one feature to itself - Purpose: Skip self links
        if source != target { links.entry(source.to_string()).or_default().insert(target.to_string()); }
    }
    // Return the links - Purpose: Hand the map to the caller
    links
}
