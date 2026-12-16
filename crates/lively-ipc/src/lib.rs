//! Wire-compatible upstream schemas. Drop a subscription stream to cancel it.
//! No runtime, task, cache, polling loop or automatic subscription is created here.
pub mod commands {
    tonic::include_proto!("lively.grpc.common.proto.commands");
}
pub mod display {
    tonic::include_proto!("lively.grpc.common.proto.display");
}
pub mod settings {
    tonic::include_proto!("lively.grpc.common.proto.settings");
}
pub mod update {
    tonic::include_proto!("lively.grpc.common.proto.update");
}
pub mod desktop {
    tonic::include_proto!("lively.grpc.common.proto.desktop");
}
pub use commands::commands_service_client::CommandsServiceClient as CommandsClient;
pub use desktop::desktop_service_client::DesktopServiceClient as WinDesktopCoreClient;
pub use display::display_service_client::DisplayServiceClient as DisplayManagerClient;
pub use settings::settings_service_client::SettingsServiceClient as UserSettingsClient;
pub use update::update_service_client::UpdateServiceClient as AppUpdaterClient;
#[cfg(windows)]
mod pipe;
#[cfg(windows)]
pub use pipe::*;
