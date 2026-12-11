//! Yandex Music OAuth Device Flow used by the desktop Electron client.
//! The caller owns persistence of the returned tokens (prefer OS credential storage).

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

const OAUTH_BASE: &str = "https://oauth.yandex.ru";
const CLIENT_ID: &str = "23cabbbdc6cd418abb4b39c32c41195d";
const CLIENT_SECRET: &str = "53bc75238f0c4d08a118e51fe9203300";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceAuthorization {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DevicePoll {
    Pending {
        interval: u64,
    },
    Authorized {
        access_token: String,
        refresh_token: Option<String>,
        expires_in: u64,
    },
    Denied,
    Expired,
}

#[derive(Clone)]
pub struct YandexOAuth {
    http: reqwest::blocking::Client,
}

impl YandexOAuth {
    pub fn new() -> Result<Self> {
        Ok(Self {
            http: reqwest::blocking::Client::builder()
                .user_agent("PlaylistPlayer/1.7")
                .connect_timeout(std::time::Duration::from_secs(15))
                .timeout(std::time::Duration::from_secs(30))
                .redirect(reqwest::redirect::Policy::limited(5))
                .build()?,
        })
    }

    pub fn begin_device_authorization(&self, device_name: &str) -> Result<DeviceAuthorization> {
        let device_id = uuid::Uuid::new_v4().simple().to_string()[..10].to_owned();
        let response = self
            .http
            .post(format!("{OAUTH_BASE}/device/code"))
            .form(&[
                ("client_id", CLIENT_ID),
                ("device_id", device_id.as_str()),
                ("device_name", device_name),
            ])
            .send()
            .context("Не удалось начать авторизацию Яндекс ID")?;
        if !response.status().is_success() {
            bail!("Яндекс OAuth вернул HTTP {}", response.status());
        }
        let value: serde_json::Value = response.json()?;
        let verification_url = value
            .get("verification_url_complete")
            .or_else(|| value.get("verification_url"))
            .and_then(serde_json::Value::as_str)
            .context("Яндекс OAuth не вернул ссылку подтверждения")?;
        Ok(DeviceAuthorization {
            device_code: value
                .get("device_code")
                .and_then(serde_json::Value::as_str)
                .context("Яндекс OAuth не вернул device_code")?
                .to_owned(),
            user_code: value
                .get("user_code")
                .and_then(serde_json::Value::as_str)
                .context("Яндекс OAuth не вернул user_code")?
                .to_owned(),
            verification_url: verification_url.to_owned(),
            expires_in: value
                .get("expires_in")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(600),
            interval: value
                .get("interval")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(5)
                .max(2),
        })
    }

    pub fn poll_device_authorization(
        &self,
        authorization: &DeviceAuthorization,
    ) -> Result<DevicePoll> {
        let response = self
            .http
            .post(format!("{OAUTH_BASE}/token"))
            .form(&[
                ("grant_type", "device_code"),
                ("code", authorization.device_code.as_str()),
                ("client_id", CLIENT_ID),
                ("client_secret", CLIENT_SECRET),
            ])
            .send()
            .context("Не удалось проверить авторизацию Яндекс ID")?;
        let status = response.status();
        let value: serde_json::Value = response.json().unwrap_or_default();
        if status.is_success() {
            let access_token = value
                .get("access_token")
                .and_then(serde_json::Value::as_str)
                .context("Яндекс OAuth не вернул access_token")?
                .to_owned();
            return Ok(DevicePoll::Authorized {
                access_token,
                refresh_token: value
                    .get("refresh_token")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned),
                expires_in: value
                    .get("expires_in")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0),
            });
        }
        match value
            .get("error")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
        {
            "authorization_pending" => Ok(DevicePoll::Pending {
                interval: authorization.interval,
            }),
            "slow_down" => Ok(DevicePoll::Pending {
                interval: authorization.interval.saturating_add(5),
            }),
            "access_denied" => Ok(DevicePoll::Denied),
            "expired_token" => Ok(DevicePoll::Expired),
            error => bail!(
                "Яндекс OAuth отклонил запрос: {}",
                if error.is_empty() {
                    status.as_str()
                } else {
                    error
                }
            ),
        }
    }

    pub fn refresh(&self, refresh_token: &str) -> Result<(String, Option<String>, u64)> {
        if refresh_token.trim().is_empty() {
            bail!("Отсутствует refresh token Яндекс ID");
        }
        let response = self
            .http
            .post(format!("{OAUTH_BASE}/token"))
            .form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
                ("client_id", CLIENT_ID),
                ("client_secret", CLIENT_SECRET),
            ])
            .send()
            .context("Не удалось обновить токен Яндекс ID")?;
        if !response.status().is_success() {
            bail!("Яндекс OAuth не обновил токен (HTTP {})", response.status());
        }
        let value: serde_json::Value = response.json()?;
        let access = value
            .get("access_token")
            .and_then(serde_json::Value::as_str)
            .context("Яндекс OAuth не вернул новый access_token")?
            .to_owned();
        let refresh = value
            .get("refresh_token")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        let expires = value
            .get("expires_in")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        Ok((access, refresh, expires))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_authorization_has_safe_defaults_for_polling() {
        let authorization = DeviceAuthorization {
            device_code: "device".into(),
            user_code: "ABCD-EFGH".into(),
            verification_url: "https://ya.ru/device".into(),
            expires_in: 600,
            interval: 5,
        };
        assert_eq!(authorization.interval.max(2), 5);
        assert!(authorization.verification_url.starts_with("https://"));
    }

    #[test]
    fn polling_states_are_distinct() {
        assert_ne!(DevicePoll::Denied, DevicePoll::Expired);
        assert_eq!(
            DevicePoll::Pending { interval: 10 },
            DevicePoll::Pending { interval: 10 }
        );
    }
}
