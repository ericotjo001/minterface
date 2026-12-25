//! Settings (environment):
//!   MINTERFACE_BIND       address to listen on           (default 127.0.0.1:8080)
//!   MINTERFACE_MAX_SEATS  most seats a host may open     (default 10)
//!   MINTERFACE_ICE        JSON list of STUN/TURN servers (default: one public STUN server)
use server::{router, Settings};

fn settings() -> Result<Settings, String> {
    let mut s = Settings::default();
    if let Ok(v) = std::env::var("MINTERFACE_MAX_SEATS") {
        s.max_seats = v.parse().ok().filter(|n| *n > 0).ok_or("MINTERFACE_MAX_SEATS must be a number above 0")?;
    }
    if let Ok(v) = std::env::var("MINTERFACE_ICE") {
        s.ice = serde_json::from_str(&v).map_err(|e| format!("MINTERFACE_ICE: {e}"))?;
    }
    Ok(s)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bind = std::env::var("MINTERFACE_BIND").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let app = router(settings()?);
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    println!("minterface server on http://{}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}
