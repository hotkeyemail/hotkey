use serde::de::DeserializeOwned;
use serde_json::Value;

pub trait Task {
    type Output: DeserializeOwned + Send;

    const ID: &'static str;
    const VERSION: u32;

    fn instructions() -> &'static str;

    fn schema() -> Value;

    fn accepts(_output: &Self::Output, _input: &str) -> bool {
        true
    }
}
