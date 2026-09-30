use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use anyhow::{Result, ensure};
use serde::Deserialize;

use super::{
    Dockur,
    filesystem::{lock, read_json},
};

mod jobs;
mod setup;
mod transfers;

#[derive(Deserialize)]
struct Heartbeat {
    session: String,
    #[serde(default)]
    instance: String,
    #[serde(default)]
    uptime_ms: u64,
    protocol: u32,
    elevated: bool,
}

impl Heartbeat {
    fn read(control: &Path, elevated: bool) -> Result<Option<Self>> {
        let path = control.join(if elevated {
            "heartbeat-admin.json"
        } else {
            "heartbeat-user.json"
        });
        let Ok(metadata) = path.metadata() else {
            return Ok(None);
        };
        if SystemTime::now()
            .duration_since(metadata.modified()?)
            .unwrap_or(Duration::MAX)
            > Duration::from_secs(5)
        {
            return Ok(None);
        }
        let heartbeat: Self = read_json(&path)?;
        ensure!(
            heartbeat.protocol == 3,
            "guest helper is outdated; run `guest-setup` and its printed installer, then restart Windows"
        );
        Ok(Some(heartbeat))
    }
}

impl Dockur {
    fn control(&self) -> Result<PathBuf> {
        Ok(self.state_path(&self.current()?).join("shared/.winvm"))
    }

    pub(super) fn is_ready(&self, elevated: bool) -> Result<bool> {
        let control = self.control()?;
        let Some(heartbeat) = Heartbeat::read(&control, elevated)? else {
            return Ok(false);
        };
        Ok(heartbeat.elevated == elevated
            && heartbeat.session == fs::read_to_string(control.join("session"))?)
    }

    pub(super) fn connect_share(&self) -> Result<bool> {
        let _lock = lock(&self.config.home)?;
        // Dockur generates this configuration when Samba starts. Host writes bypass Samba's
        // leases, so control files require uncached access; links must stay inside the share.
        let script = r"test -s /var/run/samba/smbd.pid || exit 0
if ! grep -q 'winvm-rs control' /etc/samba/smb.conf; then
cat >> /etc/samba/smb.conf <<'CONFIG'

[global]
# winvm-rs control
server min protocol = SMB2_02
follow symlinks = no
wide links = no
smb2 leases = no
oplocks = no
CONFIG
smbcontrol smbd reload-config || exit 1
smbcontrol smbd close-share Data || exit 1
fi
printf ready
";
        Ok(Self::docker(&[
            "exec".into(),
            self.config.settings.container.clone(),
            "sh".into(),
            "-c".into(),
            script.into(),
        ])?
        .trim()
            == "ready")
    }
}
