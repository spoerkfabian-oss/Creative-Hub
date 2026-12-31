//! Creative Hub's data and rules, without window or network: the app catalog, release
//! parsing, install detection, status comparison, the release source trait, and the building
//! blocks of an update (checksum, unpacking, file exchange, installer commands).

pub mod backup;
pub mod catalog;
pub mod command;
pub mod install;
pub mod measure;
pub mod package;
pub mod prefs;
pub mod projects;
pub mod release;
pub mod report;
pub mod running;
pub mod settings;
pub mod source;
pub mod status;
pub mod swap;
pub mod ungine;
