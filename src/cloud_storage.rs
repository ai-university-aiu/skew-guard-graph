// Import the error helpers - Purpose: Map every cloud failure to the tool's own errors and exit codes
use crate::error_model::{error_model_new, ErrorKind, GuardError, GuardResult};
// Import the location helpers - Purpose: Parse and render cloud locations
use crate::location::{location_parse, location_render, Location, Platform};
// Import the storage trait and the size limit - Purpose: Serve the same four abilities as local storage under the same limit
use crate::storage_adapter::{StorageAdapter, STORAGE_ADAPTER_SIZE_LIMIT};
// Import the object store trait types - Purpose: Talk to any object store through one interface
use object_store::{path::Path as ObjectPath, ObjectStore, ObjectStoreExt, PutPayload};
// Import the sorted map - Purpose: Cache one store client per container
use std::collections::BTreeMap;
// Import the shared pointer and the mutex - Purpose: Share cached clients safely
use std::sync::{Arc, Mutex};

// Define the type of a function that builds a store client for a location - Purpose: Let tests inject an in-memory store while real runs use the platform adapters
pub type StoreFactory = Box<dyn Fn(&Location) -> GuardResult<Arc<dyn ObjectStore>> + Send + Sync>;

// Define a structure called CloudStorage - Purpose: Serve the storage trait for any object store through a small current-thread runtime
pub struct CloudStorage {
    // Declare the field factory - Purpose: Build one client per container on first use
    factory: StoreFactory,
    // Declare the field runtime - Purpose: Run the asynchronous client calls synchronously
    runtime: tokio::runtime::Runtime,
    // Declare the field clients - Purpose: Keep clients so one container is set up once
    clients: Mutex<BTreeMap<String, Arc<dyn ObjectStore>>>,
}

// Define a function called cloud_storage_new with a store factory - Purpose: Create the adapter and its small runtime
pub fn cloud_storage_new(factory: StoreFactory) -> GuardResult<CloudStorage> {
    // Create the current-thread runtime or an error - Purpose: Avoid background threads and keep behavior deterministic
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_| error_model_new(ErrorKind::InternalFault, "Cannot start the small runtime that cloud storage needs", "cloud_storage", "Report this defect"))?;
    // Return the adapter with an empty client cache - Purpose: Hand it to the router
    Ok(CloudStorage { factory, runtime, clients: Mutex::new(BTreeMap::new()) })
}

// Define a function called cloud_storage_map_error with a store error, a location and a kind - Purpose: Word every failure alike and never copy text that could hold a secret
pub fn cloud_storage_map_error(error: &object_store::Error, location: &str, kind: ErrorKind) -> GuardError {
    // Create the plain reason by the error category only - Purpose: Name the cause without echoing library text
    let (reason, advice) = match error {
        // If the object is missing then say so - Purpose: Tell the user the path is wrong
        object_store::Error::NotFound { .. } => ("the object was not found", "Check the bucket and path"),
        // If access was denied or credentials were refused then say so - Purpose: Point at the standard credential search
        object_store::Error::PermissionDenied { .. } | object_store::Error::Unauthenticated { .. } => ("access was denied or the credentials are missing or refused", "Check the standard credential settings for the platform and the permissions of the identity"),
        // If anything else happened then say so - Purpose: Never guess at the cause
        _ => ("the service could not be reached or the request failed", "Check the network and the location, then try again"),
    };
    // Return the error naming the location - Purpose: Give exit code three with a useful message
    error_model_new(kind, &format!("Cannot use the cloud object: {}", reason), location, advice)
}

// Define the methods of CloudStorage - Purpose: Group the helpers used by the four abilities
impl CloudStorage {
    // Define a function called cloud_storage_client with a location - Purpose: Find or build the client for the location's container
    fn cloud_storage_client(&self, parsed: &Location) -> GuardResult<Arc<dyn ObjectStore>> {
        // Create the cache key - Purpose: Separate containers and accounts
        let key = format!("{:?}/{}/{}", parsed.platform, parsed.container, parsed.account);
        // Lock the cache - Purpose: Allow safe sharing
        let mut clients = self.clients.lock().map_err(|_| error_model_new(ErrorKind::InternalFault, "The client cache is unusable", &key, "Report this defect"))?;
        // Conditional block: If the client is cached then return it - Purpose: Set each container up once
        if let Some(client) = clients.get(&key) { return Ok(client.clone()); }
        // Create the new client through the factory - Purpose: Use the platform adapter or a test store
        let client = (self.factory)(parsed)?;
        // Remember the client - Purpose: Reuse it
        clients.insert(key, client.clone());
        // Return the client - Purpose: Hand it to the caller
        Ok(client)
    }

    // Define a function called cloud_storage_resolve with a location and an error kind - Purpose: Parse a location and get its client and object path
    fn cloud_storage_resolve(&self, text: &str, kind: ErrorKind) -> GuardResult<(Location, Arc<dyn ObjectStore>, ObjectPath)> {
        // Create the parsed location with the caller's error kind - Purpose: Report bad write locations as unwritable
        let parsed = location_parse(text).map_err(|mut error| { error.error_kind = kind; error })?;
        // Conditional block: If the location is local then refuse - Purpose: Only cloud locations belong here
        if parsed.platform == Platform::Local { return Err(error_model_new(kind, "This adapter serves cloud locations only", text, "Use a gs://, s3:// or abfss:// location")); }
        // Create the client - Purpose: Reach the container
        let client = self.cloud_storage_client(&parsed).map_err(|mut error| { error.error_kind = kind; error })?;
        // Create the object path - Purpose: Translate the path into the client's form
        let object_path = ObjectPath::parse(&parsed.path).map_err(|_| error_model_new(kind, "The object path is not valid for the cloud service", text, "Use plain path segments"))?;
        // Return the three parts - Purpose: Let the abilities use them
        Ok((parsed, client, object_path))
    }
}

// Implement StorageAdapter for CloudStorage - Purpose: Let the core use cloud locations through the trait it already knows
impl StorageAdapter for CloudStorage {
    // Define the read ability - Purpose: Load an object after checking its size
    fn storage_adapter_read(&self, location: &str) -> GuardResult<Vec<u8>> {
        // Create the resolved parts - Purpose: Reach the object
        let (parsed, client, object_path) = self.cloud_storage_resolve(location, ErrorKind::LocationUnreadable)?;
        // Conditional block: If the path names no object then refuse - Purpose: A bucket root is not a file
        if parsed.path.is_empty() { return Err(error_model_new(ErrorKind::LocationUnreadable, "The location names no object", location, "Add the object path after the bucket")); }
        // Create the failure helper - Purpose: Word every read failure alike
        let failed = |error: object_store::Error| cloud_storage_map_error(&error, location, ErrorKind::LocationUnreadable);
        // Create the size from a header request - Purpose: Apply the size limit before reading the object into memory
        let size = self.runtime.block_on(client.head(&object_path)).map_err(failed)?.size;
        // Conditional block: If the object is too large then refuse - Purpose: Protect memory exactly as the local adapter does
        if size > STORAGE_ADAPTER_SIZE_LIMIT { return Err(error_model_new(ErrorKind::LocationUnreadable, "Cannot read the object: it is larger than 256 MiB", location, "Use a smaller object")); }
        // Create the bytes by getting the object - Purpose: Load the content
        let bytes = self.runtime.block_on(async { client.get(&object_path).await?.bytes().await }).map_err(|error| cloud_storage_map_error(&error, location, ErrorKind::LocationUnreadable))?;
        // Return the bytes as a vector - Purpose: Match the trait
        Ok(bytes.to_vec())
    }

    // Define the write ability - Purpose: Save an object in one atomic request
    fn storage_adapter_write(&self, location: &str, bytes: &[u8]) -> GuardResult<()> {
        // Create the resolved parts - Purpose: Reach the object
        let (parsed, client, object_path) = self.cloud_storage_resolve(location, ErrorKind::LocationUnwritable)?;
        // Conditional block: If the path names no object then refuse - Purpose: A bucket root is not a file
        if parsed.path.is_empty() { return Err(error_model_new(ErrorKind::LocationUnwritable, "The location names no object", location, "Add the object path after the bucket")); }
        // Put the bytes and map failures - Purpose: Cloud puts are all-or-nothing so readers never see half an object
        self.runtime.block_on(client.put(&object_path, PutPayload::from(bytes.to_vec()))).map(|_| ()).map_err(|error| cloud_storage_map_error(&error, location, ErrorKind::LocationUnwritable))
    }

    // Define the list ability - Purpose: List the objects directly under a prefix in sorted order
    fn storage_adapter_list(&self, prefix: &str) -> GuardResult<Vec<String>> {
        // Create the resolved parts - Purpose: Reach the prefix
        let (parsed, client, object_path) = self.cloud_storage_resolve(prefix, ErrorKind::LocationUnreadable)?;
        // Create the optional prefix path - Purpose: An empty path lists the container root
        let wanted = if parsed.path.is_empty() { None } else { Some(&object_path) };
        // Create the listing - Purpose: Ask for one level only, like the local folder listing
        let listing = self.runtime.block_on(client.list_with_delimiter(wanted)).map_err(|error| cloud_storage_map_error(&error, prefix, ErrorKind::LocationUnreadable))?;
        // Create the names as full locations - Purpose: Give callers locations they can read back
        let mut names: Vec<String> = listing.objects.iter().map(|object| location_render(&parsed, object.location.as_ref())).collect();
        // Sort the names - Purpose: Make folder reading deterministic
        names.sort();
        // Return the names - Purpose: Hand them to the caller
        Ok(names)
    }

    // Define the exists ability - Purpose: Say whether an object is there, treating every failure as absent
    fn storage_adapter_exists(&self, location: &str) -> bool {
        // Create the resolved parts or return false - Purpose: A bad location does not exist
        let Ok((parsed, client, object_path)) = self.cloud_storage_resolve(location, ErrorKind::LocationUnreadable) else { return false };
        // Return whether a header request succeeds for a named object - Purpose: Never fall back to guessing
        !parsed.path.is_empty() && self.runtime.block_on(client.head(&object_path)).is_ok()
    }
}
