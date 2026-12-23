// Import the error helpers - Purpose: Report unreadable and unwritable locations
use crate::error_model::{error_model_new, ErrorKind, GuardResult};
// Import the file system module - Purpose: Read and write local files
use std::fs;
// Import the path type - Purpose: Handle local paths safely
use std::path::Path;

// Define the largest readable file size of 256 mebibytes - Purpose: Stop a hostile file from exhausting memory
pub const STORAGE_ADAPTER_SIZE_LIMIT: u64 = 268_435_456;

// Define a trait called StorageAdapter - Purpose: State the four abilities the core needs from storage
pub trait StorageAdapter {
    // Declare the ability to read the bytes at a location - Purpose: Load inputs
    fn storage_adapter_read(&self, location: &str) -> GuardResult<Vec<u8>>;
    // Declare the ability to write bytes atomically - Purpose: Save outputs without half-written files
    fn storage_adapter_write(&self, location: &str, bytes: &[u8]) -> GuardResult<()>;
    // Declare the ability to list the locations under a prefix - Purpose: Read folders of sketch files
    fn storage_adapter_list(&self, prefix: &str) -> GuardResult<Vec<String>>;
    // Declare the ability to say whether a location exists - Purpose: Start history stores empty
    fn storage_adapter_exists(&self, location: &str) -> bool;
}

// Define a structure called LocalStorage - Purpose: Serve plain local paths, the open source path that is always built
pub struct LocalStorage;

// Define a function called storage_adapter_local_path with a location - Purpose: Accept plain paths and file: paths and refuse cloud schemes that are not built
pub fn storage_adapter_local_path(location: &str) -> GuardResult<&str> {
    // Loop block: For each cloud scheme - Purpose: Name the unsupported platforms clearly
    for scheme in ["gs://", "s3://", "abfss://"] {
        // Conditional block: If the location uses that scheme then perform the following actions - Purpose: Refuse it honestly
        if location.starts_with(scheme) {
            // Return a location_unreadable error - Purpose: Never pretend a cloud adapter exists
            return Err(error_model_new(ErrorKind::LocationUnreadable, &format!("The {} adapter is NOT BUILT in this build; it needs the matching cargo feature (google_cloud, amazon_web_services or microsoft_azure)", scheme), location, "Copy the files to a local path or build with the feature flag for that platform"));
        }
    }
    // Return the path without a file: prefix - Purpose: Give the plain path to the file system
    Ok(location.strip_prefix("file:").unwrap_or(location))
}

// Implement StorageAdapter for LocalStorage - Purpose: Provide the local file system version
impl StorageAdapter for LocalStorage {
    // Define the read ability - Purpose: Load a local file
    fn storage_adapter_read(&self, location: &str) -> GuardResult<Vec<u8>> {
        // Create the plain path - Purpose: Reject cloud schemes
        let path = storage_adapter_local_path(location)?;
        // Create a helper called unreadable that builds the error - Purpose: Word every read failure alike
        let unreadable = |reason: String| error_model_new(ErrorKind::LocationUnreadable, &format!("Cannot read the file: {}", reason), location, "Check that the path exists and can be read");
        // Create a number variable called size from the file metadata - Purpose: Enforce the size limit
        let size = fs::metadata(path).map_err(|error| unreadable(error.to_string()))?.len();
        // Refuse files above the limit - Purpose: Protect memory
        if size > STORAGE_ADAPTER_SIZE_LIMIT { return Err(unreadable("the file is larger than 256 MiB".to_string())); }
        // Return the file bytes - Purpose: Give the caller the content
        fs::read(path).map_err(|error| unreadable(error.to_string()))
    }
    // Define the write ability - Purpose: Save a local file atomically
    fn storage_adapter_write(&self, location: &str, bytes: &[u8]) -> GuardResult<()> {
        // Create the plain path - Purpose: Reject cloud schemes
        let path = storage_adapter_local_path(location)?;
        // Create a helper called unwritable that builds the error - Purpose: Word every write failure alike
        let unwritable = |reason: String| error_model_new(ErrorKind::LocationUnwritable, &format!("Cannot write the file: {}", reason), location, "Check that the folder exists and can be written");
        // Create the parent folder when needed - Purpose: Let outputs go to new folders
        if let Some(parent) = Path::new(path).parent() { if !parent.as_os_str().is_empty() { fs::create_dir_all(parent).map_err(|error| unwritable(error.to_string()))?; } }
        // Create a text variable called temporary - Purpose: Write beside the final file so the rename is atomic
        let temporary = format!("{}.partial", path);
        // Write the bytes to the temporary file - Purpose: Stage the new content
        fs::write(&temporary, bytes).map_err(|error| unwritable(error.to_string()))?;
        // Return the result of renaming the temporary file over the final one - Purpose: Let readers see all of the old file or all of the new
        fs::rename(&temporary, path).map_err(|error| unwritable(error.to_string()))
    }
    // Define the list ability - Purpose: List the files in a local folder in sorted order
    fn storage_adapter_list(&self, prefix: &str) -> GuardResult<Vec<String>> {
        // Create the plain path - Purpose: Reject cloud schemes
        let path = storage_adapter_local_path(prefix)?;
        // Create the directory listing or an error - Purpose: Report a bad folder
        let entries = fs::read_dir(path).map_err(|error| error_model_new(ErrorKind::LocationUnreadable, &format!("Cannot list the folder: {}", error), prefix, "Check that the folder exists"));
        // Create a list called names of the file paths - Purpose: Collect the files
        let mut names: Vec<String> = entries?.filter_map(|entry| entry.ok()).filter(|entry| entry.path().is_file()).map(|entry| entry.path().to_string_lossy().to_string()).collect();
        // Sort the names - Purpose: Make folder reading deterministic
        names.sort();
        // Return the names - Purpose: Hand them to the caller
        Ok(names)
    }
    // Define the exists ability - Purpose: Test a local path
    fn storage_adapter_exists(&self, location: &str) -> bool {
        // Return whether the path exists - Purpose: Treat unsupported schemes as absent
        storage_adapter_local_path(location).map(|path| Path::new(path).exists()).unwrap_or(false)
    }
}
