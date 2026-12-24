// Import the node type - Purpose: Store window nodes
use crate::data_model::GuardNode;
// Import the error helpers - Purpose: Report bad history lines
use crate::error_model::{error_model_from_json, GuardResult};
// Import the repeated key checker - Purpose: Refuse a repeated key before parsing
use crate::repeated_json_key_checking::repeated_json_key_checking_check_lines;
// Import the storage trait - Purpose: Keep history in plain files
use crate::storage_adapter::StorageAdapter;
// Import the serialization traits - Purpose: Write JSON Lines
use serde::{Deserialize, Serialize};

// Derive cloning and serialization for the window record - Purpose: Write and read lines
#[derive(Debug, Clone, Serialize, Deserialize)]
// Define a structure called WindowRecord - Purpose: Hold one feature of one window
pub struct WindowRecord {
    // Declare the field window_identifier - Purpose: Name the window
    pub window_identifier: String,
    // Declare the field node - Purpose: Hold the production node of that window
    pub node: GuardNode,
}

// Derive cloning and serialization for the alert record - Purpose: Write and read lines
#[derive(Debug, Clone, Serialize, Deserialize)]
// Define a structure called AlertRecord - Purpose: Remember one sent alert
pub struct AlertRecord {
    // Declare the field deduplication_key - Purpose: Identify the alert and route
    pub deduplication_key: String,
    // Declare the field sent_at - Purpose: Say when it was sent in seconds since 1970
    pub sent_at: i64,
}

// Define a trait called HistoryStore - Purpose: State what the core needs from history
pub trait HistoryStore {
    // Declare the ability to say whether a window is recorded - Purpose: Avoid recording a window twice
    fn history_store_has_window(&self, window_identifier: &str) -> GuardResult<bool>;
    // Declare the ability to append window records - Purpose: Record each evaluated window
    fn history_store_append_window(&mut self, records: &[WindowRecord]) -> GuardResult<()>;
    // Declare the ability to read the last windows of a feature in order - Purpose: Build rolling baselines
    fn history_store_last_windows(&self, feature_identifier: &str, count: usize, exclude_window: &str) -> GuardResult<Vec<GuardNode>>;
    // Declare the ability to read when an alert was last sent - Purpose: Apply cooldowns
    fn history_store_last_sent(&self, deduplication_key: &str) -> GuardResult<Option<i64>>;
    // Declare the ability to record a sent alert - Purpose: Remember it for the cooldown
    fn history_store_record_alert(&mut self, deduplication_key: &str, sent_at: i64) -> GuardResult<()>;
}

// Define a structure called JsonLinesHistory - Purpose: Keep history as JSON Lines files through the storage adapter
pub struct JsonLinesHistory<'a> {
    // Declare the field storage - Purpose: Reach the files
    pub storage: &'a dyn StorageAdapter,
    // Declare the field folder - Purpose: Name the history location
    pub folder: String,
}

// Implement helpers for JsonLinesHistory - Purpose: Share the line reading and appending
impl<'a> JsonLinesHistory<'a> {
    // Define a function called history_store_read_lines with a file name - Purpose: Read every record of one file
    fn history_store_read_lines<T: for<'de> Deserialize<'de>>(&self, name: &str) -> GuardResult<Vec<T>> {
        // Create a text variable called location - Purpose: Name the file
        let location = format!("{}/{}", self.folder.trim_end_matches('/'), name);
        // Return an empty list when the file does not exist - Purpose: Start history empty
        if !self.storage.storage_adapter_exists(&location) { return Ok(Vec::new()); }
        // Read the file bytes - Purpose: Load the records
        let bytes = self.storage.storage_adapter_read(&location)?;
        // Refuse a repeated key on any line first - Purpose: Tampered storage must not be read silently
        repeated_json_key_checking_check_lines(&bytes, &location)?;
        // Return each non-empty line parsed as a record - Purpose: Reject damaged lines loudly
        String::from_utf8_lossy(&bytes).lines().filter(|line| !line.trim().is_empty()).map(|line| serde_json::from_str(line).map_err(|error| error_model_from_json(&error, &location))).collect()
    }
    // Define a function called history_store_append_lines with a file name and records - Purpose: Append records to one file atomically
    fn history_store_append_lines<T: Serialize>(&self, name: &str, records: &[T]) -> GuardResult<()> {
        // Create a text variable called location - Purpose: Name the file
        let location = format!("{}/{}", self.folder.trim_end_matches('/'), name);
        // Create a text variable called text holding the old content or nothing - Purpose: Keep earlier records
        let mut text = if self.storage.storage_adapter_exists(&location) { String::from_utf8_lossy(&self.storage.storage_adapter_read(&location)?).to_string() } else { String::new() };
        // Add each record as one line of sorted-key JSON - Purpose: Follow the JSON Lines format
        for record in records { text.push_str(&serde_json::to_string(&serde_json::to_value(record).unwrap_or_default()).unwrap_or_default()); text.push('\n'); }
        // Return the result of writing the whole file atomically - Purpose: Never leave a half-written history
        self.storage.storage_adapter_write(&location, text.as_bytes())
    }
}

// Implement HistoryStore for JsonLinesHistory - Purpose: Provide the default history store
impl<'a> HistoryStore for JsonLinesHistory<'a> {
    // Define the has-window ability - Purpose: Detect a recorded window
    fn history_store_has_window(&self, window_identifier: &str) -> GuardResult<bool> {
        // Return whether any record has that window - Purpose: Answer the question
        Ok(self.history_store_read_lines::<WindowRecord>("windows.jsonl")?.iter().any(|record| record.window_identifier == window_identifier))
    }
    // Define the append ability - Purpose: Record a window
    fn history_store_append_window(&mut self, records: &[WindowRecord]) -> GuardResult<()> {
        // Return the result of appending the records - Purpose: Save them
        self.history_store_append_lines("windows.jsonl", records)
    }
    // Define the read ability - Purpose: Fetch the last windows of one feature
    fn history_store_last_windows(&self, feature_identifier: &str, count: usize, exclude_window: &str) -> GuardResult<Vec<GuardNode>> {
        // Create a list called all of every record - Purpose: Filter it
        let all = self.history_store_read_lines::<WindowRecord>("windows.jsonl")?;
        // Create a list called nodes of this feature's earlier windows - Purpose: Keep append order
        let mut nodes: Vec<GuardNode> = all.into_iter().filter(|record| record.node.feature_identifier == feature_identifier && record.window_identifier != exclude_window).map(|record| record.node).collect();
        // Create a number variable called skip - Purpose: Keep only the last count windows
        let skip = nodes.len().saturating_sub(count);
        // Return the last windows - Purpose: Hand them to the caller
        Ok(nodes.split_off(skip))
    }
    // Define the last-sent ability - Purpose: Support cooldowns
    fn history_store_last_sent(&self, deduplication_key: &str) -> GuardResult<Option<i64>> {
        // Return the latest send time for the key - Purpose: Answer the question
        Ok(self.history_store_read_lines::<AlertRecord>("alerts.jsonl")?.iter().filter(|record| record.deduplication_key == deduplication_key).map(|record| record.sent_at).max())
    }
    // Define the record-alert ability - Purpose: Remember a sent alert
    fn history_store_record_alert(&mut self, deduplication_key: &str, sent_at: i64) -> GuardResult<()> {
        // Return the result of appending one alert record - Purpose: Save it
        self.history_store_append_lines("alerts.jsonl", &[AlertRecord { deduplication_key: deduplication_key.to_string(), sent_at }])
    }
}
