//! Starts the agent.

use sspd::{config::Config, harden, server::Server, session_events};
use std::process::ExitCode;
use tokio::{
    signal::unix::{SignalKind, signal},
    sync::mpsc,
};

fn main() -> ExitCode {
    // Before anything that could hold a secret, and before a thread starts.
    if let Err(failure) = harden::harden_process() {
        eprintln!("sspd does not start without its protection: {failure}");
        return ExitCode::FAILURE;
    }
    tracing_subscriber::fmt().with_ansi(false).with_writer(std::io::stderr).init();

    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            tracing::error!("{failure}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let config = Config::from_system()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|failure| format!("the agent could not start: {failure}"))?;

    runtime.block_on(async {
        let listen =
            |kind| signal(kind).map_err(|failure| format!("signals cannot be handled: {failure}"));
        let mut terminate = listen(SignalKind::terminate())?;
        let mut interrupt = listen(SignalKind::interrupt())?;
        let server = Server::bind(config)?;

        let (sender, events) = mpsc::channel(4);
        tokio::spawn(session_events::watch(sender));
        server
            .run(events, async {
                tokio::select! {
                    _ = terminate.recv() => {}
                    _ = interrupt.recv() => {}
                }
            })
            .await;

        Ok(())
    })
}
