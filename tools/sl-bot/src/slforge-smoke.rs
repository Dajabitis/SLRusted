//! A bounded offline handshake for the five-second private-server smoke runner.
use std::path::PathBuf;
use std::time::Duration;

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let data = PathBuf::from(args.next().ok_or("missing data directory")?);
    let address = args.next().ok_or("missing server address")?.parse()?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let schema = sl_proto::Schema::load(&data.join("schema/schema.json"))?;
    let templates = sl_proto::Templates::load(&schema, &data.join("world/identities.json"))?;
    let mut bot = sl_bot::Bot::connect(address, schema, templates, Duration::from_secs(2))?;
    bot.wait_joined(Duration::from_secs(2))?;
    bot.disconnect();
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("SLForge smoke bot: {error}");
        std::process::exit(1);
    }
}
