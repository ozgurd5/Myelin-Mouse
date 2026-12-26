//! Notifications of Windows, through its own interface. Windows looks up the program's name in the Start menu, where one
//! that somebody built has no entry; `windows::name_notifier` gives it instead.

use windows::core::{Result, HSTRING};
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

pub fn show(app_id: &str, title: &str, body: &str) -> Result<()> {
    let toast = ToastNotification::CreateToastNotification(&content(title, body)?)?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?.Show(&toast)
}

/// Two texts. They are put in as texts, so no sign in them is taken for markup.
fn content(title: &str, body: &str) -> Result<XmlDocument> {
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(
        "<toast><visual><binding template=\"ToastGeneric\"><text/><text/></binding></visual></toast>",
    ))?;
    let places = xml.GetElementsByTagName(&HSTRING::from("text"))?;
    for (n, text) in [title, body].into_iter().enumerate() {
        let text = xml.CreateTextNode(&HSTRING::from(text))?;
        places.Item(u32::try_from(n).unwrap_or_default())?.AppendChild(&text)?;
    }
    Ok(xml)
}

#[cfg(test)]
mod tests {
    /// Only made, never shown: a test shows nothing to the person at the computer.
    #[test]
    fn a_notification_holds_its_texts_as_they_are() {
        let content = super::content("Battery < 15%", "Ölçü & \"more\"").expect("made");
        let xml = content.GetXml().expect("read").to_string();
        assert!(xml.contains("<text>Battery &lt; 15%</text><text>Ölçü &amp; \"more\"</text>"), "{xml}");
    }
}
