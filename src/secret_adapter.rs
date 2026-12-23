// Import the error helpers - Purpose: Report unresolved references
use crate::error_model::{error_model_new, ErrorKind, GuardResult};

// Define a trait called SecretAdapter - Purpose: State the one ability the core needs from a secret store
pub trait SecretAdapter {
    // Declare the ability to resolve a reference to its value for one use - Purpose: Keep secret values out of files
    fn secret_adapter_resolve(&self, reference: &str) -> GuardResult<String>;
}

// Define a structure called LocalSecrets - Purpose: Resolve environment and file references, the open source path
pub struct LocalSecrets;

// Implement SecretAdapter for LocalSecrets - Purpose: Provide the local version
impl SecretAdapter for LocalSecrets {
    // Define the resolve ability - Purpose: Read a secret from the environment or a file
    fn secret_adapter_resolve(&self, reference: &str) -> GuardResult<String> {
        // Create a helper called missing that builds the error without ever printing a value - Purpose: Keep secrets out of errors
        let missing = |why: &str| error_model_new(ErrorKind::SecretMissing, &format!("The secret reference could not be resolved: {}", why), reference, "Set the variable or create the file named by the reference");
        // Conditional block: If the reference names an environment variable then perform the following actions - Purpose: Read it
        if let Some(name) = reference.strip_prefix("environment:") {
            // Return the variable value or an error - Purpose: Resolve the reference
            return std::env::var(name).map_err(|_| missing("the variable is not set"));
        }
        // Conditional block: If the reference names a file then perform the following actions - Purpose: Read it
        if let Some(path) = reference.strip_prefix("file:") {
            // Return the file text without trailing whitespace or an error - Purpose: Resolve the reference
            return std::fs::read_to_string(path).map(|text| text.trim_end().to_string()).map_err(|_| missing("the file cannot be read"));
        }
        // Return an error for cloud secret stores - Purpose: Never pretend a platform adapter exists
        Err(missing("this secret store is NOT BUILT in version 0.1.0"))
    }
}
