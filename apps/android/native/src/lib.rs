use std::{
    collections::HashMap,
    net::{Ipv4Addr, SocketAddrV4},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use anyhow::{Context, Result, ensure};
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JObject, JString, JValue},
    sys::{jlong, jstring},
};
use nexrelay_protocol::{
    FolderListing, Invitation, Peer, RemoteRoot, SHARE_PORT, Share, sanitize_local_filename,
};
use nexrelay_transfer::{
    ProgressCallback,
    trusted::{self, Identity, IncomingShare},
};
use tokio::sync::oneshot;

static CANCELS: OnceLock<Mutex<HashMap<u64, Arc<AtomicBool>>>> = OnceLock::new();
static LISTENERS: OnceLock<Mutex<HashMap<u64, oneshot::Sender<()>>>> = OnceLock::new();
static NEXT_LISTENER: AtomicU64 = AtomicU64::new(1);

fn cancels() -> &'static Mutex<HashMap<u64, Arc<AtomicBool>>> {
    CANCELS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn listeners() -> &'static Mutex<HashMap<u64, oneshot::Sender<()>>> {
    LISTENERS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn throw_io(env: &mut JNIEnv, error: impl std::fmt::Display) {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    let _ = env.throw_new("java/io/IOException", error.to_string());
}

fn read_jstring(env: &mut JNIEnv, s: &JString) -> Result<String> {
    Ok(env.get_string(s)?.into())
}

fn call_void(jvm: &JavaVM, target: &GlobalRef, method: &str, sig: &str, args: &[JValue]) {
    if let Ok(mut env) = jvm.attach_current_thread() {
        let res = env.call_method(target.as_obj(), method, sig, args);
        if res.is_err() && env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_nexrelay_sender_RelayBridge_safeClip(mut env:JNIEnv,_obj:JObject,value:JString)->jni::sys::jboolean{
    read_jstring(&mut env,&value).is_ok_and(|text|Share::Clipboard{text}.validate().is_ok()).into()
}

fn call_void_str(jvm: &JavaVM, target: &GlobalRef, method: &str, arg: &str) {
    if let Ok(mut env) = jvm.attach_current_thread()
        && let Ok(s) = env.new_string(arg)
    {
        let res = env.call_method(
            target.as_obj(),
            method,
            "(Ljava/lang/String;)V",
            &[JValue::Object(&s)],
        );
        if res.is_err() && env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
    }
}

fn call_str_returning_str(
    jvm: &JavaVM,
    target: &GlobalRef,
    method: &str,
    sig: &str,
    args: &[&str],
) -> Result<String> {
    let mut env = jvm.attach_current_thread()?;
    let mut jstrings = Vec::with_capacity(args.len());
    for a in args {
        jstrings.push(env.new_string(a)?);
    }
    let jvals: Vec<JValue> = jstrings.iter().map(|s| JValue::Object(s)).collect();
    let val = env.call_method(target.as_obj(), method, sig, &jvals);
    let val = match val {
        Ok(v) => v,
        Err(err) => {
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }
            return Err(anyhow::anyhow!("Java callback {method} failed: {err}"));
        }
    };
    let obj = val.l()?;
    ensure!(!obj.is_null(), "Java callback {method} returned null");
    let jstr = JString::from(obj);
    let out: String = env.get_string(&jstr)?.into();
    Ok(out)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_nexrelay_sender_SenderActivity_sendFile(
    mut env: JNIEnv,
    _activity: JObject,
    ticket: JString,
    source: JString,
) -> jlong {
    let result = (|| -> Result<u64> {
        let ticket = read_jstring(&mut env, &ticket)?;
        let source = read_jstring(&mut env, &source)?;
        let invitation = Invitation::parse(ticket.as_bytes())?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(nexrelay_transfer::send(&invitation, Path::new(&source)))
    })();
    match result {
        Ok(size) => size as jlong,
        Err(error) => {
            throw_io(&mut env, error);
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_nexrelay_sender_SenderActivity_trustedCall(
    mut env: JNIEnv,
    _activity: JObject,
    operation: JString,
    identity: JString,
    peer: JString,
    payload: JString,
    source: JString,
) -> jstring {
    let result = (|| -> Result<String> {
        let operation = read_jstring(&mut env, &operation)?;
        let payload = read_jstring(&mut env, &payload)?;
        if operation == "identity" {
            return Ok(serde_json::to_string(&Identity::create(payload)?)?);
        }
        let identity: Identity = serde_json::from_str(&read_jstring(&mut env, &identity)?)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        if operation == "pair" {
            let invitation = Invitation::parse(payload.as_bytes())?;
            let peer = runtime.block_on(trusted::pair(&invitation, &identity))?;
            return Ok(serde_json::to_string(&peer)?);
        }
        ensure!(operation == "share", "unknown operation");
        let peer: Peer = serde_json::from_str(&read_jstring(&mut env, &peer)?)?;
        let item: Share = serde_json::from_str(&payload)?;
        let source = read_jstring(&mut env, &source)?;
        let path = (!source.is_empty()).then(|| Path::new(&source));
        runtime.block_on(trusted::share(&identity, &peer, &item, path))?;
        Ok(String::new())
    })();
    match result.and_then(|value| Ok(env.new_string(value)?.into_raw())) {
        Ok(value) => value,
        Err(error) => {
            throw_io(&mut env, format!("{error:#}"));
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_nexrelay_sender_RelayBridge_createIdentity(
    mut env: JNIEnv,
    _obj: JObject,
    name: JString,
) -> jstring {
    let result = (|| -> Result<String> {
        let name = read_jstring(&mut env, &name)?;
        Ok(serde_json::to_string(&Identity::create(name)?)?)
    })();
    match result.and_then(|v| Ok(env.new_string(v)?.into_raw())) {
        Ok(v) => v,
        Err(e) => {
            throw_io(&mut env, format!("{e:#}"));
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_nexrelay_sender_RelayBridge_peerFingerprint(
    mut env: JNIEnv,
    _obj: JObject,
    peer_json: JString,
) -> jstring {
    let result = (|| -> Result<String> {
        let peer: Peer = serde_json::from_str(&read_jstring(&mut env, &peer_json)?)?;
        Ok(trusted::peer_fingerprint(&peer))
    })();
    match result.and_then(|v| Ok(env.new_string(v)?.into_raw())) {
        Ok(v) => v,
        Err(e) => {
            throw_io(&mut env, format!("{e:#}"));
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_nexrelay_sender_RelayBridge_pair(
    mut env: JNIEnv,
    _obj: JObject,
    identity_json: JString,
    invitation_json: JString,
) -> jstring {
    let result = (|| -> Result<String> {
        let identity: Identity = serde_json::from_str(&read_jstring(&mut env, &identity_json)?)?;
        let invitation_raw = read_jstring(&mut env, &invitation_json)?;
        let invitation = Invitation::parse(invitation_raw.as_bytes())?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let peer = runtime.block_on(trusted::pair(&invitation, &identity))?;
        Ok(serde_json::to_string(&peer)?)
    })();
    match result.and_then(|v| Ok(env.new_string(v)?.into_raw())) {
        Ok(v) => v,
        Err(e) => {
            throw_io(&mut env, format!("{e:#}"));
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_nexrelay_sender_RelayBridge_probePeer(
    mut env: JNIEnv,
    _obj: JObject,
    identity_json: JString,
    peer_json: JString,
    hint_ip: JString,
) -> jstring {
    let result = (|| -> Result<String> {
        let identity: Identity = serde_json::from_str(&read_jstring(&mut env, &identity_json)?)?;
        let peer: Peer = serde_json::from_str(&read_jstring(&mut env, &peer_json)?)?;
        let hint = read_jstring(&mut env, &hint_ip)?;
        let hint_ip: Option<Ipv4Addr> = (!hint.trim().is_empty())
            .then(|| hint.trim().parse())
            .transpose()
            .context("invalid hint IPv4")?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (addr, rtt_ms) = runtime.block_on(trusted::probe_peer(&identity, &peer, hint_ip))?;
        let hint_resolved = match addr.ip() {
            std::net::IpAddr::V4(v4) => Some(v4),
            _ => hint_ip,
        };
        let features = runtime
            .block_on(trusted::query::<nexrelay_protocol::Features>(
                &identity,
                &peer,
                hint_resolved,
                &Share::Capabilities,
            ))
            .unwrap_or_default();
        Ok(serde_json::json!({
            "ip": addr.ip().to_string(),
            "rttMs": rtt_ms,
            "features": features
        })
        .to_string())
    })();
    match result.and_then(|v| Ok(env.new_string(v)?.into_raw())) {
        Ok(v) => v,
        Err(e) => {
            throw_io(&mut env, format!("{e:#}"));
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_nexrelay_sender_RelayBridge_sendShare(
    mut env: JNIEnv,
    _obj: JObject,
    transfer_id: jlong,
    identity_json: JString,
    peer_json: JString,
    item_json: JString,
    source_path: JString,
    hint_ip: JString,
    callback: JObject,
) -> jstring {
    let result = {
        let tid = transfer_id as u64;
        let cancel_flag = Arc::new(AtomicBool::new(false));
        cancels().lock().unwrap().insert(tid, cancel_flag.clone());

        let outcome = (|| -> Result<String> {
            let identity: Identity =
                serde_json::from_str(&read_jstring(&mut env, &identity_json)?)?;
            let peer: Peer = serde_json::from_str(&read_jstring(&mut env, &peer_json)?)?;
            let item: Share = serde_json::from_str(&read_jstring(&mut env, &item_json)?)?;
            let source = read_jstring(&mut env, &source_path)?;
            let hint = read_jstring(&mut env, &hint_ip)?;
            let hint_ip: Option<Ipv4Addr> = (!hint.trim().is_empty())
                .then(|| hint.trim().parse())
                .transpose()
                .context("invalid hint IPv4")?;

            let progress: Option<ProgressCallback> = if !callback.is_null() {
                let jvm = env.get_java_vm()?;
                let cb_ref = env.new_global_ref(&callback)?;
                Some(Arc::new(move |sent: u64, total: u64| {
                    call_void(
                        &jvm,
                        &cb_ref,
                        "onProgress",
                        "(JJ)V",
                        &[JValue::Long(sent as jlong), JValue::Long(total as jlong)],
                    );
                }))
            } else {
                None
            };

            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let path = (!source.is_empty()).then(|| Path::new(&source));
            let addr = if let Share::File { name }=&item {
                runtime.block_on(trusted::send_recoverable(&identity,&peer,path.context("missing source")?,name,Path::new(&format!("{source}.ticket")),hint_ip,Some(&cancel_flag),progress))?
            }else{runtime.block_on(trusted::share_with_options(
                &identity,
                &peer,
                &item,
                path,
                hint_ip,
                Some(&cancel_flag),
                progress,
            ))?};
            Ok(addr.ip().to_string())
        })();

        cancels().lock().unwrap().remove(&tid);
        outcome
    };
    match result.and_then(|v| Ok(env.new_string(v)?.into_raw())) {
        Ok(v) => v,
        Err(e) => {
            throw_io(&mut env, format!("{e:#}"));
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_nexrelay_sender_RelayBridge_cancelTransfer(
    _env: JNIEnv,
    _obj: JObject,
    transfer_id: jlong,
) {
    if let Some(flag) = cancels().lock().unwrap().get(&(transfer_id as u64)) {
        flag.store(true, Ordering::Relaxed);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_nexrelay_sender_RelayBridge_startListener(
    mut env: JNIEnv,
    _obj: JObject,
    identity_json: JString,
    peer_json: JString,
    handler: JObject,
) -> jlong {
    let result = (|| -> Result<u64> {
        let identity: Identity = serde_json::from_str(&read_jstring(&mut env, &identity_json)?)?;
        let peer: Peer = serde_json::from_str(&read_jstring(&mut env, &peer_json)?)?;
        ensure!(!handler.is_null(), "missing listener handler");
        let jvm = Arc::new(env.get_java_vm()?);
        let handler_ref = Arc::new(env.new_global_ref(&handler)?);
        let id = NEXT_LISTENER.fetch_add(1, Ordering::Relaxed);
        let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
        listeners().lock().unwrap().insert(id, stop_tx);

        std::thread::Builder::new()
            .name(format!("nexrelay-listener-{id}"))
            .spawn(move || {
                let jvm_run = jvm.clone();
                let handler_run = handler_ref.clone();
                let run = move || -> Result<()> {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()?;
                    runtime.block_on(async move {
                        let addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, SHARE_PORT);
                        let listener = trusted::trusted_listener(&identity, &peer, addr)?;
                        let _adv = trusted::advertise(&identity.peer, SHARE_PORT).ok();
                        call_void(&jvm_run, &handler_run, "onListening", "()V", &[]);
                        loop {
                            tokio::select! {
                                _ = &mut stop_rx => {
                                    listener.close(0u32.into(), b"stop");
                                    break;
                                }
                                incoming = listener.accept() => {
                                    let Some(conn) = incoming else { break; };
                                    if let Ok(share) = IncomingShare::accept(conn, &peer).await {
                                        let remote_ip = share.remote_address().ip().to_string();
                                        call_void_str(&jvm_run, &handler_run, "onPeerSeen", &remote_ip);
                                        let jvm_c = jvm_run.clone();
                                        let handler_c = handler_run.clone();
                                        tokio::spawn(async move {
                                            if let Err(err) = handle_incoming(share, &jvm_c, &handler_c, &remote_ip).await {
                                                call_void_str(
                                                    &jvm_c,
                                                    &handler_c,
                                                    "onListenerError",
                                                    &format!("{err:#}"),
                                                );
                                            }
                                        });
                                    }
                                }
                            }
                        }
                        Ok::<_, anyhow::Error>(())
                    })
                };
                if let Err(err) = run() {
                    call_void_str(
                        &jvm,
                        &handler_ref,
                        "onListenerError",
                        &format!("{err:#}"),
                    );
                }
                listeners().lock().unwrap().remove(&id);
            })?;
        Ok(id)
    })();
    match result {
        Ok(id) => id as jlong,
        Err(e) => {
            throw_io(&mut env, format!("{e:#}"));
            0
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_nexrelay_sender_RelayBridge_stopListener(
    _env: JNIEnv,
    _obj: JObject,
    handle: jlong,
) {
    if let Some(tx) = listeners().lock().unwrap().remove(&(handle as u64)) {
        let _ = tx.send(());
    }
}

async fn handle_incoming(
    share: IncomingShare,
    jvm: &Arc<JavaVM>,
    handler: &Arc<GlobalRef>,
    remote_ip: &str,
) -> Result<()> {
    match &share.item {
        Share::Capabilities=>{
            let reply = share.receive(None).await?;
            let jvm_c = jvm.clone();
            let handler_c = handler.clone();
            let features = tokio::task::spawn_blocking(move || {
                call_str_returning_str(&jvm_c, &handler_c, "capabilitiesJson", "()Ljava/lang/String;", &[])
            })
            .await?
            .ok()
            .and_then(|raw| serde_json::from_str::<nexrelay_protocol::Features>(&raw).ok())
            .unwrap_or_else(|| nexrelay_protocol::Features {
                resume_v1: true,
                browse: true,
                phone_status: true,
                media: true,
                ..Default::default()
            });
            reply.send_json(&features).await
        }
        Share::DeviceAction{action}=>{
            let action=format!("{action:?}");
            let reply=share.receive(None).await?;
            if action!="Status" {
                let jvm=jvm.clone();let handler=handler.clone();let cmd=action.clone();
                let decision=tokio::task::spawn_blocking(move||call_str_returning_str(&jvm,&handler,"approveAction","(Ljava/lang/String;)Ljava/lang/String;",&[&cmd])).await??;
                if decision!="yes" || !reply.connected(){return reply.send_json(&serde_json::json!({"message":"Denied or expired"})).await;}
            }
            let message=call_str_returning_str(jvm,handler,"deviceAction","(Ljava/lang/String;)Ljava/lang/String;",&[&action])?;
            reply.send_json(&serde_json::json!({"message":message})).await
        }
        Share::Stream{manifest}=>{
            let manifest=manifest.clone();
            let dir=call_str_returning_str(jvm,handler,"transferRoot","()Ljava/lang/String;",&[])?;
            let published=share.receive_recoverable(Path::new(&dir),None).await?;
            record_file(jvm,handler,&manifest.name,&published.path.to_string_lossy(),manifest.size as jlong,remote_ip)?;
            published.reply.confirm().await
        }
        Share::Probe => share.receive(None).await?.confirm().await,
        Share::Text { text } => {
            let text = text.clone();
            let reply = share.receive(None).await?;
            if let Ok(mut env) = jvm.attach_current_thread()
                && let (Ok(jt), Ok(jip)) = (env.new_string(&text), env.new_string(remote_ip))
            {
                let res = env.call_method(
                    handler.as_obj(),
                    "onIncomingText",
                    "(Ljava/lang/String;Ljava/lang/String;)V",
                    &[JValue::Object(&jt), JValue::Object(&jip)],
                );
                if res.is_err() { let _=env.exception_clear(); anyhow::bail!("storage callback failed"); }
            } else {anyhow::bail!("failed to call inbox");}
            reply.confirm().await
        }
        Share::Clipboard { text } => {
            let text = text.clone();
            let reply = share.receive(None).await?;
            if let Ok(mut env) = jvm.attach_current_thread()
                && let (Ok(jt), Ok(jip)) = (env.new_string(&text), env.new_string(remote_ip))
            {
                let res = env.call_method(
                    handler.as_obj(),
                    "onIncomingClipboard",
                    "(Ljava/lang/String;Ljava/lang/String;)V",
                    &[JValue::Object(&jt), JValue::Object(&jip)],
                );
                if res.is_err() { let _=env.exception_clear(); anyhow::bail!("storage callback failed"); }
            } else {anyhow::bail!("failed to call inbox");}
            reply.confirm().await
        }
        Share::DownloadHandoff { .. } => {
            let handoff_json = serde_json::to_string(&share.item)?;
            let reply = share.receive(None).await?;
            if let Ok(mut env) = jvm.attach_current_thread()
                && let (Ok(jh), Ok(jip)) =
                    (env.new_string(&handoff_json), env.new_string(remote_ip))
            {
                let res = env.call_method(
                    handler.as_obj(),
                    "onIncomingDownload",
                    "(Ljava/lang/String;Ljava/lang/String;)V",
                    &[JValue::Object(&jh), JValue::Object(&jip)],
                );
                if res.is_err() { let _=env.exception_clear(); anyhow::bail!("storage callback failed"); }
            } else {anyhow::bail!("failed to call inbox");}
            reply.confirm().await
        }
        Share::File { name } => {
            let safe_name = sanitize_local_filename(name);
            let display_name = name.clone();
            let jvm_c = jvm.clone();
            let handler_c = handler.clone();
            let dest_str = tokio::task::spawn_blocking(move || {
                call_str_returning_str(
                    &jvm_c,
                    &handler_c,
                    "prepareFileDestination",
                    "(Ljava/lang/String;)Ljava/lang/String;",
                    &[&safe_name],
                )
            })
            .await??;
            let dest = PathBuf::from(&dest_str);
            let reply = share.receive(Some(&dest)).await?;
            let size = std::fs::metadata(&dest)?.len() as jlong;
            record_file(jvm,handler,&display_name,&dest_str,size,remote_ip)?;
            reply.confirm().await
        }
        Share::ListRoots => {
            let reply = share.receive(None).await?;
            let jvm_c = jvm.clone();
            let handler_c = handler.clone();
            let json = tokio::task::spawn_blocking(move || {
                call_str_returning_str(
                    &jvm_c,
                    &handler_c,
                    "listRootsJson",
                    "()Ljava/lang/String;",
                    &[],
                )
            })
            .await??;
            let roots: Vec<RemoteRoot> = serde_json::from_str(&json)?;
            reply.send_json(&roots).await
        }
        Share::ListFolder { root_id, folder_id } => {
            let root_id = root_id.clone();
            let folder_id = folder_id.clone().unwrap_or_default();
            let reply = share.receive(None).await?;
            let jvm_c = jvm.clone();
            let handler_c = handler.clone();
            let json = tokio::task::spawn_blocking(move || {
                call_str_returning_str(
                    &jvm_c,
                    &handler_c,
                    "listFolderJson",
                    "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                    &[&root_id, &folder_id],
                )
            })
            .await??;
            let listing: FolderListing = serde_json::from_str(&json)?;
            reply.send_json(&listing).await
        }
        Share::PullFile { root_id, file_id } => {
            let root_id = root_id.clone();
            let file_id = file_id.clone();
            let reply = share.receive(None).await?;
            let jvm_c = jvm.clone();
            let handler_c = handler.clone();
            let staged_path = tokio::task::spawn_blocking(move || {
                call_str_returning_str(
                    &jvm_c,
                    &handler_c,
                    "stagePullFile",
                    "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                    &[&root_id, &file_id],
                )
            })
            .await??;
            let send_result = reply
                .send_file_stream(Path::new(&staged_path), None, None)
                .await;
            let _ = std::fs::remove_file(&staged_path);
            send_result.map(|_| ())
        }
    }
}

fn record_file(jvm:&JavaVM,handler:&GlobalRef,name:&str,dest:&str,size:jlong,ip:&str)->Result<()> {
    let mut env=jvm.attach_current_thread()?;
    let name=env.new_string(name)?;
    let dest=env.new_string(dest)?;
    let ip=env.new_string(ip)?;
    let res=env.call_method(handler.as_obj(),"onIncomingFile","(Ljava/lang/String;Ljava/lang/String;JLjava/lang/String;)V",&[JValue::Object(&name),JValue::Object(&dest),JValue::Long(size),JValue::Object(&ip)]);
    if res.is_err(){let _=env.exception_clear();anyhow::bail!("file inbox commit failed");}
    Ok(())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_nexrelay_sender_RelayBridge_request(
    mut env:JNIEnv,_obj:JObject,identity_json:JString,peer_json:JString,hint:JString,request:JString,dest:JString
)->jstring {
    let result=(||->Result<String>{
        let identity:Identity=serde_json::from_str(&read_jstring(&mut env,&identity_json)?)?;
        let peer:Peer=serde_json::from_str(&read_jstring(&mut env,&peer_json)?)?;
        let hint=read_jstring(&mut env,&hint)?.parse().ok();
        let item:Share=serde_json::from_str(&read_jstring(&mut env,&request)?)?;
        let dest=read_jstring(&mut env,&dest)?;
        let rt=tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        rt.block_on(async{
            let caps:nexrelay_protocol::Features=trusted::query(&identity,&peer,hint,&Share::Capabilities).await?;
            match &item {
                Share::DeviceAction{..} if caps.media=>Ok(trusted::query::<serde_json::Value>(&identity,&peer,hint,&item).await?.to_string()),
                Share::ListRoots if caps.browse=>Ok(serde_json::json!({"roots":trusted::list_roots(&identity,&peer,hint).await?.0}).to_string()),
                Share::ListFolder{root_id,folder_id} if caps.browse=>Ok(serde_json::to_string(&trusted::list_folder(&identity,&peer,root_id,folder_id.as_deref(),hint).await?.0)?),
                Share::PullFile{root_id,file_id} if caps.browse && !dest.is_empty()=>{
                    let (bytes,_)=trusted::pull_file(&identity,&peer,root_id,file_id,Path::new(&dest),hint,None,None).await?;
                    Ok(serde_json::json!({"size":bytes}).to_string())
                }
                _=>anyhow::bail!("PC does not support this feature")
            }
        })
    })();
    match result.and_then(|v|Ok(env.new_string(v)?.into_raw())){
        Ok(s)=>s,Err(e)=>{throw_io(&mut env,e.to_string());std::ptr::null_mut()}
    }
}
