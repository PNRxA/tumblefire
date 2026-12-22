use clap::Parser;
use tokio::net::TcpListener;
use tumblefire_server::{ServerConfig, serve_until};

/// Tumblefire dedicated server.
///
/// Speaks plain websocket (ws://). For wss://, run it behind a proxy that terminates TLS. Set
/// RUST_LOG (e.g. "tumblefire_server=debug") for more or less logging.
#[derive(Parser)]
#[command(version)]
struct Args {
    #[arg(long, env = "TUMBLEFIRE_PORT", default_value_t = 7777)]
    port: u16,
    /// Address to listen on; use 127.0.0.1 behind a proxy on the same machine
    #[arg(long, visible_alias = "bind", env = "TUMBLEFIRE_HOST", default_value = "0.0.0.0")]
    host: String,
    /// Bots top new rooms up to this many players (0 = no bots)
    #[arg(long, env = "TUMBLEFIRE_BOT_FILL", default_value_t = 3,
          value_parser = clap::value_parser!(u8).range(0..=7))]
    bot_fill: u8,
    /// Round wins that win a match
    #[arg(long, env = "TUMBLEFIRE_POINTS_TO_WIN", default_value_t = 5,
          value_parser = clap::value_parser!(u8).range(1..=15))]
    points_to_win: u8,
    /// Upper limit on simultaneous rooms
    #[arg(long, env = "TUMBLEFIRE_MAX_ROOMS", default_value_t = 200)]
    max_rooms: usize,
    /// Upper limit on simultaneous connections
    #[arg(long, env = "TUMBLEFIRE_MAX_CONNECTIONS", default_value_t = 2000)]
    max_connections: usize,
    /// Upper limit on simultaneous connections from one address (local ones are not counted)
    #[arg(long, env = "TUMBLEFIRE_MAX_CONNECTIONS_PER_ADDRESS", default_value_t = 64)]
    max_connections_per_address: usize,
    /// Take players' addresses from the X-Forwarded-For header. Only behind a proxy that sets it,
    /// or anybody can claim to be anyone
    #[arg(long, env = "TUMBLEFIRE_TRUST_PROXY")]
    trust_proxy: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "tumblefire_server=info".into());
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let args = Args::parse();
    let listener = TcpListener::bind((args.host.as_str(), args.port)).await?;
    tracing::info!("listening on ws://{}", listener.local_addr()?);
    let settings = ServerConfig {
        bot_fill: args.bot_fill,
        points_to_win: args.points_to_win,
        max_rooms: args.max_rooms,
        max_connections: args.max_connections,
        max_connections_per_address: args.max_connections_per_address,
        trust_proxy: args.trust_proxy,
        ..Default::default()
    };
    serve_until(listener, settings, stop_signal()).await;
    Ok(())
}

/// Ctrl-C, or SIGTERM from a service manager or container runtime.
async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
