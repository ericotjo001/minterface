//! Settings (environment):
//!   MINTERFACE_BIND       address to listen on        (default 127.0.0.1:8080)
//!   MINTERFACE_MAX_SEATS  most seats a host may open  (default 10)
use axum::serve::ListenerExt;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bind = std::env::var("MINTERFACE_BIND").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let seats = match std::env::var("MINTERFACE_MAX_SEATS") {
        Ok(v) => v.parse().ok().filter(|n| *n > 0).ok_or("MINTERFACE_MAX_SEATS must be a number above 0")?,
        Err(_) => server::DEFAULT_MAX_SEATS,
    };
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    println!("minterface server on http://{}", listener.local_addr()?);
    // Movements are tiny messages: send each at once instead of collecting them.
    let listener = listener.tap_io(|s| {
        let _ = s.set_nodelay(true);
    });
    axum::serve(listener, server::router(seats)).await?;
    Ok(())
}
