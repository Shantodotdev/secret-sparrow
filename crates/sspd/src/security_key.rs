//! Quick unlock with a FIDO2 security key, through its `hmac-secret` extension.
//!
//! The key answers a salt with 32 bytes that only it can compute, after the user touches it. The
//! calls block while they wait for that touch, so async code must run them on a blocking thread.

use ctap_hid_fido2::{
    Cfg, FidoKeyHid, FidoKeyHidFactory, HidParam,
    fidokey::{
        AssertionExtension, CredentialExtension, GetAssertionArgsBuilder,
        MakeCredentialArgsBuilder, get_info::InfoOption,
    },
    get_fidokey_devices,
};
use ssp_core::{SecretText, crypto::Key, crypto::random_bytes};
use std::{collections::BTreeSet, panic};
use zeroize::Zeroize;

const RELYING_PARTY: &str = "secret-sparrow.local";
const PURPOSE: &str = "security-key";
/// First byte of a stored credential: whether it was made with the key's PIN. The key gives a
/// different secret with and without one, so later calls must do the same as enrollment.
const WITHOUT_PIN: u8 = 0;
const WITH_PIN: u8 = 1;
const MAX_CREDENTIAL: usize = 1024;

/// Why the security key could not be used. The messages are shown to the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SecurityKeyError {
    /// No security key is plugged in.
    #[error("no security key is connected")]
    NotConnected,
    /// More than one security key is plugged in.
    #[error("several security keys are connected, leave only one plugged in")]
    SeveralConnected,
    /// The key has a PIN and none was given.
    #[error("enter the security key's PIN")]
    PinNeeded,
    /// The PIN was wrong.
    #[error("the security key's PIN is wrong")]
    WrongPin,
    /// The key stopped accepting PINs.
    #[error("the security key's PIN is blocked, unplug the key and try again or reset it")]
    PinBlocked,
    /// Nobody touched the key in time.
    #[error("the security key was not touched in time")]
    NotTouched,
    /// The key has no `hmac-secret`.
    #[error("this security key does not support quick unlock")]
    NotSupported,
    /// This key is not the one that was set up.
    #[error("this security key is not set up for this vault")]
    NotEnrolled,
    /// Anything else.
    #[error("the security key did not work, unplug it, plug it in again and retry")]
    Failed,
}

/// A device that turns a salt into a secret only it can compute.
pub trait Authenticator: Send + Sync {
    /// Creates a credential on the key and returns its id, to be stored and given to
    /// [`Authenticator::secret`]. Waits for a touch.
    fn enroll(&self, key_pin: Option<&SecretText>) -> Result<Vec<u8>, SecurityKeyError>;

    /// The key that belongs to this credential and salt. Waits for a touch.
    fn secret(
        &self,
        credential_id: &[u8],
        salt: &[u8; 32],
        key_pin: Option<&SecretText>,
    ) -> Result<Key, SecurityKeyError>;
}

/// A security key on USB.
pub struct UsbAuthenticator;

impl Authenticator for UsbAuthenticator {
    fn enroll(&self, key_pin: Option<&SecretText>) -> Result<Vec<u8>, SecurityKeyError> {
        guarded(|| {
            let (device, has_pin) = connect()?;
            let pin = if has_pin { Some(required(key_pin)?) } else { None };

            let challenge = random_bytes::<32>().map_err(|_| SecurityKeyError::Failed)?;
            let builder = MakeCredentialArgsBuilder::new(RELYING_PARTY, &challenge)
                .extensions(&[CredentialExtension::HmacSecret(Some(true))]);
            let args = match pin {
                Some(pin) => builder.pin(pin),
                None => builder.without_pin_and_uv(),
            }
            .build();
            let made = device.make_credential_with_args(&args).map_err(|e| map_error(&e))?;

            let has_secret = made
                .extensions
                .iter()
                .any(|extension| matches!(extension, CredentialExtension::HmacSecret(Some(true))));
            if !has_secret {
                return Err(SecurityKeyError::NotSupported);
            }
            let id = made.credential_descriptor.id;
            if !made.flags.user_present_result || id.is_empty() || id.len() > MAX_CREDENTIAL {
                return Err(SecurityKeyError::Failed);
            }

            Ok(stored_credential(pin.is_some(), &id))
        })
    }

    fn secret(
        &self,
        credential_id: &[u8],
        salt: &[u8; 32],
        key_pin: Option<&SecretText>,
    ) -> Result<Key, SecurityKeyError> {
        let (with_pin, id) = read_credential(credential_id)?;

        guarded(|| {
            let (device, _) = connect()?;
            let builder = GetAssertionArgsBuilder::new(RELYING_PARTY, &challenge()?)
                .credential_id(id)
                .extensions(&[AssertionExtension::HmacSecret(Some(*salt))]);
            let args = if with_pin {
                builder.pin(required(key_pin)?)
            } else {
                builder.without_pin_and_uv()
            }
            .build();
            let mut answers = device.get_assertion_with_args(&args).map_err(|e| map_error(&e))?;
            let answer = answers.first_mut().ok_or(SecurityKeyError::Failed)?;

            let present = answer.flags.user_present_result;
            let output = answer.extensions.iter_mut().find_map(|extension| match extension {
                AssertionExtension::HmacSecret(Some(output)) => Some(output),
                _ => None,
            });

            derive(present, output)
        })
    }
}

fn challenge() -> Result<[u8; 32], SecurityKeyError> {
    random_bytes().map_err(|_| SecurityKeyError::Failed)
}

/// Turns the key's output into the unlock key and wipes the output.
fn derive(user_present: bool, output: Option<&mut [u8; 32]>) -> Result<Key, SecurityKeyError> {
    let output = output.ok_or(SecurityKeyError::NotSupported)?;
    let key = Key::from_slice(output).and_then(|raw| raw.derive(PURPOSE));
    output.zeroize();
    if !user_present {
        return Err(SecurityKeyError::NotTouched);
    }

    key.map_err(|_| SecurityKeyError::Failed)
}

fn stored_credential(with_pin: bool, id: &[u8]) -> Vec<u8> {
    let mut stored = vec![if with_pin { WITH_PIN } else { WITHOUT_PIN }];
    stored.extend_from_slice(id);

    stored
}

fn read_credential(stored: &[u8]) -> Result<(bool, &[u8]), SecurityKeyError> {
    match stored.split_first() {
        Some((&flag @ (WITHOUT_PIN | WITH_PIN), id))
            if !id.is_empty() && id.len() <= MAX_CREDENTIAL =>
        {
            Ok((flag == WITH_PIN, id))
        }
        _ => Err(SecurityKeyError::NotEnrolled),
    }
}

fn required(pin: Option<&SecretText>) -> Result<&str, SecurityKeyError> {
    pin.map(SecretText::expose).filter(|pin| !pin.is_empty()).ok_or(SecurityKeyError::PinNeeded)
}

/// The library panics on some malformed answers, which must not take the caller down.
fn guarded<T>(call: impl FnOnce() -> Result<T, SecurityKeyError>) -> Result<T, SecurityKeyError> {
    panic::catch_unwind(panic::AssertUnwindSafe(call)).unwrap_or(Err(SecurityKeyError::Failed))
}

/// Opens the only connected key and says whether it has a PIN.
fn connect() -> Result<(FidoKeyHid, bool), SecurityKeyError> {
    let paths: BTreeSet<String> = get_fidokey_devices()
        .into_iter()
        .filter_map(|device| match device.param {
            HidParam::Path(path) => Some(path),
            HidParam::VidPid { .. } => None,
        })
        .collect();
    let mut paths = paths.into_iter();
    let path = paths.next().ok_or(SecurityKeyError::NotConnected)?;
    if paths.next().is_some() {
        return Err(SecurityKeyError::SeveralConnected);
    }

    let mut cfg = Cfg::init();
    // The library would print its own messages to the agent's output.
    cfg.enable_keep_alive_msg = false;
    let mut device = FidoKeyHidFactory::create_by_params(&[HidParam::Path(path)], &cfg)
        .map_err(|e| map_error(&e))?;

    let info = device.get_info().map_err(|e| map_error(&e))?;
    if !info.extensions.iter().any(|extension| extension == "hmac-secret") {
        return Err(SecurityKeyError::NotSupported);
    }
    if info.pin_uv_auth_protocols.contains(&2) {
        device.pin_protocol_version = 2;
    }
    let has_pin =
        info.options.iter().any(|(name, set)| *set && name == InfoOption::ClientPin.as_ref());

    Ok((device, has_pin))
}

/// The library reports the key's status only as text, so the status names are matched.
fn map_error(error: &impl std::fmt::Display) -> SecurityKeyError {
    const NAMES: &[(&str, SecurityKeyError)] = &[
        ("FIDO device not found", SecurityKeyError::NotConnected),
        ("Multiple FIDO devices", SecurityKeyError::SeveralConnected),
        ("CTAP2_ERR_PIN_INVALID", SecurityKeyError::WrongPin),
        ("CTAP2_ERR_PIN_BLOCKED", SecurityKeyError::PinBlocked),
        ("CTAP2_ERR_PIN_AUTH_BLOCKED", SecurityKeyError::PinBlocked),
        ("CTAP2_ERR_PIN_REQUIRED", SecurityKeyError::PinNeeded),
        ("pin not set", SecurityKeyError::PinNeeded),
        ("CTAP2_ERR_NO_CREDENTIALS", SecurityKeyError::NotEnrolled),
        ("CTAP2_ERR_INVALID_CREDENTIAL", SecurityKeyError::NotEnrolled),
        ("CTAP2_ERR_OPERATION_DENIED", SecurityKeyError::NotTouched),
        ("CTAP2_ERR_USER_ACTION_TIMEOUT", SecurityKeyError::NotTouched),
        ("CTAP2_ERR_ACTION_TIMEOUT", SecurityKeyError::NotTouched),
        ("CTAP2_ERR_KEEPALIVE_CANCEL", SecurityKeyError::NotTouched),
        ("CTAP2_ERR_UNSUPPORTED_EXTENSION", SecurityKeyError::NotSupported),
        ("CTAP2_ERR_UNSUPPORTED_ALGORITHM", SecurityKeyError::NotSupported),
        ("CTAP2_ERR_UNSUPPORTED_OPTION", SecurityKeyError::NotSupported),
        ("CTAP1_ERR_INVALID_COMMAND", SecurityKeyError::NotSupported),
    ];
    let text = error.to_string();

    NAMES
        .iter()
        .find(|(name, _)| text.contains(name))
        .map_or(SecurityKeyError::Failed, |(_, mapped)| *mapped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn device_statuses_become_the_right_user_errors() {
        for (status, expected) in [
            ("0x31 CTAP2_ERR_PIN_INVALID   PIN Invalid.", SecurityKeyError::WrongPin),
            ("0x32 CTAP2_ERR_PIN_BLOCKED PIN Blocked.", SecurityKeyError::PinBlocked),
            ("0x34 CTAP2_ERR_PIN_AUTH_BLOCKED blocked.", SecurityKeyError::PinBlocked),
            ("0x33 CTAP2_ERR_PIN_AUTH_INVALID failed.", SecurityKeyError::Failed),
            ("0x2E CTAP2_ERR_NO_CREDENTIALS    No valid.", SecurityKeyError::NotEnrolled),
            ("0x2F CTAP2_ERR_USER_ACTION_TIMEOUT", SecurityKeyError::NotTouched),
            ("FIDO device not found.", SecurityKeyError::NotConnected),
            ("Nonce verification failed", SecurityKeyError::Failed),
        ] {
            assert_eq!(map_error(&format!("response_status err = {status}")), expected);
        }
    }

    #[test]
    fn an_answer_without_touch_or_secret_gives_no_key_and_output_is_wiped() {
        let mut output = [7; 32];
        assert_eq!(derive(false, Some(&mut output)).err(), Some(SecurityKeyError::NotTouched));
        assert_eq!(output, [0; 32]);
        assert_eq!(derive(true, None).err(), Some(SecurityKeyError::NotSupported));

        let (mut first, mut raw) = ([7; 32], [7; 32]);
        let derived = derive(true, Some(&mut first)).unwrap();
        let unlabelled = Key::from_slice(&raw).unwrap();
        assert_eq!(first, [0; 32]);
        let sealed = derived.seal(b"test", b"invented").unwrap();
        assert!(unlabelled.open(b"test", &sealed).is_err());
        raw.zeroize();
    }

    #[test]
    fn a_stored_credential_remembers_whether_a_pin_was_used() {
        for with_pin in [false, true] {
            let stored = stored_credential(with_pin, &[9; 64]);
            assert_eq!(read_credential(&stored).unwrap(), (with_pin, [9; 64].as_slice()));
        }
        for damaged in [vec![], vec![0], vec![2, 1], vec![1; MAX_CREDENTIAL + 2]] {
            assert_eq!(read_credential(&damaged).err(), Some(SecurityKeyError::NotEnrolled));
        }
    }

    #[test]
    fn a_panic_in_the_library_becomes_an_error() {
        let result: Result<(), _> = guarded(|| {
            let answer: &[u8] = &[];
            let _ = answer[std::hint::black_box(3)];
            Ok(())
        });
        assert_eq!(result, Err(SecurityKeyError::Failed));
    }

    /// Runs where no security key is plugged in, as on a build machine.
    #[test]
    #[ignore = "needs a machine without a security key"]
    fn without_a_device_it_answers_quickly() {
        let start = Instant::now();
        assert_eq!(UsbAuthenticator.enroll(None).err(), Some(SecurityKeyError::NotConnected));
        let secret = UsbAuthenticator.secret(&[0, 1], &[0; 32], None);
        assert_eq!(secret.err(), Some(SecurityKeyError::NotConnected));
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    /// The same trait through a stand-in, as the agent's tests use it.
    struct Fake;

    impl Authenticator for Fake {
        fn enroll(&self, pin: Option<&SecretText>) -> Result<Vec<u8>, SecurityKeyError> {
            required(pin).map(|_| stored_credential(true, b"invented"))
        }

        fn secret(
            &self,
            credential_id: &[u8],
            salt: &[u8; 32],
            _: Option<&SecretText>,
        ) -> Result<Key, SecurityKeyError> {
            read_credential(credential_id)?;
            derive(true, Some(&mut salt.clone()))
        }
    }

    #[test]
    fn the_trait_can_be_replaced_and_used_as_an_object() {
        let key: &dyn Authenticator = &Fake;
        assert_eq!(key.enroll(None), Err(SecurityKeyError::PinNeeded));
        let id = key.enroll(Some(&SecretText::from("1234-invented"))).unwrap();
        assert!(key.secret(&id, &[1; 32], None).is_ok());
    }
}
