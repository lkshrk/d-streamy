/// Thin wrapper around the `davey` crate's [`DaveSession`] that mirrors
/// the JavaScript `@snazzah/davey` `DAVESession` API used in
/// `BaseMediaConnection.ts`.
///
/// It handles:
/// - init / reinit / reset of the MLS session
/// - processing binary opcodes 25-30 from the voice gateway
/// - encrypting outbound Opus/video frames with E2EE
/// - decrypting inbound frames from other users
use davey::{Codec, DaveSession, MediaType, ProposalsOperationType, SessionStatus};
use std::num::NonZeroU16;
use thiserror::Error;
use tracing::debug;

#[derive(Debug, Error)]
pub enum DaveError {
    #[error("davey init error: {0}")]
    Init(String),
    #[error("davey reinit error: {0}")]
    Reinit(String),
    #[error("davey reset error: {0}")]
    Reset(String),
    #[error("davey key package error: {0}")]
    KeyPackage(String),
    #[error("davey set external sender error: {0}")]
    SetExternalSender(String),
    #[error("davey process proposals error: {0}")]
    ProcessProposals(String),
    #[error("davey process commit error: {0}")]
    ProcessCommit(String),
    #[error("davey process welcome error: {0}")]
    ProcessWelcome(String),
    #[error("davey transition error: {0}")]
    Transition(String),
    #[error("no DAVE media key until the pending transition executes")]
    KeyPending,
    #[error("davey encrypt error: {0}")]
    Encrypt(String),
    #[error("davey decrypt error: {0}")]
    Decrypt(String),
    #[error("invalid protocol version: 0")]
    InvalidProtocolVersion,
    #[error("end-to-end encryption is required but unavailable (DAVE protocol {0})")]
    E2eeUnavailable(u16),
}

/// Result type returned from a [`DaveHandler::process_proposals`] call when a commit (and
/// sometimes a welcome) needs to be sent back to Discord.
pub struct CommitWelcome {
    /// The serialized MLS commit message (op 28 payload prefix).
    pub commit: Vec<u8>,
    /// The serialized MLS welcome message, appended after `commit` in op 28.
    pub welcome: Option<Vec<u8>>,
}

pub struct DaveHandler {
    inner: Option<DaveSession>,
    protocol_version: u16,
    user_id: u64,
    channel_id: u64,
    require_e2ee: bool,
    e2ee_unavailable: Option<u16>,
}

impl DaveHandler {
    pub fn new(user_id: u64, channel_id: u64) -> Self {
        Self {
            inner: None,
            protocol_version: 0,
            user_id,
            channel_id,
            require_e2ee: false,
            e2ee_unavailable: None,
        }
    }

    pub fn require_e2ee(&mut self) -> Result<(), DaveError> {
        self.require_e2ee = true;
        self.check_e2ee()
    }

    pub fn e2ee_unavailable(&self) -> Option<u16> {
        self.e2ee_unavailable
    }

    fn check_e2ee(&mut self) -> Result<(), DaveError> {
        if self.require_e2ee && !self.group_ready() {
            self.e2ee_unavailable.get_or_insert(self.protocol_version);
        }
        match self.e2ee_unavailable {
            Some(version) => Err(DaveError::E2eeUnavailable(version)),
            None => Ok(()),
        }
    }

    /// Initialize (or reinitialize) the DAVE session for the given protocol
    /// version. If `protocol_version == 0` the session is reset and put into
    /// passthrough mode (non-E2EE call).
    pub fn init(&mut self, protocol_version: u16) -> Result<Option<Vec<u8>>, DaveError> {
        self.protocol_version = protocol_version;

        if protocol_version == 0 {
            if let Some(s) = &mut self.inner {
                s.reset().map_err(|e| DaveError::Reset(e.to_string()))?;
                s.set_passthrough_mode(true, Some(10));
            }
            debug!("DAVE: Non-E2EE call (v0), passthrough enabled");
            return Ok(None);
        }

        let version = NonZeroU16::new(protocol_version).ok_or(DaveError::InvalidProtocolVersion)?;

        if let Some(s) = &mut self.inner {
            s.reinit(version, self.user_id, self.channel_id, None)
                .map_err(|e| DaveError::Reinit(e.to_string()))?;
            debug!("DAVE: Reinitialized session v{}", protocol_version);
        } else {
            let session = DaveSession::new(version, self.user_id, self.channel_id, None)
                .map_err(|e| DaveError::Init(e.to_string()))?;
            self.inner = Some(session);
            debug!("DAVE: Initialized new session v{}", protocol_version);
        }

        // Return serialized key package for op MLS_KEY_PACKAGE (26)
        let kp = self
            .inner
            .as_mut()
            .unwrap()
            .create_key_package()
            .map_err(|e| DaveError::KeyPackage(e.to_string()))?;
        Ok(Some(kp))
    }

    /// Handle binary op 25: MLS_EXTERNAL_SENDER
    pub fn set_external_sender(&mut self, data: &[u8]) -> Result<(), DaveError> {
        if let Some(s) = &mut self.inner {
            s.set_external_sender(data)
                .map_err(|e| DaveError::SetExternalSender(e.to_string()))?;
            debug!("DAVE: External sender set");
        }
        Ok(())
    }

    /// Handle binary op 27: MLS_PROPOSALS
    /// Returns `Some(CommitWelcome)` if we need to send op 28 back.
    pub fn process_proposals(
        &mut self,
        op_type: u8,
        proposals: &[u8],
        connected_users: &[u64],
    ) -> Result<Option<CommitWelcome>, DaveError> {
        let session = match &mut self.inner {
            Some(s) => s,
            None => return Ok(None),
        };

        let operation = match op_type {
            0 => ProposalsOperationType::APPEND,
            1 => ProposalsOperationType::REVOKE,
            _ => ProposalsOperationType::APPEND,
        };

        let result = session
            .process_proposals(operation, proposals, Some(connected_users))
            .map_err(|e| DaveError::ProcessProposals(e.to_string()))?;

        debug!("DAVE: Processed MLS proposals");

        Ok(result.map(|cw| CommitWelcome {
            commit: cw.commit.to_vec(),
            welcome: cw.welcome.map(|w| w.to_vec()),
        }))
    }

    /// Handle binary op 29: MLS_ANNOUNCE_COMMIT_TRANSITION.
    /// Returns whether the commit applies; an ignored commit needs no transition.
    /// Fails if the commit adds a user missing from `recognized_users`.
    pub fn process_commit(
        &mut self,
        data: &[u8],
        recognized_users: &[u64],
    ) -> Result<bool, DaveError> {
        let Some(s) = &mut self.inner else {
            return Ok(false);
        };
        let applied = s
            .process_commit(data, Some(recognized_users))
            .map_err(|e| DaveError::ProcessCommit(e.to_string()))?;
        debug!("DAVE: MLS commit processed (applied: {applied})");
        Ok(applied)
    }

    /// Handle binary op 30: MLS_WELCOME. `recognized_users` must include our own user ID.
    pub fn process_welcome(
        &mut self,
        data: &[u8],
        recognized_users: &[u64],
    ) -> Result<bool, DaveError> {
        let Some(s) = &mut self.inner else {
            return Ok(false);
        };
        s.process_welcome(data, Some(recognized_users))
            .map_err(|e| DaveError::ProcessWelcome(e.to_string()))?;
        debug!("DAVE: MLS welcome processed");
        Ok(true)
    }

    /// Stage the media key for `transition_id`; transition 0 takes effect at once.
    pub fn prepare_transition(
        &mut self,
        transition_id: u16,
        protocol_version: u16,
    ) -> Result<(), DaveError> {
        if let Some(s) = &mut self.inner {
            s.prepare_transition(transition_id, protocol_version)
                .map_err(|e| DaveError::Transition(e.to_string()))?;
        }
        Ok(())
    }

    /// Switch to the media key staged for `transition_id` (op 22).
    pub fn execute_transition(&mut self, transition_id: u16) -> Result<(), DaveError> {
        if let Some(s) = &mut self.inner {
            s.execute_transition(transition_id)
                .map_err(|e| DaveError::Transition(e.to_string()))?;
        }
        Ok(())
    }

    /// The MLS user ID of this session.
    pub fn user_id(&self) -> u64 {
        self.user_id
    }

    /// Enable/disable passthrough mode (used during E2EE transitions).
    pub fn set_passthrough_mode(&mut self, enabled: bool, expiry_secs: Option<u32>) {
        if let Some(s) = &mut self.inner {
            s.set_passthrough_mode(enabled, expiry_secs);
        }
    }

    /// Encrypts Opus, refusing unready passthrough when E2EE is required.
    pub fn encrypt_opus(&mut self, packet: &[u8]) -> Result<Vec<u8>, DaveError> {
        self.check_e2ee()?;
        let group_ready = self.group_ready();
        match &mut self.inner {
            Some(s) if group_ready => {
                if !s.can_encrypt() {
                    return Err(DaveError::KeyPending);
                }
                let out = s
                    .encrypt_opus(packet)
                    .map_err(|e| DaveError::Encrypt(e.to_string()))?;
                Ok(out.into_owned())
            }
            _ => Ok(packet.to_vec()),
        }
    }

    /// Encrypts media, refusing unready passthrough when E2EE is required.
    pub fn encrypt(
        &mut self,
        media_type: MediaType,
        codec: Codec,
        packet: &[u8],
    ) -> Result<Vec<u8>, DaveError> {
        self.check_e2ee()?;
        let group_ready = self.group_ready();
        match &mut self.inner {
            Some(s) if group_ready => {
                if !s.can_encrypt() {
                    return Err(DaveError::KeyPending);
                }
                let out = s
                    .encrypt(media_type, codec, packet)
                    .map_err(|e| DaveError::Encrypt(e.to_string()))?;
                Ok(out.into_owned())
            }
            _ => Ok(packet.to_vec()),
        }
    }

    /// Decrypt an incoming media frame from `user_id`.
    /// Returns the original packet unchanged if the session is not ready.
    pub fn decrypt(
        &mut self,
        user_id: u64,
        media_type: MediaType,
        packet: &[u8],
    ) -> Result<Vec<u8>, DaveError> {
        match &mut self.inner {
            Some(s) if s.is_ready() => s
                .decrypt(user_id, media_type, packet)
                .map_err(|e| DaveError::Decrypt(e.to_string())),
            _ => Ok(packet.to_vec()),
        }
    }

    /// `daveReady`: a non-zero negotiated protocol version, a ready MLS group and a usable media key.
    pub fn is_ready(&self) -> bool {
        self.group_ready() && self.inner.as_ref().is_some_and(|s| s.can_encrypt())
    }

    /// davey 0.2 stays ready after a reinit; a rebuilt group with no key and no commit has no one to encrypt for.
    fn group_ready(&self) -> bool {
        self.protocol_version != 0
            && self.inner.as_ref().is_some_and(|s| {
                s.is_ready() && (s.can_encrypt() || s.status() == SessionStatus::ACTIVE)
            })
    }

    /// Switch the protocol version on transition without touching the MLS session.
    pub fn set_protocol_version(&mut self, protocol_version: u16) {
        self.protocol_version = protocol_version;
    }

    pub fn status(&self) -> Option<SessionStatus> {
        self.inner.as_ref().map(|s| s.status())
    }

    pub fn voice_privacy_code(&self) -> Option<&str> {
        self.inner.as_ref().and_then(|s| s.voice_privacy_code())
    }

    pub fn protocol_version(&self) -> u16 {
        self.protocol_version
    }
}
