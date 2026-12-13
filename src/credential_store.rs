//! Secure storage for provider credentials.
//!
//! On Windows, secrets are stored in the user's Windows Credential Manager.
//! No token is written to application JSON, logs, or the library database.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

const SERVICE: &str = "PlaylistPlayer";
const YANDEX_ACCOUNT: &str = "yandex-music";
const SPOTIFY_ACCOUNT: &str = "spotify";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct YandexTokens {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_at: Option<u64>,
}

impl YandexTokens {
    pub fn validate(&self) -> Result<()> {
        if self.access_token.trim().is_empty() {
            bail!("Пустой токен Яндекс Музыки");
        }
        Ok(())
    }
}

/// Spotify credentials and OAuth state are stored as one protected OS credential.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpotifyTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<u64>,
    pub client_id: String,
}

impl SpotifyTokens {
    pub fn validate(&self) -> Result<()> {
        if self.access_token.trim().is_empty() {
            bail!("Пустой токен Spotify");
        }
        if self.client_id.trim().is_empty() {
            bail!("Не указан Spotify Client ID");
        }
        Ok(())
    }
}

pub fn store_yandex_tokens(tokens: &YandexTokens) -> Result<()> {
    tokens.validate()?;
    store_secret(YANDEX_ACCOUNT, &serde_json::to_string(tokens)?)
}

pub fn load_yandex_tokens() -> Result<Option<YandexTokens>> {
    let Some(payload) = load_secret(YANDEX_ACCOUNT)? else {
        return Ok(None);
    };
    let tokens: YandexTokens =
        serde_json::from_str(&payload).context("Повреждены сохранённые учётные данные Яндекса")?;
    tokens.validate()?;
    Ok(Some(tokens))
}

pub fn clear_yandex_tokens() -> Result<()> {
    clear_secret(YANDEX_ACCOUNT)
}

pub fn store_spotify_tokens(tokens: &SpotifyTokens) -> Result<()> {
    tokens.validate()?;
    store_secret(SPOTIFY_ACCOUNT, &serde_json::to_string(tokens)?)
}

pub fn load_spotify_tokens() -> Result<Option<SpotifyTokens>> {
    let Some(payload) = load_secret(SPOTIFY_ACCOUNT)? else {
        return Ok(None);
    };
    let tokens: SpotifyTokens =
        serde_json::from_str(&payload).context("Повреждены сохранённые учётные данные Spotify")?;
    tokens.validate()?;
    Ok(Some(tokens))
}

pub fn clear_spotify_tokens() -> Result<()> {
    clear_secret(SPOTIFY_ACCOUNT)
}

#[cfg(target_os = "windows")]
fn store_secret(account: &str, secret: &str) -> Result<()> {
    keyring::Entry::new(SERVICE, account)
        .context("Не удалось открыть Windows Credential Manager")?
        .set_password(secret)
        .context("Не удалось сохранить токен в Windows Credential Manager")
}

#[cfg(not(target_os = "windows"))]
fn store_secret(_account: &str, _secret: &str) -> Result<()> {
    bail!("Безопасное хранилище токенов доступно в Windows-сборке приложения")
}

#[cfg(target_os = "windows")]
fn load_secret(account: &str) -> Result<Option<String>> {
    match keyring::Entry::new(SERVICE, account)
        .context("Не удалось открыть Windows Credential Manager")?
        .get_password()
    {
        Ok(secret) => Ok(Some(secret)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(error).context("Не удалось прочитать Windows Credential Manager"),
    }
}

#[cfg(not(target_os = "windows"))]
fn load_secret(_account: &str) -> Result<Option<String>> {
    Ok(None)
}

#[cfg(target_os = "windows")]
fn clear_secret(account: &str) -> Result<()> {
    match keyring::Entry::new(SERVICE, account)
        .context("Не удалось открыть Windows Credential Manager")?
        .delete_credential()
    {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(error).context("Не удалось удалить токен из Windows Credential Manager"),
    }
}

#[cfg(not(target_os = "windows"))]
fn clear_secret(_account: &str) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_validation_rejects_empty_access_token() {
        assert!(YandexTokens::default().validate().is_err());
        assert!(SpotifyTokens::default().validate().is_err());
    }

    #[test]
    fn token_payload_round_trips_without_losing_refresh_token() {
        let tokens = YandexTokens {
            access_token: "access".into(),
            refresh_token: Some("refresh".into()),
            expires_at: Some(1_900_000_000),
        };
        let encoded = serde_json::to_string(&tokens).unwrap();
        let decoded: YandexTokens = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, tokens);
    }

    #[test]
    fn spotify_tokens_require_client_id_and_round_trip() {
        let tokens = SpotifyTokens {
            access_token: "access".into(),
            refresh_token: Some("refresh".into()),
            expires_at: Some(1_900_000_000),
            client_id: "client".into(),
        };
        tokens.validate().unwrap();
        let encoded = serde_json::to_string(&tokens).unwrap();
        assert_eq!(
            serde_json::from_str::<SpotifyTokens>(&encoded).unwrap(),
            tokens
        );
        assert!(SpotifyTokens {
            client_id: String::new(),
            ..tokens
        }
        .validate()
        .is_err());
    }
}
