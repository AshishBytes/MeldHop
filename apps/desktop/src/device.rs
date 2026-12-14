//! One request, one local approval. No arbitrary keys, shell strings or persistent grants.
use crate::{net::{Events,AppEvent},storage};
use anyhow::{Result,ensure,Context};
use nexrelay_protocol::{Action,Peer,Share,Features};
use nexrelay_transfer::trusted::{self, Identity};
use std::net::Ipv4Addr;

pub fn dispatch(action:Action)->Result<()>{
    let key=match action {
        Action::PlayPause => 0xb3,
        Action::Next => 0xb0,
        Action::Previous => 0xb1,
        Action::VolumeUp => 0xaf,
        Action::VolumeDown => 0xae,
        Action::Mute => 0xad,
        _=>anyhow::bail!("unsupported action")
    };
    #[link(name="user32")]
    unsafe extern "system" {fn keybd_event(key:u8,scan:u8,flags:u32,extra:usize);}
    // Only the six media virtual keys above are allowed. Release in the same call.
    unsafe{ keybd_event(key,0,1,0);keybd_event(key,0,3,0); }
    Ok(())
}

pub fn request(runtime:&tokio::runtime::Runtime,peer:Peer,hint:Option<Ipv4Addr>,action:Action,events:Events){
    runtime.spawn(async move{
        let result:Result<String>=async{
            let id:Identity=storage::read_credential("identity")?.context("missing identity")?;
            let caps:Features=trusted::query(&id,&peer,hint,&Share::Capabilities).await?;
            ensure!(if action==Action::Status{caps.phone_status}else{caps.media},"Enable this feature on the phone first.");
            let response:serde_json::Value=trusted::query(&id,&peer,hint,&Share::DeviceAction{action}).await?;
            Ok(response["message"].as_str().context("invalid phone response")?.chars().take(180).collect())
        }.await;
        events.send(AppEvent::DeviceResponse(result.unwrap_or_else(|e|e.to_string())));
    });
}
