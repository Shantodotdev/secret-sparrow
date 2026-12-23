//! Every request, with its rights level and its answer.

use crate::types::*;
use serde::{Deserialize, Serialize};
use ssp_core::model::Settings;

/// What a connection must have before a request is answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Right {
    /// Any program of the same user. Such a request never returns a value, except to an approved
    /// `ssp run`.
    Plain,
    /// Carries its own proof, such as the master password, and opens a session.
    Opening,
    /// Needs the token of a session that was opened on this same connection.
    Session,
}

/// A request type together with the type of its answer.
pub trait Call: Into<Request> {
    /// The answer to this request.
    type Reply;

    /// Takes this request's answer out of a response, or nothing when it answers another one.
    fn reply(response: Response) -> Option<Self::Reply>;
}

macro_rules! calls {
    ($($right:ident { $($(#[$doc:meta])* $name:ident($args:ty) -> $reply:ty;)* })*) => {
        /// A request, as sent.
        #[derive(Debug, Serialize, Deserialize)]
        #[serde(tag = "call", content = "args", rename_all = "snake_case")]
        pub enum Request { $($($(#[$doc])* $name($args),)*)* }

        /// The answer to the request of the same name.
        #[derive(Debug, Serialize, Deserialize)]
        #[serde(tag = "call", content = "reply", rename_all = "snake_case")]
        pub enum Response { $($(#[doc = concat!("Answers [`Request::", stringify!($name), "`].")] $name($reply),)*)* }

        impl Request {
            /// The rights level the request needs.
            pub const fn right(&self) -> Right {
                match self { $($(Self::$name(_) => Right::$right,)*)* }
            }

            /// The request's name, for logs. It never includes the arguments.
            pub const fn name(&self) -> &'static str {
                match self { $($(Self::$name(_) => stringify!($name),)*)* }
            }
        }

        $($(
            impl From<$args> for Request {
                fn from(args: $args) -> Self { Self::$name(args) }
            }

            impl Call for $args {
                type Reply = $reply;

                fn reply(response: Response) -> Option<$reply> {
                    match response { Response::$name(reply) => Some(reply), _ => None }
                }
            }
        )*)*

        /// Shows `visitor` every type, and returns the rows of the TypeScript `Calls` table: name,
        /// arguments and answer.
        #[cfg(feature = "ts")]
        pub fn typescript_calls(
            config: &ts_rs::Config,
            visitor: &mut impl ts_rs::TypeVisitor,
        ) -> Vec<(String, String, String)> {
            use ts_rs::TS;
            $($(
                visitor.visit::<$args>();
                visitor.visit::<$reply>();
            )*)*
            vec![$($((
                snake_case(stringify!($name)),
                <$args>::name(config),
                <$reply>::name(config),
            ),)*)*]
        }
    };
}

calls! {
    Plain {
        /// Must come first. The agent reads who the caller is before it answers.
        Hello(Hello) -> Welcome;
        /// The lock state.
        Status(GetStatus) -> Status;
        /// Answers when the status differs from the revision given, or after 25 seconds.
        Watch(Watch) -> Status;
        /// Locks everything.
        Lock(Lock) -> Done;
        /// Projects and their keys, masked.
        ListKeys(ListKeys) -> Vec<KeyListing>;
        /// Asks for the values of one command.
        RunEnv(RunEnv) -> RunReply;
        /// Waits on for the answer to a run that needs an unlock or an approval.
        RunWait(RunWait) -> RunReply;
        /// Asks to store values from an env file. The user approves it in the app.
        OfferImport(OfferImport) -> ImportReply;
        /// Waits on for the answer to an offered import.
        ImportWait(ImportWait) -> ImportReply;
        /// Estimates a password's strength. Touches no vault.
        Strength(CheckStrength) -> Strength;
        /// Makes a password. Touches no vault.
        Generate(Generate) -> Generated;
    }

    Opening {
        /// Creates the vault of this device.
        CreateVault(CreateVault) -> Session;
        /// Full unlock.
        Unlock(Unlock) -> Session;
        /// Quick unlock with the PIN.
        UnlockPin(UnlockPin) -> Session;
        /// Quick unlock with a security key.
        UnlockSecurityKey(UnlockSecurityKey) -> Session;
        /// Puts a backup in place of the vault. While the vault is open this needs a token.
        RestoreBackup(RestoreBackup) -> Session;
    }

    Session {
        /// Reports that the user is there. Lists and details do not count as use, because the app
        /// also reads them on its own.
        Touch(Touch) -> Done;
        /// Changes the master password.
        ChangePassword(ChangePassword) -> Done;
        /// Sets or replaces the PIN.
        SetPin(SetPin) -> Done;
        /// Removes the PIN.
        RemovePin(RemovePin) -> Done;
        /// Enrolls the connected security key.
        AddSecurityKey(AddSecurityKey) -> Done;
        /// Forgets the security key.
        RemoveSecurityKey(RemoveSecurityKey) -> Done;
        /// Writes the recovery kit PDF.
        SaveRecoveryKit(SaveRecoveryKit) -> Done;
        /// Records that the restore drill was done.
        DrillDone(DrillDone) -> Done;

        /// What the home screen shows.
        Overview(GetOverview) -> Overview;
        /// Every project with its stages and key counts.
        Projects(ListProjects) -> Vec<ProjectSummary>;
        /// One project with its masked keys.
        Project(GetProject) -> ProjectDetail;
        /// Adds a project.
        AddProject(AddProject) -> ProjectSummary;
        /// Changes a project's name, origin or stages.
        UpdateProject(UpdateProject) -> Done;
        /// Deletes a project with its keys and rules.
        DeleteProject(DeleteProject) -> Done;
        /// Adds a key, or changes its value or note.
        SaveKey(SaveKey) -> Done;
        /// Deletes a key.
        DeleteKey(DeleteKey) -> Done;
        /// The value of a key.
        RevealKey(RevealKey) -> Revealed;
        /// What an env file would change.
        PreviewEnvImport(PreviewEnvImport) -> EnvImportPreview;
        /// Stores the chosen keys of an env file.
        ImportEnv(ImportEnv) -> EnvImportResult;

        /// Every personal item, without its values.
        Items(ListItems) -> Vec<ItemSummary>;
        /// One item with its secret fields masked.
        Item(GetItem) -> ItemDetail;
        /// Adds or changes an item.
        SaveItem(SaveItem) -> SavedItem;
        /// Deletes an item.
        DeleteItem(DeleteItem) -> Done;
        /// Adds an item to the favorites or removes it.
        SetFavorite(SetFavorite) -> Done;
        /// The value of a field.
        RevealField(RevealField) -> Revealed;
        /// An earlier password.
        RevealPast(RevealPast) -> Revealed;
        /// The current one-time code.
        OneTimeCode(GetOneTimeCode) -> OneTimeCode;
        /// Weak and reused passwords.
        Report(GetReport) -> Report;
        /// What a 1Password export or CSV file holds.
        PreviewItemImport(PreviewItemImport) -> ItemImportPreview;
        /// Imports a 1Password export or CSV file.
        ImportItems(ImportItems) -> ItemImportResult;
        /// Writes a KDBX4 file and an age file, and reads both back to check them.
        Export(Export) -> ExportResult;

        /// Runs and imports waiting for a decision.
        Approvals(ListApprovals) -> Vec<Approval>;
        /// Allows or denies one.
        Decide(Decide) -> Done;
        /// Saved rules, and those that last 8 hours.
        Rules(ListRules) -> Vec<RuleInfo>;
        /// Deletes a rule.
        RevokeRule(RevokeRule) -> Done;
        /// What happened, newest first.
        Activity(ListActivity) -> Vec<ActivityEntry>;

        /// The settings.
        Settings(GetSettings) -> Settings;
        /// Replaces the settings.
        UpdateSettings(UpdateSettings) -> Done;
        /// Copies the encrypted vault to the backup folder.
        BackUpNow(BackUpNow) -> BackupResult;
        /// The earlier versions kept on this device.
        Copies(ListCopies) -> Vec<CopyInfo>;
        /// Puts an earlier version in place of the current one.
        RestoreCopy(RestoreCopy) -> Done;
    }
}

/// `RevealKey` to `reveal_key`, the way serde writes the names.
#[cfg(feature = "ts")]
fn snake_case(name: &str) -> String {
    let mut text = String::new();
    for (index, letter) in name.chars().enumerate() {
        if letter.is_uppercase() && index > 0 {
            text.push('_');
        }
        text.push(letter.to_ascii_lowercase());
    }

    text
}
