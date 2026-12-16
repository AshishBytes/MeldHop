use std::{
    env,
    fs::File,
    io::{Read, Write},
    path::Path,
};

use anyhow::{Context, Result, bail, ensure};
use meldhop_protocol::{INVITE_LIMIT, Invitation};
use meldhop_transfer::{Receiver, send};

const USAGE: &str = "MeldHop CLI — Your devices. One workspace.\n\
                     meldhop receive <local-ipv4:port> <new-output-file> <new-ticket.invite>\n\
                     meldhop receive-qr <local-ipv4:port> <new-output-file> <new-private-qr.svg>\n\
                     meldhop send <ticket.invite> <source-file>\n\
                     meldhop --version";

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [cmd, address, output, ticket] if cmd == "receive" || cmd == "receive-qr" => {
            let destination = Path::new(output);
            ensure!(!destination.try_exists()?, "destination already exists");
            let parent = destination
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            ensure!(parent.is_dir(), "output directory must exist");
            let receiver = Receiver::bind(address.to_str().context("invalid address")?.parse()?)?;
            let ticket = Path::new(ticket);
            let parent = ticket
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let mut stage = tempfile::NamedTempFile::new_in(parent)?;
            if cmd == "receive-qr" {
                let payload = serde_json::to_vec(&receiver.invitation)?;
                let qr = qrcode::QrCode::new(payload)?;
                let svg = qr
                    .render::<qrcode::render::svg::Color>()
                    .min_dimensions(640, 640)
                    .build();
                stage.write_all(svg.as_bytes())?;
            } else {
                serde_json::to_writer(stage.as_file_mut(), &receiver.invitation)?;
            }
            stage.flush()?;
            stage
                .into_temp_path()
                .persist_noclobber(ticket)
                .context("publish invitation")?;
            println!(
                "Listening on {} for five minutes. Deliver the private invitation to the sender.",
                receiver.invitation.address
            );
            let result = receiver.receive_from(destination).await;
            if let Err(err) = std::fs::remove_file(ticket) {
                eprintln!("Could not remove the expired invitation: {err}");
            }
            let (bytes, peer) = result?;
            println!("Stored {bytes} bytes from {peer}.");
        }
        [cmd, ticket, source] if cmd == "send" => {
            let mut encoded = Vec::new();
            File::open(ticket)?
                .take((INVITE_LIMIT + 1) as u64)
                .read_to_end(&mut encoded)?;
            let invitation = Invitation::parse(&encoded)?;
            println!(
                "Receiver confirmed {} bytes.",
                send(&invitation, Path::new(source)).await?
            );
        }
        [cmd] if cmd == "--help" || cmd == "-h" => println!("{USAGE}"),
        [cmd] if cmd == "--version" || cmd == "-V" => {
            println!("meldhop {}", env!("CARGO_PKG_VERSION"));
        }
        _ => bail!("{USAGE}"),
    }
    Ok(())
}
