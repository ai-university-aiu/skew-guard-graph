// Import the downstream walk - Purpose: Find edges on blast paths
use crate::blast_radius::blast_radius_downstream;
// Import the graph types - Purpose: Draw nodes and links
use crate::data_model::{GuardGraph, Level, Relation};
// Import the feature helper - Purpose: Match nodes to findings
use crate::graph::graph_feature_of;
// Import the report type - Purpose: Color by health
use crate::report_model::GuardReport;
// Import the sorted collections - Purpose: Keep the drawing deterministic
use std::collections::{BTreeMap, BTreeSet};

// Define a function called dot_format_color with a health score - Purpose: Pick a fill color for a node
fn dot_format_color(score: Option<u32>) -> &'static str {
    // Conditional block: Choose by score - Purpose: Show health at a glance
    match score {
        // If unknown then lightgrey - Purpose: Show missing evidence
        None => "lightgrey",
        // If at least eighty then palegreen - Purpose: Show good health
        Some(value) if value >= 80 => "palegreen",
        // If at least fifty then khaki - Purpose: Show mild trouble
        Some(value) if value >= 50 => "khaki",
        // If above zero then orange - Purpose: Show real trouble
        Some(value) if value > 0 => "orange",
        // Otherwise tomato - Purpose: Show the worst health
        Some(_) => "tomato",
    }
}

// Define a function called dot_format_quote with text - Purpose: Quote a DOT identifier safely
fn dot_format_quote(text: &str) -> String {
    // Return the text in double quotes with escapes - Purpose: Keep the file parseable
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

// Define a function called dot_format_render with a graph and an optional report - Purpose: Draw the guard graph as DOT text
pub fn dot_format_render(graph: &GuardGraph, report: Option<&GuardReport>) -> String {
    // Create an empty map called scores - Purpose: Hold the health per feature
    let mut scores: BTreeMap<String, Option<u32>> = BTreeMap::new();
    // Create an empty set called breached - Purpose: Know where red edges start
    let mut breached: BTreeSet<String> = BTreeSet::new();
    // Loop block: For each finding of the report - Purpose: Gather scores and breaches
    for finding in report.map(|item| item.findings.as_slice()).unwrap_or(&[]) {
        // Record the feature score - Purpose: Color its nodes
        scores.insert(finding.feature_identifier.clone(), finding.node_health_score);
        // Remember breached features - Purpose: Start the red paths
        if matches!(finding.level, Level::Fail | Level::HashMismatch | Level::Warn) { breached.insert(finding.feature_identifier.clone()); }
    }
    // Create an empty set called red - Purpose: Hold features on a blast path
    let mut red: BTreeSet<String> = BTreeSet::new();
    // Add every feature downstream of a breach - Purpose: Mark the blast radius
    for feature in &breached { red.extend(blast_radius_downstream(graph, feature).into_keys()); }
    // Create a text variable called text opening the graph - Purpose: Start the DOT document
    let mut text = String::from("digraph skew_guard_graph {\n");
    // Loop block: For each node - Purpose: Draw it with its color
    for node in &graph.nodes {
        // Create a variable called score for the node - Purpose: Pick the color
        let score = scores.get(&node.feature_identifier).copied().unwrap_or(node.health_score);
        // Write the node line - Purpose: Draw the node
        text.push_str(&format!("  {} [style=filled, fillcolor={}];\n", dot_format_quote(&node.node_identifier), dot_format_color(score)));
    }
    // Write each model as a box - Purpose: Show who is hurt
    for model in &graph.models { text.push_str(&format!("  {} [shape=box];\n", dot_format_quote(&model.model_identifier))); }
    // Loop block: For each link - Purpose: Draw it
    for edge in &graph.edges {
        // Create a flag called on_path - Purpose: Color blast links red
        let on_path = edge.relation != Relation::PromotesToStage && red.contains(graph_feature_of(&edge.source_node_identifier));
        // Create a text variable called color - Purpose: Pick the edge color
        let color = if on_path { "red" } else { "black" };
        // Write the edge line - Purpose: Draw the link
        text.push_str(&format!("  {} -> {} [color={}, label={}];\n", dot_format_quote(&edge.source_node_identifier), dot_format_quote(&edge.target_node_identifier), color, dot_format_quote(&format!("{:?}", edge.relation))));
    }
    // Close the graph - Purpose: Finish the DOT document
    text.push_str("}\n");
    // Return the text - Purpose: Hand it to the caller
    text
}
