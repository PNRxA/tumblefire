use clap::Parser;
use tokio::net::TcpListener;
use tumblefire_server::{RoomSettings, serve};

/// Tumblefire dedicated server
#[derive(Parser)]
struct Args {
    #[arg(long, default_value_t = 7777)]
    port: u16,
    #[arg(long, default_value = "0.0.0.0")]
    host: String,
    /// Bots top every room up to this many players
    #[arg(long, default_value_t = 4)]
    bot_fill: u8,
    /// Upper limit on simultaneous rooms
    #[arg(long, default_value_t = 200)]
    max_rooms: usize,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "tumblefire_server=info".into());
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let args = Args::parse();
    let listener = TcpListener::bind((args.host.as_str(), args.port)).await?;
    tracing::info!("listening on ws://{}", listener.local_addr()?);
    let settings = RoomSettings { bot_fill: args.bot_fill, max_rooms: args.max_rooms };
    tokio::select! {
        _ = serve(listener, settings) => {}
        _ = tokio::signal::ctrl_c() => tracing::info!("shutting down"),
    }
    Ok(())
}
