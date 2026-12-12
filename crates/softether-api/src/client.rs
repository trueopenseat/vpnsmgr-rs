use crate::ApiError;
use serde::{Serialize, de::DeserializeOwned};

#[derive(Debug, Clone)]
pub struct ClientConfig;

#[derive(Clone)]
pub struct Client;

impl Client {
    pub async fn call<P: Serialize, R: DeserializeOwned>(
        &self,
        _method: &str,
        _params: &P,
    ) -> Result<R, ApiError> {
        unimplemented!()
    }
}
