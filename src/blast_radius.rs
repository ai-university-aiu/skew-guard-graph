// Import the graph types - Purpose: Walk the graph
use crate::data_model::{GuardGraph, Relation};
// Import the error helpers - Purpose: Report unknown features
use crate::error_model::{error_model_new, ErrorKind, GuardResult};
// Import the graph helpers - Purpose: Walk feature links
use crate::graph::{graph_feature_links, graph_feature_of};
// Import the affected-model type - Purpose: Return the answer
use crate::report_model::BlastModel;
// Import the sorted collections and queue - Purpose: Walk breadth-first in a fixed order
use std::collections::{BTreeMap, BTreeSet, VecDeque};

// Define a function called blast_radius_downstream with a graph and a start feature - Purpose: Find every feature reached from the start, with its link distance
pub fn blast_radius_downstream(graph: &GuardGraph, start_feature: &str) -> BTreeMap<String, u32> {
    // Create the feature-level link map - Purpose: Walk by feature
    let links = graph_feature_links(graph);
    // Create an empty map called distance - Purpose: Record visited features and their distance
    let mut distance: BTreeMap<String, u32> = BTreeMap::new();
    // Create an empty queue - Purpose: Walk breadth-first so distances are shortest
    let mut queue: VecDeque<String> = VecDeque::new();
    // Record the start feature at distance zero - Purpose: Seed the walk
    distance.insert(start_feature.to_string(), 0);
    // Add the start feature to the queue - Purpose: Begin the walk
    queue.push_back(start_feature.to_string());
    // Loop block: While the queue is not empty - Purpose: Visit each feature once
    while let Some(feature) = queue.pop_front() {
        // Create a number variable called here with the distance of this feature - Purpose: Compute neighbor distances
        let here = distance[&feature];
        // Loop block: For each feature this one feeds - Purpose: Follow the links in sorted order
        for next in links.get(&feature).into_iter().flatten() {
            // Conditional block: If the feature is not yet visited then perform the following actions - Purpose: Visit it only once
            if !distance.contains_key(next) {
                // Record its distance - Purpose: Keep the shortest distance
                distance.insert(next.clone(), here + 1);
                // Add it to the queue - Purpose: Visit its neighbors later
                queue.push_back(next.clone());
            }
        }
    }
    // Return the distances - Purpose: Hand the reached features to the caller
    distance
}

// Define a function called blast_radius_compute with a graph and a start feature - Purpose: List every model a breached feature can harm, each once
pub fn blast_radius_compute(graph: &GuardGraph, start_feature: &str) -> GuardResult<Vec<BlastModel>> {
    // Conditional block: If no node has the feature then perform the following actions - Purpose: Refuse unknown features
    if !graph.nodes.iter().any(|node| node.feature_identifier == start_feature) {
        // Return a configuration_invalid error - Purpose: Name the unknown feature
        return Err(error_model_new(ErrorKind::ConfigurationInvalid, &format!("Feature {} is not in the graph", start_feature), "feature", "Use a feature name that appears in the guard graph"));
    }
    // Create the map of reached features - Purpose: Know where to look for models
    let distance = blast_radius_downstream(graph, start_feature);
    // Create an empty map called best of model distances - Purpose: Keep each model once at its shortest distance
    let mut best: BTreeMap<String, u32> = BTreeMap::new();
    // Loop block: For each consumed_by_model link - Purpose: Find models that read reached features
    for edge in graph.edges.iter().filter(|edge| edge.relation == Relation::ConsumedByModel) {
        // Conditional block: If the feature is reached then perform the following actions - Purpose: Record the model
        if let Some(reached) = distance.get(graph_feature_of(&edge.source_node_identifier)) {
            // Create an entry for the model with distance one more than the feature - Purpose: Count the final hop to the model
            let entry = best.entry(edge.target_node_identifier.clone()).or_insert(reached + 1);
            // Keep the smaller distance - Purpose: Report the nearest route
            *entry = (*entry).min(reached + 1);
        }
    }
    // Loop block: For each model that lists its features - Purpose: Include models declared by feature list
    for model in &graph.models {
        // Loop block: For each consumed feature - Purpose: Check whether it is reached
        for feature in &model.consumed_feature_identifiers {
            // Conditional block: If the feature is reached then perform the following actions - Purpose: Record the model
            if let Some(reached) = distance.get(feature) {
                // Create an entry for the model - Purpose: Count the final hop
                let entry = best.entry(model.model_identifier.clone()).or_insert(reached + 1);
                // Keep the smaller distance - Purpose: Report the nearest route
                *entry = (*entry).min(reached + 1);
            }
        }
    }
    // Create a set called known of model identifiers - Purpose: Ignore targets that are not declared models
    let known: BTreeSet<&str> = graph.models.iter().map(|model| model.model_identifier.as_str()).collect();
    // Create the list called result of affected models with their details - Purpose: Fill in owner and criticality
    let mut result: Vec<BlastModel> = best.into_iter().filter(|(name, _)| known.contains(name.as_str())).map(|(name, hops)| { let model = graph.models.iter().find(|item| item.model_identifier == name).unwrap(); BlastModel { model_identifier: name, owner: model.owner.clone(), criticality: model.criticality.clone(), hop_distance: hops } }).collect();
    // Sort by hop distance then model identifier - Purpose: Give the fixed order the Specification demands
    result.sort_by(|left, right| (left.hop_distance, &left.model_identifier).cmp(&(right.hop_distance, &right.model_identifier)));
    // Return the affected models - Purpose: Hand the answer to the caller
    Ok(result)
}
