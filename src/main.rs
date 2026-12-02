mod config;
mod discord;
mod ovh;
mod watcher;

use std::time::Duration;

use anyhow::Result;
use tracing::info;
use tracing_subscriber::EnvFilter;

use crate::{config::Config, discord::DiscordWebhook, ovh::OvhClient, watcher::Watcher};

const HTTP_TIMEOUT: Duration = Duration::from_secs(15);

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = Config::from_env()?;

    let http = reqwest::Client::builder()
        .user_agent(concat!(
            env!("CARGO_PKG_NAME"),
            "/",
            env!("CARGO_PKG_VERSION")
        ))
        .timeout(HTTP_TIMEOUT)
        .build()?;

    let ovh = OvhClient::new(http.clone(), config.subsidiary.clone(), config.range.clone());
    let discord = DiscordWebhook::new(http, &config.webhook_url)?;

    let watched_models = config
        .models
        .iter()
        .map(u8::to_string)
        .collect::<Vec<_>>()
        .join("/");

    info!(
        range = %config.range,
        models = %watched_models,
        interval_secs = config.check_interval.as_secs(),
        "watcher started"
    );

    let watcher = Watcher::new(ovh, discord, config.models, config.status_message_id);

    tokio::select! {
        () = watcher.run(config.check_interval) => {}
        () = shutdown_signal() => info!("shutting down"),
    }

    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{signal, SignalKind};

        match signal(SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {}
        () = terminate => {}
    }
}
