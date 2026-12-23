//! Backups of the encrypted vault, and the earlier versions kept beside it.

use crate::{
    activity::{NewActivity, RunDetail},
    agent::{Agent, State, error, save_settings},
    clock,
    open::OpenVault,
    session::Connection,
};
use ssp_core::{SecretText, files, format::MAX_FILE_LEN, store::COPIES, vault::LockedVault};
use ssp_proto::{ErrorCode, ProtoError, types::*};
use std::{fs, path::Path};

impl Agent {
    /// Writes the encrypted vault to the folder given, or the one in the settings.
    pub(crate) fn back_up(
        &self,
        state: &mut State,
        args: BackUpNow,
    ) -> Result<BackupResult, ProtoError> {
        let mut settings = state.open()?.settings()?;
        let folder = args
            .folder
            .as_ref()
            .or(settings.backup_folder.as_ref())
            .ok_or_else(|| error(ErrorCode::Invalid, "choose a folder for the backup first"))?;
        let folder = Path::new(folder);
        if !folder.is_absolute() || !fs::metadata(folder).is_ok_and(|info| info.is_dir()) {
            return Err(error(ErrorCode::Invalid, "the backup folder does not exist"));
        }

        let at = clock::wall_ms();
        let path = folder.join(format!("secret-sparrow-{}.ssv", stamp(at)));
        if args.folder.is_some() && settings.backup_folder != args.folder {
            // Saved first, so the backup holds it too.
            settings.backup_folder.clone_from(&args.folder);
            settings.validate()?;
            save_settings(state.open_mut()?, &settings)?;
            state.settings = settings;
        }
        let open = state.open_mut()?;
        // Sealed again from the open vault, so a file that was damaged or swapped on the disk
        // never becomes the backup.
        let vault = open.sealed_copy(at)?;
        files::write_atomic(&path, &vault)?;
        open.change_record(|record| record.last_backup_at = Some(at))?;
        self.record(state, NewActivity::new(ActivityEvent::BackedUp), RunDetail::default());

        Ok(BackupResult { path: path.to_string_lossy().into_owned(), at })
    }

    /// The earlier versions kept on this device.
    pub(crate) fn copies(&self) -> Vec<CopyInfo> {
        self.store
            .copies()
            .into_iter()
            .filter_map(|(number, written_at)| {
                u32::try_from(number).ok().map(|number| CopyInfo { number, written_at })
            })
            .collect()
    }

    /// Puts an earlier version in place of the current one. Sessions stay.
    pub(crate) fn restore_copy(
        &self,
        connection: &Connection,
        token: Option<&SecretText>,
        args: RestoreCopy,
    ) -> Result<(), ProtoError> {
        let number = usize::try_from(args.number)
            .ok()
            .filter(|number| (1..=COPIES).contains(number))
            .ok_or_else(|| error(ErrorCode::NotFound, "there is no such copy"))?;
        let data = files::read_limited(&self.store.copy_path(number), MAX_FILE_LEN)?;
        let copy = LockedVault::parse(&data)?;
        if copy.written_at() != args.written_at {
            return Err(error(ErrorCode::Conflict, "the copies have changed, choose again"));
        }

        let _gate = self.gate();
        self.check_backoff()?;
        let secret_key = self.secret_key(&copy.id())?;
        self.count_failure(copy.unlock(&args.password, &secret_key).map(drop))?;

        let mut state = self.session_state(connection, token)?;
        state.open()?;
        let (open, quick) = OpenVault::restore(&self.store, &copy, &args.password, &secret_key)?;
        state.short_rules.clear();
        self.apply_open(&mut state, open, Some(quick))?;
        self.record(&mut state, NewActivity::new(ActivityEvent::Restored), RunDetail::default());
        self.bump();

        Ok(())
    }
}

/// `YYYYMMDD-HHMMSS` in UTC.
fn stamp(time: i64) -> String {
    let seconds = time.div_euclid(1_000);
    let (days, second) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));

    // Days since 1970 to a date, counting years from March so the leap day comes last.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);

    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        second / 3_600,
        second / 60 % 60,
        second % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_names_hold_the_utc_date() {
        assert_eq!(stamp(0), "19700101-000000");
        assert_eq!(stamp(951_782_400_000), "20000229-000000");
        assert_eq!(stamp(1_798_761_599_999), "20261231-235959");
    }
}
