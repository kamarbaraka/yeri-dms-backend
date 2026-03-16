use axum::{
    extract::{FromRequest, Request},
    http::StatusCode,
    Json,
};
use axum_valid::Valid;
use serde::de::DeserializeOwned;
use validator::Validate;

use crate::domain::errors::api_error::ErrorResponse;

pub struct ValidatedJson<T>(pub T);

impl<S, T> FromRequest<S> for ValidatedJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate,
{
    type Rejection = (StatusCode, Json<ErrorResponse>);

    fn from_request(
        req: Request,
        state: &S,
    ) -> impl std::future::Future<Output = Result<Self, Self::Rejection>> + Send {
        async move {
            let Valid(Json(value)) = Valid::<Json<T>>::from_request(req, state)
                .await
                .map_err(|_| ErrorResponse::validation("Invalid request payload"))?;

            Ok(Self(value))
        }
    }
}
