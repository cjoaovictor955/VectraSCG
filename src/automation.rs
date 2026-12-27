//! Contrato interno de automação; permissões são aprovadas pelo operador na GUI.
use crate::{
    commands::DeviceCommand,
    device::{Data, Query},
    files::Destination,
};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Permissions {
    pub enabled: bool,
    pub screen: bool,
    pub files: bool,
}
pub enum Action {
    Command(DeviceCommand),
    Query(Query),
    Screenshot,
    Upload(Vec<PathBuf>, Destination),
}
pub enum Outcome {
    Done,
    Data(Data),
    Image(Vec<u8>),
}
pub type Reply = Box<dyn FnOnce(Result<Outcome, String>) + Send>;
pub struct Request {
    pub action: Action,
    pub cancelled: Arc<AtomicBool>,
    pub reply: Reply,
}
