//! Shared, demand-driven Windows telemetry. Errors are delivered to subscribers.
pub mod audio;
pub mod hardware;
pub mod now_playing;
pub mod source;
pub use hardware::{GpuNameSelection, HardwareSampler, HardwareUsage, NetworkSelection};
pub use source::{CallbackSubscription, EventSource, EventSubscription, Source, Subscription};
