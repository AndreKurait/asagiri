//! Images on the host: references, registry pulls and the blob store.

// Unsafe only in `proc`: two plain system calls with no pointers.
#![deny(unsafe_code)]

pub mod archive;
pub mod b64;
pub mod cancel;
pub mod compress;
pub mod goflate;
mod connect;
pub mod diffid;
#[doc(hidden)]
pub mod fault;
pub mod jsonfile;
pub mod mirror;
mod proc;
pub mod reference;
pub mod registry;
pub mod roots;
pub mod settings;
mod stamps;
pub mod storage;
pub mod store;
pub mod tags;

pub use cancel::Cancel;
pub use connect::tls_config;
pub use mirror::Mirror;
pub use reference::Reference;
pub use registry::{Client, Credentials, MirrorSource, Platform, Progress, PushProgress, set_mirror_source, set_proxy_source, set_registry_settings_source};
pub use settings::RegistrySettings;
pub use store::{Image, Layer, RunConfig, Store};
