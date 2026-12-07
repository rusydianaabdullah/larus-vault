use lettre::{
    message::{header::ContentType, Mailbox},
    transport::smtp::authentication::Credentials,
    Message, SmtpTransport, Transport,
};

use crate::App;

impl App {
    /// Sends in the background; failures are logged, never shown to the requester.
    pub fn send_mail(&self, to: String, subject: String, body: String) {
        let c = &self.cfg;
        let (host, port, user, pass, from, security) =
            (c.smtp_host.clone(), c.smtp_port, c.smtp_user.clone(), c.smtp_pass.clone(), c.smtp_from.clone(), c.smtp_security.clone());
        std::thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                if host.is_empty() {
                    return Err("SMTP_HOST not configured".into());
                }
                let msg = Message::builder()
                    .from(from.parse::<Mailbox>().map_err(|e| format!("SMTP_FROM: {e}"))?)
                    .to(to.parse::<Mailbox>().map_err(|e| format!("recipient: {e}"))?)
                    .subject(subject)
                    .header(ContentType::TEXT_PLAIN)
                    .body(body)
                    .map_err(|e| e.to_string())?;
                let builder = match security.as_str() {
                    "tls" => SmtpTransport::relay(&host),
                    "none" => Ok(SmtpTransport::builder_dangerous(&host)),
                    _ => SmtpTransport::starttls_relay(&host),
                }
                .map_err(|e| e.to_string())?
                .port(port)
                .timeout(Some(std::time::Duration::from_secs(20)));
                let builder = if user.is_empty() { builder } else { builder.credentials(Credentials::new(user, pass)) };
                builder.build().send(&msg).map(|_| ()).map_err(|e| e.to_string())
            })();
            if let Err(e) = result {
                eprintln!("mail to {to} failed: {e}");
            }
        });
    }
}
