use std::{net::SocketAddr, path::PathBuf, process::ExitCode, sync::Arc, time::Duration};

use anyhow::{Context as _, anyhow, bail, ensure};
use ironrdp::{
    connector::{
        self, ClientConnector, ConnectionResult, Credentials, DesktopSize, Sequence as _,
        connection_activation::ConnectionActivationState,
    },
    core::WriteBuf,
    graphics::image_processing::PixelFormat,
    pdu::{
        gcc::{ConnectionType, KeyboardType, RdpVersion},
        rdp::capability_sets::{MajorPlatformType, RailSupportLevel},
    },
    session::{ActiveStageBuilder, ActiveStageOutput, image::DecodedImage},
};
use ironrdp_tokio::{FramedWrite as _, NetworkClient, TokioFramed};
use tokio::{io::AsyncWriteExt as _, net::TcpStream, time::timeout};
use tokio_rustls::{TlsConnector, client::TlsStream, rustls};
use x509_cert::der::Decode as _;

const USAGE: &str = "Usage: lively-rdp-check <loopback-ip:port> <computer> <user> <password> <server.cer> <seconds>";

struct Args {
    address: SocketAddr,
    computer: String,
    username: String,
    password: String,
    certificate: PathBuf,
    hold: Duration,
}

impl Args {
    fn parse(args: Vec<String>) -> anyhow::Result<Self> {
        let [address, computer, username, password, certificate, seconds] =
            <[String; 6]>::try_from(args).map_err(|_| anyhow!("expected six arguments"))?;
        let address: SocketAddr = address.parse().context("invalid IP address or port")?;
        ensure!(
            address.ip().is_loopback(),
            "RDP must use a loopback address"
        );
        let seconds: u64 = seconds.parse().context("invalid hold time")?;
        ensure!(
            (1..=120).contains(&seconds),
            "hold time must be 1 to 120 seconds"
        );
        Ok(Self {
            address,
            computer,
            username,
            password,
            certificate: certificate.into(),
            hold: Duration::from_secs(seconds),
        })
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--help"] {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let args = match Args::parse(args) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("{error}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(args).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("RDP failed: {error:#}");
            ExitCode::FAILURE
        }
    }
}

type Framed = TokioFramed<TlsStream<TcpStream>>;

async fn run(args: Args) -> anyhow::Result<()> {
    println!("Connecting to {}", args.address);
    let hold = args.hold;
    let (connection, mut framed) = timeout(Duration::from_secs(25), connect(args))
        .await
        .context("timed out negotiating RDP after 25 s")??;
    println!("RDP active for {} s", hold.as_secs());
    // A quiet desktop may send nothing before the hold time expires.
    if let Ok(result) = timeout(hold, service_session(connection, &mut framed)).await {
        return result;
    }
    let (mut tls, _) = framed.into_inner();
    timeout(Duration::from_secs(5), tls.shutdown())
        .await
        .context("timed out closing the RDP connection")?
        .context("closing the RDP connection")?;
    println!("RDP disconnected");
    Ok(())
}

async fn connect(args: Args) -> anyhow::Result<(ConnectionResult, Framed)> {
    let certificate =
        std::fs::read(&args.certificate).context("read the guest's RDP certificate")?;
    let tls_config = crate::tls::client_config(certificate);
    let server_name = rustls::pki_types::ServerName::try_from(args.computer.clone())
        .context("invalid guest computer name")?;
    let address = args.address;
    let socket = TcpStream::connect(address)
        .await
        .context("connect to the RDP listener")?;
    let mut connector = ClientConnector::new(rdp_config(args), socket.local_addr()?);
    let mut plain = TokioFramed::new(socket);
    let upgrade = ironrdp_tokio::connect_begin(&mut plain, &mut connector)
        .await
        .context("negotiate RDP security")?;
    let (socket, leftover) = plain.into_inner();
    ensure!(
        leftover.is_empty(),
        "unexpected data before the RDP TLS handshake"
    );
    let tls = TlsConnector::from(Arc::new(tls_config))
        .connect(server_name, socket)
        .await
        .context("RDP TLS handshake with the pinned guest certificate")?;
    let key = tls
        .get_ref()
        .1
        .peer_certificates()
        .and_then(|chain| chain.first())
        .context("RDP server sent no certificate")?;
    let key =
        x509_cert::Certificate::from_der(key.as_ref()).context("decode the RDP certificate")?;
    let key = key
        .tbs_certificate
        .subject_public_key_info
        .subject_public_key
        .as_bytes()
        .context("RDP public key is not byte aligned")?
        .to_vec();
    let upgraded = ironrdp_tokio::mark_as_upgraded(upgrade, &mut connector);
    let mut framed = TokioFramed::new(tls);
    let connection = ironrdp_tokio::connect_finalize(
        upgraded,
        connector,
        &mut framed,
        &mut LocalAccount,
        address.ip().to_string().into(),
        key,
        None,
    )
    .await
    .context("authenticate and activate the RDP session")?
    .into_connected()?;
    Ok((connection, framed))
}

// The guest's local account uses NTLM within CredSSP and needs no domain server.
struct LocalAccount;

impl NetworkClient for LocalAccount {
    async fn send(
        &mut self,
        _: &connector::sspi::generator::NetworkRequest,
    ) -> connector::ConnectorResult<Vec<u8>> {
        Err(connector::general_err!(
            "unexpected external authentication request"
        ))
    }
}

async fn service_session(connection: ConnectionResult, framed: &mut Framed) -> anyhow::Result<()> {
    let mut image = DecodedImage::new(
        PixelFormat::RgbA32,
        connection.desktop_size.width,
        connection.desktop_size.height,
    );
    let activation = connection.activation_factory.clone();
    let mut stage = ActiveStageBuilder {
        static_channels: connection.static_channels,
        user_channel_id: connection.user_channel_id,
        io_channel_id: connection.io_channel_id,
        message_channel_id: connection.message_channel_id,
        share_id: connection.share_id,
        compression_type: connection.compression_type,
        enable_server_pointer: connection.enable_server_pointer,
        pointer_software_rendering: connection.pointer_software_rendering,
    }
    .build();
    loop {
        let (action, frame) = framed.read_pdu().await.context("read active RDP frame")?;
        for output in stage
            .process(&mut image, action, &frame, framed.last_read_at())
            .context("process active RDP frame")?
        {
            match output {
                ActiveStageOutput::ResponseFrame(response) => {
                    framed
                        .write_all(&response)
                        .await
                        .context("write active RDP response")?;
                }
                ActiveStageOutput::SessionId(id) => println!("Windows reports session {id}"),
                ActiveStageOutput::Terminate(reason) => {
                    bail!("RDP ended before the hold time: {}", reason.description());
                }
                ActiveStageOutput::DeactivateAll => {
                    let mut sequence = activation.create();
                    let mut output = WriteBuf::new();
                    while !sequence.state().is_terminal() {
                        ironrdp_tokio::single_sequence_step(framed, &mut sequence, &mut output)
                            .await
                            .context("reactivate the RDP desktop")?;
                    }
                    let ConnectionActivationState::Finalized {
                        desktop_size,
                        share_id,
                        enable_server_pointer,
                        pointer_software_rendering,
                        static_channel_chunk_size,
                        ..
                    } = sequence.connection_activation_state()
                    else {
                        bail!("RDP desktop reactivation did not finish");
                    };
                    ensure!(
                        stage.reactivate(
                            sequence.io_channel_id(),
                            sequence.user_channel_id(),
                            share_id,
                            enable_server_pointer,
                            pointer_software_rendering,
                            static_channel_chunk_size,
                        ),
                        "invalid RDP virtual channel size after reactivation"
                    );
                    image = DecodedImage::new(
                        PixelFormat::RgbA32,
                        desktop_size.width,
                        desktop_size.height,
                    );
                }
                ActiveStageOutput::ServerRedirection(_) => bail!("unexpected RDP redirection"),
                _ => {}
            }
        }
    }
}

#[expect(
    deprecated,
    reason = "the IronRDP config literal requires the legacy audio field"
)]
fn rdp_config(args: Args) -> connector::Config {
    connector::Config {
        credentials: Credentials::UsernamePassword {
            username: args.username,
            password: args.password,
        },
        domain: Some(args.computer),
        enable_tls: false,
        enable_credssp: true,
        enable_standard_rdp_security: false,
        keyboard_type: KeyboardType::IBM_ENHANCED,
        keyboard_subtype: 0,
        keyboard_layout: 0,
        keyboard_functional_keys_count: 12,
        connection_type: ConnectionType::Lan,
        ime_file_name: String::new(),
        dig_product_id: String::new(),
        desktop_size: DesktopSize {
            width: 1280,
            height: 800,
        },
        monitor_layout: None,
        bitmap: None,
        client_build: 0,
        client_name: "LivelyRdpCheck".into(),
        client_dir: String::new(),
        platform: MajorPlatformType::WINDOWS,
        enable_server_pointer: false,
        request_data: None,
        autologon: false,
        enable_audio_playback: false,
        enable_audio_capture: false,
        redirect_multiple_audio_devices: false,
        audio_playback_mode: None,
        compression_type: None,
        pointer_software_rendering: false,
        multitransport_flags: None,
        support_dyn_vc_gfx_protocol: false,
        rdp_version: RdpVersion::V5_PLUS,
        performance_flags: Default::default(),
        desktop_scale_factor: 0,
        desktop_physical_size: None,
        desktop_orientation: None,
        device_scale_factor: None,
        monitor_extended_layout: None,
        relative_mouse_input: false,
        hardware_id: None,
        license_cache: None,
        timezone_info: Default::default(),
        dynamic_time_zone: None,
        alternate_shell: String::new(),
        work_dir: String::new(),
        remote_application_mode: false,
        rail_support_level: RailSupportLevel::empty(),
    }
}

mod tls;

#[cfg(test)]
mod tests {
    use super::*;

    fn args(address: &str, seconds: &str) -> anyhow::Result<Args> {
        Args::parse(
            [
                address,
                "LIVELYTEST",
                "tester",
                "tester",
                "test.cer",
                seconds,
            ]
            .map(String::from)
            .into(),
        )
    }

    #[test]
    fn accepts_only_loopback_addresses() {
        assert!(args("127.0.0.2:3389", "30").is_ok());
        assert!(args("192.0.2.1:3389", "30").is_err());
    }

    #[test]
    fn bounds_the_hold_time() {
        assert_eq!(
            args("127.0.0.2:3389", "30").unwrap().hold,
            Duration::from_secs(30)
        );
        for value in ["0", "121", "bad"] {
            assert!(args("127.0.0.2:3389", value).is_err());
        }
    }
}
