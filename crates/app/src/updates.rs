//! Update state shown in the menu and the tray, and the background threads that check and
//! install. The network and the verification live in `vibe-net`.
//!
//! Governing: ADR-0008 (one check at startup, install only on the player's click),
//! SPEC-0006 REQ "Aviso de versão nova", REQ "Atualização verificada".

use std::path::PathBuf;

use vibe_net::{Check, Client, NetError, Release, Stage, UpdateError, Version};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateState {
    /// Not checked (option off, or not yet).
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Working(Stage),
    /// Installed: the app restarts now.
    Installed,
    Failed(String),
}

impl UpdateState {
    /// The newer version, while it is still only offered.
    pub fn available(&self) -> Option<Version> {
        match self {
            Self::Available(r) => Some(r.version),
            _ => None,
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self, Self::Checking | Self::Working(_) | Self::Installed)
    }

    /// One line for the menu.
    pub fn label(&self) -> String {
        match self {
            Self::Idle => format!("Versão {}", Version::current()),
            Self::Checking => "Procurando atualizações…".into(),
            Self::UpToDate => format!("Você está na versão mais recente ({}).", Version::current()),
            Self::Available(r) => format!(
                "Nova versão {} disponível (você tem a {}).",
                r.version,
                Version::current()
            ),
            Self::Working(Stage::Downloading) => "Baixando a nova versão…".into(),
            Self::Working(Stage::Verifying) => "Verificando a assinatura…".into(),
            Self::Working(Stage::Installing) => "Instalando…".into(),
            Self::Installed => "Atualizado. Reiniciando…".into(),
            Self::Failed(e) => e.clone(),
        }
    }
}

#[derive(Debug)]
pub enum UpdateMsg {
    Checked(Result<Check, NetError>),
    Stage(Stage),
    Done(Result<(), UpdateError>),
}

impl UpdateState {
    /// Applies a message from the background threads.
    pub fn on_msg(&mut self, msg: UpdateMsg) {
        *self = match msg {
            UpdateMsg::Checked(Ok(Check::UpToDate)) => Self::UpToDate,
            UpdateMsg::Checked(Ok(Check::Available(r))) => Self::Available(*r),
            UpdateMsg::Checked(Err(e)) => {
                Self::Failed(format!("Não foi possível procurar atualizações: {e}."))
            }
            UpdateMsg::Stage(s) => Self::Working(s),
            UpdateMsg::Done(Ok(())) => Self::Installed,
            UpdateMsg::Done(Err(e)) => Self::Failed(e.to_string()),
        };
    }
}

pub fn spawn_check(send: impl Fn(UpdateMsg) + Send + 'static) {
    std::thread::Builder::new()
        .name("update-check".into())
        .spawn(move || send(UpdateMsg::Checked(vibe_net::github::check(&Client::new()))))
        .expect("spawn update-check thread");
}

pub fn spawn_install(release: Release, exe: PathBuf, send: impl Fn(UpdateMsg) + Send + 'static) {
    std::thread::Builder::new()
        .name("update-install".into())
        .spawn(move || {
            let result = vibe_net::update::run(&Client::new(), &release, &exe, |s| {
                send(UpdateMsg::Stage(s));
            });
            send(UpdateMsg::Done(result));
        })
        .expect("spawn update-install thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_errors_become_a_quiet_message() {
        let mut s = UpdateState::Checking;
        s.on_msg(UpdateMsg::Checked(Err(NetError::Status(503))));
        assert_eq!(
            s.label(),
            "Não foi possível procurar atualizações: o servidor respondeu 503."
        );
        assert!(!s.busy());
    }

    #[test]
    fn install_flow() {
        let mut s = UpdateState::Idle;
        s.on_msg(UpdateMsg::Stage(Stage::Verifying));
        assert!(s.busy());
        s.on_msg(UpdateMsg::Done(Err(UpdateError::HashMismatch)));
        assert_eq!(s.label(), "Download inválido: atualização cancelada.");
        s.on_msg(UpdateMsg::Done(Ok(())));
        assert_eq!(s, UpdateState::Installed);
    }
}
