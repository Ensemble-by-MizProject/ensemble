use base64::{engine::general_purpose::STANDARD, Engine};
use ensemble_html::Ao3HtmlSanitizer;
use serde::Serialize;
use std::{process::Stdio, sync::OnceLock, time::Duration};
use tokio::{process::Command, sync::Mutex};

const BASE_CSS: &str = include_str!("../../../src/styles/ao3-preview.css");

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewCapture {
    pub chapter_id: String,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub theme: String,
    pub png: String,
}

type Publish = Box<dyn Fn(&PreviewCapture) -> Result<(), String> + Send + Sync>;

#[derive(Default)]
pub struct PreviewRenderer {
    browser: OnceLock<Box<dyn Fn() -> Option<String> + Send + Sync>>,
    publish: OnceLock<Publish>,
    pub(crate) busy: Mutex<()>,
}

impl PreviewRenderer {
    pub fn configure(
        &self,
        browser: impl Fn() -> Option<String> + Send + Sync + 'static,
        publish: impl Fn(&PreviewCapture) -> Result<(), String> + Send + Sync + 'static,
    ) {
        self.browser.get_or_init(|| Box::new(browser));
        self.publish.get_or_init(|| Box::new(publish));
    }

    pub(crate) fn publish(&self, shot: &PreviewCapture) -> Result<(), String> {
        self.publish.get().ok_or("Preview viewer unavailable.")?(shot)
    }

    pub(crate) async fn render(
        &self,
        shot: &PreviewCapture,
        html: &str,
        css: &str,
    ) -> Result<String, String> {
        let browser = self
            .browser
            .get()
            .and_then(|resolve| resolve())
            .ok_or("Set a Chromium browser path in Ensemble Settings to capture previews.")?;
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let dir = builder
            .prefix("ensemble-preview-")
            .tempdir()
            .map_err(|_| "Cannot create a private preview folder.")?;
        let page = dir.path().join("chapter.html");
        let png = dir.path().join("capture.png");
        let url = url::Url::from_file_path(&page).map_err(|_| "Invalid preview folder.")?;
        let title = crate::workspace::escape_html_attr(&shot.title);
        let body = Ao3HtmlSanitizer::sanitize(html);
        // Prevent a work skin from closing the raw-text style element.
        let skin = css.replace("</", "\\3c /");
        let theme = &shot.theme;
        let document = format!(
            r#"<!doctype html><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<style>html,body,main{{height:100%;margin:0}}</style>
<main><template shadowrootmode="open"><style>{BASE_CSS}</style><style>{skin}</style>
<div id="ao3-preview-surface" data-ao3-preview="{theme}"><div id="workskin"><h2 id="chapter-title">{title}</h2><div id="chapter-content">{body}</div></div></div>
</template></main>"#
        );
        tokio::fs::write(&page, document)
            .await
            .map_err(|_| "Cannot prepare preview.")?;
        let mut cmd = Command::new(browser);
        cmd.kill_on_drop(true)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .args([
                "--headless",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-extensions",
                "--disable-background-networking",
                "--disable-component-update",
                "--disable-sync",
                "--hide-scrollbars",
                "--force-device-scale-factor=1",
                "--host-resolver-rules=MAP * ~NOTFOUND",
            ])
            .arg(format!(
                "--user-data-dir={}",
                dir.path().join("profile").display()
            ))
            .arg(format!("--window-size={},{}", shot.width, shot.height))
            .arg(format!("--screenshot={}", png.display()))
            .arg(url.as_str());
        let status = tokio::time::timeout(Duration::from_secs(20), cmd.status())
            .await
            .map_err(|_| "Preview timed out. Try a smaller viewport.")?
            .map_err(|_| "Could not launch Chromium. Check the browser path in Settings.")?;
        if !status.success() {
            return Err("Headless browser failed to render the chapter.".into());
        }
        let bytes = tokio::fs::read(png)
            .await
            .map_err(|_| "Browser returned no preview.")?;
        if bytes.len() > 5 * 1024 * 1024
            || !bytes.starts_with(b"\x89PNG\r\n\x1a\n")
            || bytes.get(16..20) != Some(&shot.width.to_be_bytes())
            || bytes.get(20..24) != Some(&shot.height.to_be_bytes())
        {
            return Err("Invalid or oversized screenshot. Try a smaller viewport.".into());
        }
        Ok(STANDARD.encode(bytes))
    }
}
