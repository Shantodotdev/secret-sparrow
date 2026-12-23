//! Screen lock and suspend, as reported by logind and the screen saver.
//!
//! Any program of the user can send a screen saver signal, and the worst it causes is a lock.

use std::{future::poll_fn, os::fd::OwnedFd, pin::Pin, time::Duration};
use tokio::{sync::mpsc::Sender, time::Instant};
use zbus::{
    Connection, MatchRule, MessageStream, connection::Builder, export::futures_core::Stream,
    message::Type,
};

const LOGIND: &str = "org.freedesktop.login1";
const SESSION_INTERFACE: &str = "org.freedesktop.login1.Session";
const SCREEN_SAVERS: [&str; 2] = ["org.freedesktop.ScreenSaver", "org.gnome.ScreenSaver"];
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(60);

/// Something after which the keys must be wiped.
#[derive(Debug)]
pub enum SessionEvent {
    /// The screen was locked.
    ScreenLocked,
    /// The machine is about to sleep. It waits while the guard is held.
    Suspending(SleepGuard),
}

/// Holds logind's "delay" sleep inhibitor. Drop it once the keys are wiped, so the machine can
/// sleep. It is empty when logind gave no inhibitor.
#[derive(Debug)]
pub struct SleepGuard(#[allow(dead_code, reason = "closed on drop")] Option<OwnedFd>);

#[zbus::proxy(
    interface = "org.freedesktop.login1.Manager",
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1"
)]
trait Manager {
    fn inhibit(&self, what: &str, who: &str, why: &str, mode: &str) -> zbus::Result<zbus::OwnedFd>;

    #[zbus(signal)]
    fn prepare_for_sleep(&self, start: bool) -> zbus::Result<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.login1.Session",
    default_service = "org.freedesktop.login1"
)]
trait Session {
    #[zbus(property(emits_changed_signal = "false"))]
    fn user(&self) -> zbus::Result<(u32, zbus::OwnedObjectPath)>;
}

/// Where the two buses are. `None` is the usual address.
#[derive(Clone, Default)]
struct Buses {
    system: Option<String>,
    session: Option<String>,
}

/// Sends an event for every screen lock and suspend until the receiver is dropped.
///
/// A missing or restarted bus or logind is retried with growing pauses, and logged once.
pub async fn watch(events: Sender<SessionEvent>) {
    watch_on(Buses::default(), events).await;
}

async fn watch_on(buses: Buses, events: Sender<SessionEvent>) {
    let logind = retry(Source::Logind, buses.system, events.clone());
    let savers = retry(Source::ScreenSavers, buses.session, events);

    tokio::join!(logind, savers);
}

/// Where events come from.
#[derive(Clone, Copy)]
enum Source {
    Logind,
    ScreenSavers,
}

/// Listens to one source, and again each time that fails.
async fn retry(source: Source, address: Option<String>, events: Sender<SessionEvent>) {
    let mut pause = FIRST_RETRY;
    let mut warned = false;
    while !events.is_closed() {
        let start = Instant::now();
        let mut connected = false;
        let listen = async {
            match source {
                Source::Logind => watch_logind(address.as_deref(), &events, &mut connected).await,
                Source::ScreenSavers => {
                    watch_screen_savers(address.as_deref(), &events, &mut connected).await
                }
            }
        };
        let result = tokio::select! {
            result = listen => result,
            () = events.closed() => return,
        };

        if connected {
            warned = false;
            if start.elapsed() > LAST_RETRY {
                pause = FIRST_RETRY;
            }
        }
        if let Err(error) = result
            && !warned
        {
            let name = match source {
                Source::Logind => "logind",
                Source::ScreenSavers => "the screen saver",
            };
            tracing::warn!("cannot watch {name} for screen lock and suspend: {error}");
            warned = true;
        }

        tokio::select! {
            () = tokio::time::sleep(pause) => {}
            () = events.closed() => return,
        }
        pause = (pause * 2).min(LAST_RETRY);
    }
}

async fn next<S: Stream + Unpin>(stream: &mut S) -> Option<S::Item> {
    poll_fn(|context| Pin::new(&mut *stream).poll_next(context)).await
}

fn lost() -> zbus::Error {
    zbus::Error::Failure("the connection was lost".into())
}

async fn signals(
    connection: &Connection,
    sender: Option<&'static str>,
    interface: &'static str,
    member: &'static str,
) -> zbus::Result<MessageStream> {
    let mut rule = MatchRule::builder().msg_type(Type::Signal);
    if let Some(sender) = sender {
        rule = rule.sender(sender);
    }
    let rule = rule.interface(interface).member(member).build()?;

    MessageStream::for_match_rule(rule, connection, None).await
}

async fn take_inhibitor(manager: &ManagerProxy<'_>) -> Option<OwnedFd> {
    let answer = manager
        .inhibit("sleep", "Secret Sparrow", "Lock the vault before the machine sleeps", "delay")
        .await;
    match answer {
        Ok(fd) => Some(fd.into()),
        Err(error) => {
            tracing::warn!("cannot delay sleep, so keys may be wiped only after waking: {error}");
            None
        }
    }
}

async fn watch_logind(
    address: Option<&str>,
    events: &Sender<SessionEvent>,
    connected: &mut bool,
) -> zbus::Result<()> {
    let connection = match address {
        Some(address) => Builder::address(address).build().await?,
        None => Connection::system().await?,
    };
    let manager = ManagerProxy::new(&connection).await?;
    let mut owners = manager.inner().receive_owner_changed().await?;
    let mut sleeps = manager.receive_prepare_for_sleep().await?;
    // All sessions, because a user service belongs to none and outlives each of them.
    let mut locks = signals(&connection, Some(LOGIND), SESSION_INTERFACE, "Lock").await?;
    let bus = zbus::fdo::DBusProxy::new(&connection).await?;
    let logind = bus.get_name_owner(LOGIND.try_into()?).await?;

    let mut inhibitor = take_inhibitor(&manager).await;
    *connected = true;

    loop {
        tokio::select! {
            signal = next(&mut sleeps) => {
                let event = if *signal.ok_or_else(lost)?.args()?.start() {
                    SessionEvent::Suspending(SleepGuard(inhibitor.take()))
                } else {
                    if inhibitor.is_none() {
                        inhibitor = take_inhibitor(&manager).await;
                    }
                    continue;
                };
                if events.send(event).await.is_err() {
                    return Ok(());
                }
            }
            signal = next(&mut locks) => {
                let message = signal.ok_or_else(lost)??;
                let header = message.header();
                // A signal sent straight to us skips the sender in the match rule.
                if header.sender().map(|name| name.as_str()) != Some(logind.as_str()) {
                    continue;
                }
                let Some(path) = header.path() else { continue };
                if ours(&connection, path.as_str()).await
                    && events.send(SessionEvent::ScreenLocked).await.is_err()
                {
                    return Ok(());
                }
            }
            owner = next(&mut owners) => {
                // A restarted logind has forgotten the inhibitor, so start over.
                if owner.ok_or_else(lost)?.as_ref().map(|name| name.as_str())
                    != Some(logind.as_str())
                {
                    return Err(lost());
                }
            }
        }
    }
}

/// Whether the session is this user's. A session that cannot be asked counts, so that doubt locks.
async fn ours(connection: &Connection, path: &str) -> bool {
    let user = async {
        SessionProxy::builder(connection).path(path.to_owned()).build().await?.user().await
    };

    user.await.map_or(true, |(uid, _)| uid == ssp_core::files::own_uid())
}

async fn watch_screen_savers(
    address: Option<&str>,
    events: &Sender<SessionEvent>,
    connected: &mut bool,
) -> zbus::Result<()> {
    let connection = match address {
        Some(address) => Builder::address(address).build().await?,
        None => Connection::session().await?,
    };
    let [freedesktop, gnome] = SCREEN_SAVERS;
    let mut first = signals(&connection, None, freedesktop, "ActiveChanged").await?;
    let mut second = signals(&connection, None, gnome, "ActiveChanged").await?;
    *connected = true;

    loop {
        let signal = tokio::select! {
            signal = next(&mut first) => signal,
            signal = next(&mut second) => signal,
        };
        let message = signal.ok_or_else(lost)??;
        if message.body().deserialize::<bool>().unwrap_or(false)
            && events.send(SessionEvent::ScreenLocked).await.is_err()
        {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Read},
        os::unix::net::UnixStream,
        process::{Child, Command, Stdio},
    };
    use tokio::sync::mpsc;
    use zbus::object_server::SignalEmitter;

    struct Bus {
        process: Child,
        address: String,
    }

    impl Bus {
        fn start() -> Self {
            let mut process = Command::new("dbus-daemon")
                .args(["--session", "--print-address", "--nofork"])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut address = String::new();
            BufReader::new(process.stdout.take().unwrap()).read_line(&mut address).unwrap();

            Self { process, address: address.trim().to_owned() }
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.process.kill();
            let _ = self.process.wait();
        }
    }

    /// Hands out inhibitors and gives the test the other end of each.
    struct FakeManager(mpsc::UnboundedSender<UnixStream>);

    #[zbus::interface(name = "org.freedesktop.login1.Manager")]
    impl FakeManager {
        fn inhibit(&self, what: &str, _who: &str, _why: &str, mode: &str) -> zbus::OwnedFd {
            assert_eq!((what, mode), ("sleep", "delay"));
            let (mine, theirs) = UnixStream::pair().unwrap();
            self.0.send(mine).unwrap();
            OwnedFd::from(theirs).into()
        }

        #[zbus(signal)]
        async fn prepare_for_sleep(emitter: &SignalEmitter<'_>, start: bool) -> zbus::Result<()>;
    }

    struct FakeSession(u32);

    #[zbus::interface(name = "org.freedesktop.login1.Session")]
    impl FakeSession {
        #[zbus(property)]
        fn user(&self) -> (u32, zbus::OwnedObjectPath) {
            (self.0, zbus::OwnedObjectPath::try_from("/user").unwrap())
        }
    }

    const MANAGER_PATH: &str = "/org/freedesktop/login1";
    const MINE: &str = "/org/freedesktop/login1/session/mine";
    const OTHERS: &str = "/org/freedesktop/login1/session/others";

    async fn fake_logind(bus: &Bus) -> (Connection, mpsc::UnboundedReceiver<UnixStream>) {
        let (sender, inhibitors) = mpsc::unbounded_channel();
        let me = ssp_core::files::own_uid();
        let connection = Builder::address(bus.address.as_str())
            .serve_at(MANAGER_PATH, FakeManager(sender))
            .serve_at(MINE, FakeSession(me))
            .serve_at(OTHERS, FakeSession(me + 1))
            .name(LOGIND)
            .build()
            .await
            .unwrap();

        (connection, inhibitors)
    }

    async fn signal<B>(connection: &Connection, path: &str, interface: &str, member: &str, body: &B)
    where
        B: serde::Serialize + zbus::DynamicType,
    {
        connection.emit_signal(None::<&str>, path, interface, member, body).await.unwrap();
    }

    async fn within<T>(future: impl Future<Output = T>) -> T {
        tokio::time::timeout(Duration::from_secs(10), future).await.unwrap()
    }

    /// Whether the watcher has closed its end of an inhibitor.
    fn released(inhibitor: &mut UnixStream) -> bool {
        inhibitor.set_nonblocking(true).unwrap();
        matches!(inhibitor.read(&mut [0]), Ok(0))
    }

    fn start(bus: &Bus) -> mpsc::Receiver<SessionEvent> {
        let (sender, events) = mpsc::channel(8);
        let buses = Buses { system: Some(bus.address.clone()), session: Some(bus.address.clone()) };
        tokio::spawn(watch_on(buses, sender));

        events
    }

    #[tokio::test]
    async fn sleep_waits_for_the_guard_and_is_delayed_again_after_waking() {
        let bus = Bus::start();
        let (logind, mut inhibitors) = fake_logind(&bus).await;
        let mut events = start(&bus);
        let mut first = within(inhibitors.recv()).await.unwrap();
        let sleep = async |start: bool| {
            signal(
                &logind,
                MANAGER_PATH,
                "org.freedesktop.login1.Manager",
                "PrepareForSleep",
                &start,
            )
            .await;
        };

        sleep(true).await;
        let Some(SessionEvent::Suspending(guard)) = within(events.recv()).await else {
            panic!("expected a suspend");
        };
        assert!(!released(&mut first));
        drop(guard);
        assert!(released(&mut first));

        sleep(false).await;
        let mut second = within(inhibitors.recv()).await.unwrap();
        assert!(!released(&mut second));
    }

    #[tokio::test]
    async fn only_this_users_sessions_and_an_active_screen_saver_lock() {
        let bus = Bus::start();
        let (logind, mut inhibitors) = fake_logind(&bus).await;
        let mut events = start(&bus);
        within(inhibitors.recv()).await.unwrap();
        // The screen saver part connects on its own, so give it a moment.
        tokio::time::sleep(Duration::from_millis(300)).await;
        let stranger = Builder::address(bus.address.as_str()).build().await.unwrap();

        signal(&logind, OTHERS, SESSION_INTERFACE, "Lock", &()).await;
        signal(&stranger, MINE, SESSION_INTERFACE, "Lock", &()).await;
        signal(&stranger, "/s", SCREEN_SAVERS[0], "ActiveChanged", &false).await;
        let early = tokio::time::timeout(Duration::from_millis(500), events.recv()).await;
        assert!(early.is_err(), "{early:?}");

        signal(&logind, MINE, SESSION_INTERFACE, "Lock", &()).await;
        assert!(matches!(within(events.recv()).await, Some(SessionEvent::ScreenLocked)));
        for name in SCREEN_SAVERS {
            signal(&stranger, "/s", name, "ActiveChanged", &true).await;
            assert!(matches!(within(events.recv()).await, Some(SessionEvent::ScreenLocked)));
        }
    }

    #[tokio::test]
    async fn a_restarted_logind_gets_a_new_inhibitor() {
        let bus = Bus::start();
        let (logind, mut inhibitors) = fake_logind(&bus).await;
        let _events = start(&bus);
        within(inhibitors.recv()).await.unwrap();

        drop(logind);
        let (_logind, mut inhibitors) = fake_logind(&bus).await;
        within(inhibitors.recv()).await.unwrap();
    }
}
