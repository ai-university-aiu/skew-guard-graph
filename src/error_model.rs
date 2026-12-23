// Import the serialization traits - Purpose: Let error reports be written as JSON and read back
use serde::{Deserialize, Serialize};
// Import the formatting module - Purpose: Let errors print as one readable line
use std::fmt;

// Derive copy, comparison and serialization for the error kind - Purpose: Let kinds be compared in tests and written to reports
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
// Write every error kind in lowercase snake_case - Purpose: Match the error kind names published in the Specification
#[serde(rename_all = "snake_case")]
// Define a list of error kinds - Purpose: Name every way the tool can fail so each maps to one exit code
pub enum ErrorKind {
    // Add the kind configuration_invalid - Purpose: Report bad arguments, duplicate nodes and dangling links
    ConfigurationInvalid,
    // Add the kind schema_invalid - Purpose: Report a file that does not match its schema
    SchemaInvalid,
    // Add the kind location_unreadable - Purpose: Report an input location that cannot be read
    LocationUnreadable,
    // Add the kind location_unwritable - Purpose: Report an output location that cannot be written
    LocationUnwritable,
    // Add the kind sketch_incompatible - Purpose: Report a sketch that cannot be parsed or compared
    SketchIncompatible,
    // Add the kind policy_invalid - Purpose: Report a policy file whose rules are broken
    PolicyInvalid,
    // Add the kind policy_ambiguous - Purpose: Report two policies that tie for the same feature
    PolicyAmbiguous,
    // Add the kind graph_cycle_detected - Purpose: Report a feeds_feature cycle in the graph
    GraphCycleDetected,
    // Add the kind waiver_invalid - Purpose: Report a waiver with no owner, no expiry or too long a life
    WaiverInvalid,
    // Add the kind secret_missing - Purpose: Report a secret reference that cannot be resolved
    SecretMissing,
    // Add the kind dispatch_failed - Purpose: Report an alert that could not be delivered
    DispatchFailed,
    // Add the kind internal_fault - Purpose: Report a defect inside the tool itself
    InternalFault,
}

// Derive debug, comparison and serialization for the error - Purpose: Let the error print in tests and become an error_report document
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called GuardError - Purpose: Carry the four parts of the error_report schema
pub struct GuardError {
    // Declare the field error_kind - Purpose: Say which kind of failure happened
    pub error_kind: ErrorKind,
    // Declare the field message - Purpose: Explain the failure in plain words
    pub message: String,
    // Declare the field location - Purpose: Point at the file or field that caused it
    pub location: String,
    // Declare the field remediation - Purpose: Tell the reader what to do next
    pub remediation: String,
}

// Define the alias GuardResult for a result with a GuardError - Purpose: Keep function signatures short and uniform
pub type GuardResult<T> = Result<T, GuardError>;

// Implement display for GuardError - Purpose: Allow the error to print as one line
impl fmt::Display for GuardError {
    // Define a function called fmt with a formatter - Purpose: Write the message and location into the output
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        // Write the message followed by the location in parentheses - Purpose: Give a short readable error line
        write!(formatter, "{} ({})", self.message, self.location)
    }
}

// Define a function called error_model_new with a kind, message, location and remediation - Purpose: Build an error in one call
pub fn error_model_new(error_kind: ErrorKind, message: &str, location: &str, remediation: &str) -> GuardError {
    // Return a new GuardError holding the four parts - Purpose: Hand the finished error to the caller
    GuardError { error_kind, message: message.to_string(), location: location.to_string(), remediation: remediation.to_string() }
}

// Define a function called error_model_exit_code with an error kind - Purpose: Map each kind to the exit code the Specification names
pub fn error_model_exit_code(error_kind: ErrorKind) -> i32 {
    // Conditional block: Choose the exit code by the kind - Purpose: Keep one rule for every command
    match error_kind {
        // If the kind is a storage or platform problem then return three - Purpose: Separate platform errors from input errors
        ErrorKind::LocationUnreadable | ErrorKind::LocationUnwritable | ErrorKind::SecretMissing => 3,
        // If the kind is a delivery failure then return four - Purpose: Let pipelines tell failed alerts from failed gates
        ErrorKind::DispatchFailed => 4,
        // If the kind is an internal fault then return five - Purpose: Mark defects of the tool itself
        ErrorKind::InternalFault => 5,
        // Otherwise return two - Purpose: Treat every remaining kind as an input, schema or configuration error
        _ => 2,
    }
}

// Define a function called error_model_from_json with a JSON error and a location - Purpose: Turn a parse failure into a schema_invalid error
pub fn error_model_from_json(source_error: &serde_json::Error, location: &str) -> GuardError {
    // Return a schema_invalid error that quotes the parser message - Purpose: Tell the user exactly why the file was refused
    error_model_new(ErrorKind::SchemaInvalid, &format!("The file is not valid for its schema: {}", source_error), location, "Fix the JSON so that it matches the published schema")
}

// Define a function called error_model_to_line with an error - Purpose: Render the error_report document on one line for standard error
pub fn error_model_to_line(error: &GuardError) -> String {
    // Return the error as sorted-key JSON text - Purpose: Give machines and people the same short report
    serde_json::to_string(&serde_json::to_value(error).unwrap_or(serde_json::Value::Null)).unwrap_or_default()
}
