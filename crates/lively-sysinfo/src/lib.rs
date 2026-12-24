//! Shared, demand-driven Windows telemetry. Errors are delivered to subscribers.
pub mod audio;
pub mod hardware;
mod low_bins;
pub mod mixer;
pub mod now_playing;
pub mod source;
pub use hardware::{HardwareSampler, HardwareUsage};
pub use source::{CallbackSubscription, EventSource, EventSubscription, Source, Subscription};
