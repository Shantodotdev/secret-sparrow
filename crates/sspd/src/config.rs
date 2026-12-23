//! What the agent is started with. Tests inject their own parts here, never through the
//! environment.

use crate::{
    caller::{self, CallerFacts, CliCheck},
    clock,
    keystore::{self, KeyStore},
    security_key::{Authenticator, UsbAuthenticator},
};
use ssp_core::crypto::KdfParams;
use std::{
    env,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicI64, Ordering},
    },
    time::Duration,
};

/// Reads the facts about the process with this id.
pub type Identify = Arc<dyn Fn(i32) -> CallerFacts + Send + Sync>;
/// Decides whether a caller is the `ssp` command.
pub type CheckCli = Arc<dyn Fn(&CallerFacts) -> CliCheck + Send + Sync>;

/// Everything the agent needs from outside.
pub struct Config {
    /// The socket to listen on. Its folder is made private.
    pub socket: PathBuf,
    /// The folder with the vault.
    pub data: PathBuf,
    /// The key derivation cost for a new password. None measures this machine.
    pub kdf: Option<KdfParams>,
    /// Keeps the device secret key.
    pub keys: Box<dyn KeyStore>,
    /// The security key.
    pub security_key: Arc<dyn Authenticator>,
    /// See [`caller::identify`].
    pub identify: Identify,
    /// See [`caller::check_cli`].
    pub check_cli: CheckCli,
    /// The clock of every deadline.
    pub clock: Clock,
    /// Time limits.
    pub timing: Timing,
}

impl Config {
    /// The configuration of a real agent.
    ///
    /// Fails when `XDG_RUNTIME_DIR`, or both `XDG_DATA_HOME` and `HOME`, are not absolute paths.
    pub fn from_system() -> Result<Self, String> {
        let socket = ssp_proto::path::socket_path().map_err(|error| error.message)?;
        let absolute =
            |name: &str| env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let data = absolute("XDG_DATA_HOME")
            .or_else(|| absolute("HOME").map(|home| home.join(".local/share")))
            .ok_or("neither XDG_DATA_HOME nor HOME is set to a folder")?
            .join("secret-sparrow");

        Ok(Self {
            keys: keystore::open(&data),
            socket,
            data,
            kdf: None,
            security_key: Arc::new(UsbAuthenticator),
            identify: Arc::new(caller::identify),
            check_cli: Arc::new(caller::check_cli),
            clock: Clock::default(),
            timing: Timing::default(),
        })
    }
}

/// The boot clock, which a test can move forward.
#[derive(Clone, Default)]
pub struct Clock(Arc<AtomicI64>);

impl Clock {
    /// Milliseconds on the clock of every deadline.
    pub fn now(&self) -> i64 {
        clock::boot_ms().saturating_add(self.0.load(Ordering::SeqCst))
    }

    /// Makes time pass at once.
    pub fn advance(&self, time: Duration) {
        let millis = i64::try_from(time.as_millis()).unwrap_or(i64::MAX);
        self.0.fetch_add(millis, Ordering::SeqCst);
    }

    /// The date at which a deadline on this clock passes.
    pub(crate) fn to_wall(&self, deadline: i64) -> i64 {
        clock::wall_ms().saturating_add(deadline.saturating_sub(self.now()))
    }
}

/// Time limits of the socket and of waiting requests.
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    /// For the first request of a connection.
    pub hello: Duration,
    /// To finish reading a request that has begun, or writing an answer.
    pub frame: Duration,
    /// How long `Watch`, `RunWait` and `ImportWait` wait before they answer.
    pub long_poll: Duration,
    /// How long a run or import waits for the user.
    pub approval: Duration,
    /// How often deadlines are checked.
    pub tick: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            hello: Duration::from_secs(5),
            frame: Duration::from_secs(10),
            long_poll: Duration::from_secs(25),
            approval: Duration::from_secs(10 * 60),
            tick: Duration::from_secs(1),
        }
    }
}
