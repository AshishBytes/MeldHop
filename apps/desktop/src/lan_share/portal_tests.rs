use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

fn no_input(_: meldhop_protocol::Action) -> Result<()> {
    Ok(())
}

fn start(
    rt: &Runtime,
    folder: &std::path::Path,
    dispatch: fn(meldhop_protocol::Action) -> Result<()>,
) -> LanShareSession {
    LanShareSession::start_internal(
        rt,
        Ipv4Addr::LOCALHOST,
        vec![],
        None,
        ApprovalMode::ManualApprove,
        false,
        Some(Duration::from_secs(180)),
        ShareOptions {
            folder: Some(folder.to_path_buf()),
            offer_media: true,
            allow_upload: true,
            receive_dir: Some(folder.parent().unwrap().join("inbox")),
            dispatch: Some(dispatch),
            ..Default::default()
        },
    )
    .unwrap()
}

struct Client {
    addr: SocketAddr,
    base: String,
    cookie: String,
    id: String,
}
impl Client {
    async fn new(share: &LanShareSession) -> Self {
        let (addr, base) = addr_from_url(&share.cfg.url);
        let response = raw_http(
            addr,
            &format!("POST {base}/request HTTP/1.1\r\nHost: {addr}\r\nContent-Length: 0\r\n\r\n"),
        )
        .await;
        let id = response
            .split("/wait?req=")
            .nth(1)
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .to_owned();
        let cookie = response
            .split("Set-Cookie: ")
            .nth(1)
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        Self {
            addr,
            base,
            cookie,
            id,
        }
    }
    async fn get(&self, route: &str, extra: &str) -> String {
        raw_http(
            self.addr,
            &format!(
                "GET {}/{route}?req={}{} HTTP/1.1\r\nHost: {}\r\nCookie: {}\r\n\r\n",
                self.base, self.id, extra, self.addr, self.cookie
            ),
        )
        .await
    }
    async fn post(&self, cmd: &str, origin: &str) -> String {
        raw_http(self.addr,&format!("POST {}/media?req={} HTTP/1.1\r\nHost: {}\r\nCookie: {}\r\nContent-Length: {}\r\nOrigin: {origin}\r\nX-MeldHop-Remote: media\r\n\r\n{cmd}",self.base,self.id,self.addr,self.cookie,cmd.len())).await
    }
    async fn media(&self, cmd: &str) -> String {
        self.post(cmd, &format!("http://{}", self.addr)).await
    }
}

#[test]
fn shared_folder_is_ephemeral_read_only_and_bound_to_one_browser() {
    let rt = Runtime::new().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("test");
    std::fs::create_dir_all(folder.join("nested")).unwrap();
    std::fs::write(folder.join("nested").join("folder.txt"), "local test").unwrap();
    std::fs::write(tmp.path().join("private.txt"), "outside").unwrap();
    for (mode, once) in [
        (ApprovalMode::AllowEveryone, false),
        (ApprovalMode::ManualApprove, true),
    ] {
        assert!(
            LanShareSession::start_internal(
                &rt,
                Ipv4Addr::LOCALHOST,
                vec![],
                None,
                mode,
                once,
                None,
                ShareOptions {
                    folder: Some(folder.clone()),
                    ..Default::default()
                }
            )
            .is_err()
        );
    }
    let session = start(&rt, &folder, no_input);
    session.set_approval_mode(ApprovalMode::AllowEveryone);
    assert_eq!(
        session.snapshot().approval_mode,
        ApprovalMode::ManualApprove
    );
    rt.block_on(async {
        let mut browser = Client::new(&session).await;
        assert!(browser.get("folder", "").await.starts_with("HTTP/1.1 403"));
        session.set_decision(&browser.id, RequestDecision::Approved);
        let other = Client::new(&session).await;
        let cookie = std::mem::replace(&mut browser.cookie, other.cookie);
        assert!(browser.get("folder", "").await.starts_with("HTTP/1.1 403"));
        assert!(browser.get("wait", "").await.starts_with("HTTP/1.1 403"));
        browser.cookie = cookie;
        let first = |response: String| {
            let body = response.split_once("\r\n\r\n").unwrap().1;
            assert!(!body.contains("outside") && !body.contains("private.txt"));
            serde_json::from_str::<Vec<meldhop_protocol::RemoteEntry>>(body)
                .unwrap()
                .remove(0)
        };
        let child = first(browser.get("folder", "").await);
        assert_eq!(child.name, "nested");
        let file = first(browser.get("folder", &format!("&node={}", child.id)).await);
        assert_eq!(file.name, "folder.txt");
        let node = format!("&node={}", file.id);
        assert!(
            browser
                .get("item", &node)
                .await
                .ends_with("\r\n\r\nlocal test")
        );
        for route in ["item", "folder"] {
            assert!(
                browser
                    .get(route, "&node=../private.txt")
                    .await
                    .starts_with("HTTP/1.1 404")
            );
        }
        std::fs::rename(folder.join("nested"), folder.join("moved")).unwrap();
        assert!(browser.get("item", &node).await.starts_with("HTTP/1.1 404"));
        session.set_decision(&browser.id, RequestDecision::Denied);
        assert!(browser.get("folder", "").await.starts_with("HTTP/1.1 403"));
    });
}

#[test]
fn remote_requires_second_approval_and_expires_without_heartbeat() {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let rt = Runtime::new().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let share = start(&rt, folder.path(), |action| {
        assert!(matches!(action, meldhop_protocol::Action::PlayPause));
        COUNT.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    rt.block_on(async {
        let a = Client::new(&share).await;
        let b = Client::new(&share).await;
        assert!(a.media("request").await.starts_with("HTTP/1.1 403"));
        for c in [&a, &b] {
            share.set_decision(&c.id, RequestDecision::Approved);
        }
        assert!(
            a.post("request", "https://example.org")
                .await
                .starts_with("HTTP/1.1 403")
        );
        assert!(a.media("request").await.ends_with("pending"));
        assert!(a.media("play").await.starts_with("HTTP/1.1 403"));
        assert!(b.media("request").await.ends_with("busy"));
        share.decide_media(&a.id, false);
        assert!(a.media("status").await.ends_with("denied"));
        assert!(a.media("request").await.ends_with("pending"));
        share.decide_media(&a.id, true);
        assert!(a.media("status").await.ends_with("active"));
        assert!(b.media("play").await.ends_with("denied"));
        assert!(a.media("launch").await.ends_with("invalid"));
        assert!(a.media("play").await.ends_with("sent"));
        share.state.lock().unwrap().media.as_mut().unwrap().seen -= Duration::from_secs(16);
        assert!(a.media("play").await.ends_with("denied"));
        assert!(a.media("request").await.ends_with("pending"));
        share.decide_media(&a.id, true);
        share.set_decision(&a.id, RequestDecision::Denied);
        assert!(a.media("play").await.starts_with("HTTP/1.1 403"));
        assert_eq!(COUNT.load(Ordering::SeqCst), 1);
    });
}

#[test]
fn revocation_discards_an_incomplete_browser_upload() {
    let rt = Runtime::new().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("public");
    let inbox = tmp.path().join("inbox");
    std::fs::create_dir(&folder).unwrap();
    let share = start(&rt, &folder, no_input);
    rt.block_on(async{
        let a=Client::new(&share).await;
        share.set_decision(&a.id,RequestDecision::Approved);
        let mut stream=TcpStream::connect(a.addr).await.unwrap();
        let request=format!("POST {}/upload?req={}&name=part.bin HTTP/1.1\r\nHost: {}\r\nCookie: {}\r\nContent-Length: 8\r\n\r\n1234",a.base,a.id,a.addr,a.cookie);
        stream.write_all(request.as_bytes()).await.unwrap();
        timeout(Duration::from_secs(4),async{
            while !std::fs::read_dir(&inbox).is_ok_and(|mut d|d.next().is_some()) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await.unwrap();
        share.set_decision(&a.id,RequestDecision::Denied);
        stream.write_all(b"5678").await.unwrap();
        let mut response=Vec::new();
        timeout(Duration::from_secs(4),stream.read_to_end(&mut response)).await.unwrap().unwrap();
        assert!(!response.starts_with(b"HTTP/1.1 200"));
        assert_eq!(std::fs::read_dir(&inbox).unwrap().count(),0);
        assert!(share.drain_received().is_empty());
    });
}

// Run explicitly with the optional browser toolchain. The server and file I/O
// are real. Only PC approval clicks and Windows media input are substituted.
#[test]
#[ignore = "requires Python Playwright and Chromium"]
fn live_phone_portal() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    static PRESSES: AtomicU32 = AtomicU32::new(0);
    let rt = Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Project files");
    std::fs::create_dir_all(root.join("Notes")).unwrap();
    std::fs::write(root.join("Notes").join("Report.txt"), "First draft").unwrap();
    std::fs::write(root.join("Samples.bin"), vec![63u8; 900001]).unwrap();
    let share = start(&rt, &root, |action| {
        assert!(matches!(action, meldhop_protocol::Action::PlayPause));
        PRESSES.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut child = Command::new("python")
        .args(["-B", "scripts/automation/pc_portal_test.py"])
        .current_dir(repo)
        .arg(dir.path())
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{}", share.cfg.url).unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > Duration::from_secs(130) {
            let _ = child.kill();
            panic!("portal test timed out");
        }
        for r in share.snapshot().requests {
            if r.decision == RequestDecision::Pending {
                share.set_decision(&r.id, RequestDecision::Approved);
            }
            if r.media == Some(RequestDecision::Pending) {
                share.decide_media(&r.id, true);
            }
            if dir.path().join("revoke").exists() && r.decision == RequestDecision::Approved {
                share.set_decision(&r.id, RequestDecision::Denied);
                std::fs::write(dir.path().join("revoked"), b"").unwrap();
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    };
    assert!(status.success());
    assert_eq!(PRESSES.load(Ordering::SeqCst), 1);
    let received = share.drain_received();
    assert_eq!(received.len(), 2);
    assert_eq!(
        std::fs::read(received[0].path.as_ref().unwrap()).unwrap(),
        b"to PC"
    );
    assert_eq!(received[1].title, "https://example.org/test");
}
