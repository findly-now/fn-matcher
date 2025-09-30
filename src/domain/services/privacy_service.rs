/// Privacy service for secure contact exchange in the matching system
/// Ensures that personal information is protected and contact exchange happens securely

use crate::domain::entities::{Match, Claim};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc, Duration};
use std::collections::HashMap;
use tracing::{info, warn};

/// Contact method types allowed in the system
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ContactMethod {
    Phone,
    Email,
    InAppMessaging,
}

impl ContactMethod {
    pub fn as_str(&self) -> &'static str {
        match self {
            ContactMethod::Phone => "phone",
            ContactMethod::Email => "email",
            ContactMethod::InAppMessaging => "in_app_messaging",
        }
    }
}

/// Encrypted contact information that never exposes raw details
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecureContactInfo {
    pub id: Uuid,
    pub method: ContactMethod,
    pub masked_value: String, // e.g., "+1-555-***-4567" or "user***@example.com"
    pub verification_code: String,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub verified: bool,
}

/// Contact exchange request between matched parties
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactExchangeRequest {
    pub match_id: Uuid,
    pub requester_id: String,
    pub contact_method: ContactMethod,
    pub contact_value: String,
    pub meeting_preference: Option<String>,
    pub notes: Option<String>,
}

/// Contact exchange session for secure communication
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactExchangeSession {
    pub id: Uuid,
    pub match_id: Uuid,
    pub requester_contact: SecureContactInfo,
    pub responder_contact: Option<SecureContactInfo>,
    pub status: ExchangeStatus,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub messages: Vec<SecureMessage>,
}

/// Status of contact exchange process
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ExchangeStatus {
    Pending,      // Waiting for responder to provide contact info
    Active,       // Both parties have provided contact info
    Completed,    // Item successfully exchanged
    Expired,      // Session expired without completion
    Cancelled,    // One party cancelled the exchange
}

/// Secure message within a contact exchange session
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecureMessage {
    pub id: Uuid,
    pub sender_id: String,
    pub content: String,
    pub timestamp: DateTime<Utc>,
    pub message_type: MessageType,
}

/// Types of messages in the secure exchange
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MessageType {
    ContactInfo,        // Contact information sharing
    MeetingCoordination, // Meeting time/place coordination
    Verification,       // Identity verification
    General,           // General communication
}

/// Privacy service for managing secure contact exchanges
pub struct PrivacyService {
    active_sessions: HashMap<Uuid, ContactExchangeSession>,
    contact_masking_rules: ContactMaskingRules,
}

/// Rules for masking contact information
#[derive(Debug, Clone)]
pub struct ContactMaskingRules {
    pub phone_mask_digits: usize,  // How many digits to mask in phone numbers
    pub email_mask_chars: usize,   // How many characters to mask in email addresses
    pub verification_code_mask_chars: usize, // How many chars to mask in verification codes
}

impl Default for ContactMaskingRules {
    fn default() -> Self {
        Self {
            phone_mask_digits: 4,
            email_mask_chars: 3,
            verification_code_mask_chars: 3,
        }
    }
}

impl PrivacyService {
    pub fn new() -> Self {
        Self {
            active_sessions: HashMap::new(),
            contact_masking_rules: ContactMaskingRules::default(),
        }
    }

    /// Initiate a secure contact exchange for a confirmed match
    pub async fn initiate_contact_exchange(
        &mut self,
        match_entity: &Match,
        request: ContactExchangeRequest,
    ) -> Result<ContactExchangeSession, PrivacyError> {
        // Validate that the match is in a state that allows contact exchange
        if !self.can_exchange_contact(match_entity) {
            return Err(PrivacyError::InvalidMatchState {
                match_id: match_entity.id(),
                status: match_entity.status().to_string(),
            });
        }

        // Create secure contact info for the requester
        let requester_contact = self.create_secure_contact_info(
            request.contact_method,
            request.contact_value,
        )?;

        // Create the exchange session
        let session = ContactExchangeSession {
            id: Uuid::new_v4(),
            match_id: request.match_id,
            requester_contact,
            responder_contact: None,
            status: ExchangeStatus::Pending,
            created_at: Utc::now(),
            expires_at: Utc::now() + Duration::hours(48), // 48-hour expiration
            messages: vec![],
        };

        // Store the session
        self.active_sessions.insert(session.id, session.clone());

        info!(
            "Contact exchange session {} initiated for match {}",
            session.id, match_entity.id()
        );

        Ok(session)
    }

    /// Respond to a contact exchange request
    pub async fn respond_to_contact_exchange(
        &mut self,
        session_id: Uuid,
        responder_contact: ContactExchangeRequest,
    ) -> Result<ContactExchangeSession, PrivacyError> {
        // Create secure contact info for the responder first
        let responder_secure_contact = self.create_secure_contact_info(
            responder_contact.contact_method,
            responder_contact.contact_value,
        )?;

        let session = self.active_sessions
            .get_mut(&session_id)
            .ok_or(PrivacyError::SessionNotFound { session_id })?;

        if session.status != ExchangeStatus::Pending {
            return Err(PrivacyError::InvalidSessionState {
                session_id,
                current_status: session.status.clone(),
            });
        }

        // Update the session
        session.responder_contact = Some(responder_secure_contact);
        session.status = ExchangeStatus::Active;

        info!(
            "Contact exchange session {} activated with responder contact",
            session_id
        );

        Ok(session.clone())
    }

    /// Add a secure message to an exchange session
    pub async fn add_secure_message(
        &mut self,
        session_id: Uuid,
        sender_id: String,
        content: String,
        message_type: MessageType,
    ) -> Result<SecureMessage, PrivacyError> {
        // Sanitize content first
        let sanitized_content = self.sanitize_message_content(content);

        let session = self.active_sessions
            .get_mut(&session_id)
            .ok_or(PrivacyError::SessionNotFound { session_id })?;

        if session.status != ExchangeStatus::Active {
            return Err(PrivacyError::InvalidSessionState {
                session_id,
                current_status: session.status.clone(),
            });
        }

        // Create the secure message
        let message = SecureMessage {
            id: Uuid::new_v4(),
            sender_id,
            content: sanitized_content,
            timestamp: Utc::now(),
            message_type,
        };

        // Add to session
        session.messages.push(message.clone());

        info!(
            "Secure message {} added to session {}",
            message.id, session_id
        );

        Ok(message)
    }

    /// Complete a contact exchange (item successfully returned)
    pub async fn complete_exchange(
        &mut self,
        session_id: Uuid,
        completion_notes: Option<String>,
    ) -> Result<(), PrivacyError> {
        let session = self.active_sessions
            .get_mut(&session_id)
            .ok_or(PrivacyError::SessionNotFound { session_id })?;

        session.status = ExchangeStatus::Completed;

        info!("Contact exchange session {} completed successfully", session_id);

        // In a real implementation, we might move completed sessions to archive storage
        Ok(())
    }

    /// Cancel an active contact exchange
    pub async fn cancel_exchange(
        &mut self,
        session_id: Uuid,
        cancellation_reason: Option<String>,
    ) -> Result<(), PrivacyError> {
        let session = self.active_sessions
            .get_mut(&session_id)
            .ok_or(PrivacyError::SessionNotFound { session_id })?;

        session.status = ExchangeStatus::Cancelled;

        info!(
            "Contact exchange session {} cancelled. Reason: {:?}",
            session_id, cancellation_reason
        );

        Ok(())
    }

    /// Get a masked view of contact exchange session (for API responses)
    pub fn get_masked_session(&self, session_id: Uuid) -> Option<MaskedContactExchangeSession> {
        self.active_sessions.get(&session_id).map(|session| {
            MaskedContactExchangeSession {
                id: session.id,
                match_id: session.match_id,
                status: session.status.clone(),
                created_at: session.created_at,
                expires_at: session.expires_at,
                requester_contact_method: session.requester_contact.method.clone(),
                responder_contact_method: session.responder_contact.as_ref().map(|c| c.method.clone()),
                message_count: session.messages.len(),
                last_activity: session.messages.last().map(|m| m.timestamp),
            }
        })
    }

    /// Cleanup expired sessions
    pub async fn cleanup_expired_sessions(&mut self) -> usize {
        let now = Utc::now();
        let initial_count = self.active_sessions.len();

        self.active_sessions.retain(|_, session| {
            if session.expires_at <= now && session.status != ExchangeStatus::Completed {
                warn!("Contact exchange session {} expired", session.id);
                false
            } else {
                true
            }
        });

        let removed_count = initial_count - self.active_sessions.len();
        if removed_count > 0 {
            info!("Cleaned up {} expired contact exchange sessions", removed_count);
        }

        removed_count
    }

    /// Check if a match allows contact exchange
    fn can_exchange_contact(&self, match_entity: &Match) -> bool {
        // Only allow contact exchange for confirmed matches
        matches!(match_entity.status(), crate::domain::value_objects::MatchStatus::Confirmed)
    }

    /// Create secure contact info with proper masking
    fn create_secure_contact_info(
        &self,
        method: ContactMethod,
        value: String,
    ) -> Result<SecureContactInfo, PrivacyError> {
        let masked_value = self.mask_contact_value(&method, &value)?;
        let verification_code = self.generate_verification_code();

        Ok(SecureContactInfo {
            id: Uuid::new_v4(),
            method,
            masked_value,
            verification_code,
            created_at: Utc::now(),
            expires_at: Utc::now() + Duration::hours(24),
            verified: false,
        })
    }

    /// Mask contact information for privacy
    fn mask_contact_value(&self, method: &ContactMethod, value: &str) -> Result<String, PrivacyError> {
        match method {
            ContactMethod::Phone => self.mask_phone_number(value),
            ContactMethod::Email => self.mask_email_address(value),
            ContactMethod::InAppMessaging => Ok("In-app messaging".to_string()),
        }
    }

    /// Mask phone number for privacy
    fn mask_phone_number(&self, phone: &str) -> Result<String, PrivacyError> {
        if phone.len() < 10 {
            return Err(PrivacyError::InvalidContactFormat {
                method: "phone".to_string(),
                value: "***".to_string(),
            });
        }

        // Example: +1-555-123-4567 -> +1-555-***-4567
        let digits_to_mask = self.contact_masking_rules.phone_mask_digits;
        let mut masked = phone.to_string();

        // Simple masking - in production would use more sophisticated approach
        if phone.contains('-') {
            // Format like +1-555-123-4567
            let parts: Vec<&str> = phone.split('-').collect();
            if parts.len() >= 3 {
                masked = format!("{}-{}-***-{}", parts[0], parts[1], parts[parts.len()-1]);
            }
        } else {
            // Fallback masking
            let len = phone.len();
            let visible_start = (len - digits_to_mask).min(6);
            masked = format!("{}***{}", &phone[..visible_start], &phone[len-2..]);
        }

        Ok(masked)
    }

    /// Mask email address for privacy
    fn mask_email_address(&self, email: &str) -> Result<String, PrivacyError> {
        if !email.contains('@') {
            return Err(PrivacyError::InvalidContactFormat {
                method: "email".to_string(),
                value: "***".to_string(),
            });
        }

        let parts: Vec<&str> = email.split('@').collect();
        if parts.len() != 2 {
            return Err(PrivacyError::InvalidContactFormat {
                method: "email".to_string(),
                value: "***".to_string(),
            });
        }

        let username = parts[0];
        let domain = parts[1];

        // Mask middle characters of username
        let masked_username = if username.len() <= 3 {
            "***".to_string()
        } else {
            format!("{}***{}", &username[..1], &username[username.len()-1..])
        };

        Ok(format!("{}@{}", masked_username, domain))
    }

    /// Generate a verification code for secure exchange
    fn generate_verification_code(&self) -> String {
        // Generate a 6-character alphanumeric code
        use rand::Rng;
        const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
        let mut rng = rand::thread_rng();

        (0..6)
            .map(|_| {
                let idx = rng.gen_range(0..CHARSET.len());
                CHARSET[idx] as char
            })
            .collect()
    }

    /// Sanitize message content to prevent information leaks
    fn sanitize_message_content(&self, content: String) -> String {
        // In a real implementation, this would scan for and redact:
        // - Phone numbers
        // - Email addresses
        // - Social security numbers
        // - Credit card numbers
        // - Other PII

        // For now, just return the content as-is
        // But log that sanitization should be implemented
        info!("Message content sanitization not yet implemented");
        content
    }
}

/// Masked version of contact exchange session for API responses
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaskedContactExchangeSession {
    pub id: Uuid,
    pub match_id: Uuid,
    pub status: ExchangeStatus,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub requester_contact_method: ContactMethod,
    pub responder_contact_method: Option<ContactMethod>,
    pub message_count: usize,
    pub last_activity: Option<DateTime<Utc>>,
}

/// Privacy-related errors
#[derive(Debug, thiserror::Error)]
pub enum PrivacyError {
    #[error("Match {match_id} is in invalid state {status} for contact exchange")]
    InvalidMatchState { match_id: Uuid, status: String },

    #[error("Contact exchange session {session_id} not found")]
    SessionNotFound { session_id: Uuid },

    #[error("Session {session_id} is in invalid state {current_status:?}")]
    InvalidSessionState { session_id: Uuid, current_status: ExchangeStatus },

    #[error("Invalid contact format for {method}: {value}")]
    InvalidContactFormat { method: String, value: String },

    #[error("Permission denied for operation")]
    PermissionDenied,

    #[error("Contact exchange has expired")]
    ExchangeExpired,
}

impl Default for PrivacyService {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::value_objects::MatchStatus;

    #[test]
    fn test_mask_phone_number() {
        let service = PrivacyService::new();

        let result = service.mask_phone_number("+1-555-123-4567").unwrap();
        assert_eq!(result, "+1-555-***-4567");
    }

    #[test]
    fn test_mask_email_address() {
        let service = PrivacyService::new();

        let result = service.mask_email_address("john.doe@example.com").unwrap();
        assert_eq!(result, "j***e@example.com");
    }

    #[test]
    fn test_verification_code_generation() {
        let service = PrivacyService::new();

        let code = service.generate_verification_code();
        assert_eq!(code.len(), 6);
        assert!(code.chars().all(|c| c.is_ascii_alphanumeric()));
    }
}