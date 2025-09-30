use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum RepositoryError {
    #[error("Database connection failed: {message}")]
    ConnectionFailed { message: String },

    #[error("Entity not found: {entity_type} with id {id}")]
    NotFound { entity_type: String, id: String },

    #[error("Database constraint violation: {constraint}")]
    ConstraintViolation { constraint: String },

    #[error("Serialization error: {message}")]
    SerializationError { message: String },

    #[error("Invalid data format: {field} - {message}")]
    InvalidDataFormat { field: String, message: String },

    #[error("Database operation failed: {operation} - {message}")]
    OperationFailed { operation: String, message: String },

    #[error("Transaction failed: {message}")]
    TransactionFailed { message: String },

    #[error("Concurrent modification detected for {entity_type} with id {id}")]
    ConcurrentModification { entity_type: String, id: String },

    #[error("Database query timeout")]
    QueryTimeout,

    #[error("Internal database error: {message}")]
    Internal { message: String },
}

impl RepositoryError {
    pub fn not_found(entity_type: &str, id: &str) -> Self {
        Self::NotFound {
            entity_type: entity_type.to_string(),
            id: id.to_string(),
        }
    }

    pub fn not_found_uuid(entity_type: &str, id: Uuid) -> Self {
        Self::NotFound {
            entity_type: entity_type.to_string(),
            id: id.to_string(),
        }
    }

    pub fn operation_failed(operation: &str, message: String) -> Self {
        Self::OperationFailed {
            operation: operation.to_string(),
            message,
        }
    }

    pub fn serialization_error(message: String) -> Self {
        Self::SerializationError { message }
    }

    pub fn invalid_data(field: &str, message: String) -> Self {
        Self::InvalidDataFormat {
            field: field.to_string(),
            message,
        }
    }

    pub fn from_sqlx_error(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::RowNotFound => Self::NotFound {
                entity_type: "unknown".to_string(),
                id: "unknown".to_string(),
            },
            sqlx::Error::Database(db_err) => {
                if let Some(constraint) = db_err.constraint() {
                    Self::ConstraintViolation {
                        constraint: constraint.to_string(),
                    }
                } else {
                    Self::Internal {
                        message: db_err.to_string(),
                    }
                }
            }
            sqlx::Error::PoolTimedOut => Self::QueryTimeout,
            sqlx::Error::Io(_) => Self::ConnectionFailed {
                message: error.to_string(),
            },
            _ => Self::Internal {
                message: error.to_string(),
            },
        }
    }
}

impl From<sqlx::Error> for RepositoryError {
    fn from(error: sqlx::Error) -> Self {
        Self::from_sqlx_error(error)
    }
}

impl From<serde_json::Error> for RepositoryError {
    fn from(error: serde_json::Error) -> Self {
        Self::SerializationError {
            message: error.to_string(),
        }
    }
}

impl From<uuid::Error> for RepositoryError {
    fn from(error: uuid::Error) -> Self {
        Self::InvalidDataFormat {
            field: "uuid".to_string(),
            message: error.to_string(),
        }
    }
}

impl From<String> for RepositoryError {
    fn from(error: String) -> Self {
        Self::Internal { message: error }
    }
}

#[derive(Debug, Error)]
pub enum DomainError {
    #[error("Repository error: {0}")]
    Repository(#[from] RepositoryError),

    #[error("Match error: {0}")]
    Match(#[from] crate::domain::entities::MatchError),

    #[error("Claim error: {0}")]
    Claim(#[from] crate::domain::entities::ClaimError),

    #[error("Validation error: {field} - {message}")]
    Validation { field: String, message: String },

    #[error("Business rule violation: {rule}")]
    BusinessRuleViolation { rule: String },

    #[error("Unauthorized operation: {operation}")]
    Unauthorized { operation: String },

    #[error("Resource conflict: {resource} - {message}")]
    Conflict { resource: String, message: String },

    #[error("External service error: {service} - {message}")]
    ExternalService { service: String, message: String },
}

impl DomainError {
    pub fn validation(field: &str, message: String) -> Self {
        Self::Validation {
            field: field.to_string(),
            message,
        }
    }

    pub fn business_rule(rule: &str) -> Self {
        Self::BusinessRuleViolation {
            rule: rule.to_string(),
        }
    }

    pub fn unauthorized(operation: &str) -> Self {
        Self::Unauthorized {
            operation: operation.to_string(),
        }
    }

    pub fn conflict(resource: &str, message: String) -> Self {
        Self::Conflict {
            resource: resource.to_string(),
            message,
        }
    }

    pub fn external_service(service: &str, message: String) -> Self {
        Self::ExternalService {
            service: service.to_string(),
            message,
        }
    }
}