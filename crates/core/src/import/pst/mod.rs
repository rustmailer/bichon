// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

//! Outlook `.pst` import: read the file with `craft-pst`, rebuild each mail
//! item as an RFC 5322 message (transport headers, code pages, compressed RTF,
//! attachments and attached messages) and feed it into the archive.
//!
//! Only mail folders (under *Top of Personal Folders*) and mail items are
//! imported. Calendar, contacts, tasks, notes, journal entries and unsent
//! drafts are skipped rather than turned into mail.

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use craft_mime::{Boundaries, Entity, File as MimeFile, Mailbox};
use craft_pst::{
    AttachmentContent, FolderKind, Limits, Message, MessageRef, Nid, PropValue,
    Properties, Pst, RecipientKind,
};

use crate::error::{code::ErrorCode, BichonResult};
use crate::raise_error;

use super::{resolve_mailbox_by_account_id, FailedItemDetail};
use crate::envelope::extractor::{extract_envelope_from_eml, ExtractOutcome};

type Reader = Pst<BufReader<File>>;

/// Maximum size of one rebuilt message (headers + body + attachments) and of
/// one attachment property read into memory.
const MAX_MESSAGE_BYTES: usize = 100 * 1024 * 1024;

/// Maximum nesting depth of attached messages.
const MAX_ATTACHED_MESSAGE_DEPTH: usize = 8;

/// Property ids from [MS-OXPROPS].
mod prop {
    pub const SUBJECT: u16 = 0x0037;
    pub const CLIENT_SUBMIT_TIME: u16 = 0x0039;
    pub const SENT_REPRESENTING_NAME: u16 = 0x0042;
    pub const SENT_REPRESENTING_EMAIL: u16 = 0x0065;
    pub const TRANSPORT_HEADERS: u16 = 0x007D;
    pub const SENDER_NAME: u16 = 0x0C1A;
    pub const SENDER_EMAIL: u16 = 0x0C1F;
    pub const DELIVERY_TIME: u16 = 0x0E06;
    pub const MESSAGE_FLAGS: u16 = 0x0E07;
    pub const BODY: u16 = 0x1000;
    pub const RTF_COMPRESSED: u16 = 0x1009;
    pub const BODY_HTML: u16 = 0x1013;
    pub const MESSAGE_ID: u16 = 0x1035;
    pub const REFERENCES: u16 = 0x1039;
    pub const IN_REPLY_TO: u16 = 0x1042;
    pub const INTERNET_CODEPAGE: u16 = 0x3FDE;
    pub const MESSAGE_CODEPAGE: u16 = 0x3FFD;
    pub const SENDER_SMTP: u16 = 0x5D01;
    pub const SENT_REPRESENTING_SMTP: u16 = 0x5D02;
    pub const ATTACHMENT_HIDDEN: u16 = 0x7FFE;
}

const MSGFLAG_UNSENT: i64 = 0x08;

/// A mail folder selected for import.
#[derive(Debug, Clone)]
pub struct PstFolder {
    /// Folder path below the mailbox root, e.g. `Inbox` or `Inbox/Projects`.
    pub name: String,
    /// Node id of the folder in the PST file.
    pub nid: u32,
}

/// One item read from a folder.
pub enum PstItem {
    /// A rebuilt RFC 5322 message.
    Message(Vec<u8>),
    /// The item was recognised as mail but could not be rebuilt.
    Unreadable(String),
}

/// An opened PST file together with its mail folders.
pub struct PstDocument {
    pst: Reader,
    folders: Vec<PstFolder>,
}

/// Whether an item class is mail (as opposed to appointments, contacts,
/// tasks, notes or journal entries).
fn is_mail_class(class: Option<&str>) -> bool {
    let Some(class) = class else { return true };
    let c = class.to_ascii_lowercase();
    let family = |p: &str| c == p || c.starts_with(&format!("{p}."));
    family("ipm.note")
        || family("ipm.schedule.meeting")
        || family("ipm.post")
        || c == "ipm"
        || c.starts_with("report.")
}

fn open_reader(path: &Path) -> BichonResult<Reader> {
    let file = File::open(path).map_err(|e| {
        raise_error!(
            format!("Failed to open PST file: {e}"),
            ErrorCode::InvalidParameter
        )
    })?;
    let limits = Limits {
        max_attachment_bytes: MAX_MESSAGE_BYTES as u64,
        ..Limits::default()
    };
    let pst = Pst::open_with(BufReader::with_capacity(64 * 1024, file), limits).map_err(|e| {
        raise_error!(
            format!("Not an Outlook data file this importer can read: {e}"),
            ErrorCode::InvalidParameter
        )
    })?;
    if pst.password_required() {
        return Err(raise_error!(
            "This Outlook data file (.pst) is password protected. Remove the password in Outlook and try again."
                .into(),
            ErrorCode::InvalidParameter
        ));
    }
    Ok(pst)
}

fn collect_mail_folders(pst: &mut Reader) -> BichonResult<Vec<PstFolder>> {
    let store = pst.store().map_err(|e| {
        raise_error!(
            format!("The PST file's store cannot be read: {e}"),
            ErrorCode::InvalidParameter
        )
    })?;
    let tree = pst.walk_folders().map_err(|e| {
        raise_error!(
            format!("The PST file's folders cannot be read: {e}"),
            ErrorCode::InvalidParameter
        )
    })?;
    let names: HashMap<u32, (String, Option<u32>)> = tree
        .folders
        .iter()
        .map(|f| {
            (
                f.folder.id.0,
                (f.folder.name.clone(), f.folder.parent.map(|p| p.0)),
            )
        })
        .collect();
    let top = store.ipm_subtree.map(|n| n.0);
    let mut folders = Vec::new();
    for entry in &tree.folders {
        let f = &entry.folder;
        if !entry.in_ipm_subtree || Some(f.id.0) == top || f.kind != FolderKind::Mail {
            continue;
        }
        let mut path = Vec::new();
        let mut at = Some(f.id.0);
        let mut hops = 0;
        while let Some(id) = at.filter(|id| Some(*id) != top) {
            let Some((name, parent)) = names.get(&id) else {
                break;
            };
            let clean: String = name
                .replace('/', "_")
                .chars()
                .filter(|c| !c.is_control())
                .collect();
            path.push(if clean.trim().is_empty() {
                "_".to_string()
            } else {
                clean.trim().to_string()
            });
            at = *parent;
            hops += 1;
            if hops > 64 {
                break;
            }
        }
        path.reverse();
        let name = if path.is_empty() {
            "_".to_string()
        } else {
            path.join("/")
        };
        folders.push(PstFolder { name, nid: f.id.0 });
    }
    Ok(folders)
}

impl PstDocument {
    pub fn open(path: &Path) -> BichonResult<Self> {
        let mut pst = open_reader(path)?;
        let folders = collect_mail_folders(&mut pst)?;
        if folders.is_empty() {
            return Err(raise_error!(
                "The Outlook data file has no mail folders to import.".into(),
                ErrorCode::InvalidParameter
            ));
        }
        Ok(Self { pst, folders })
    }

    pub fn folders(&self) -> &[PstFolder] {
        &self.folders
    }

    /// Read one folder and pass each mail item to `emit`; returning `false`
    /// stops the walk. Non-mail items and unsent drafts are skipped silently.
    pub fn read_folder(
        &mut self,
        folder_index: usize,
        emit: &mut dyn FnMut(PstItem) -> bool,
    ) -> BichonResult<()> {
        let Some(folder) = self.folders.get(folder_index) else {
            return Err(raise_error!(
                format!("PST folder index {folder_index} is out of range").into(),
                ErrorCode::InvalidParameter
            ));
        };
        let nid = folder.nid;
        let list = match self.pst.items(Nid(nid)) {
            Ok(l) => l,
            Err(e) => {
                emit(PstItem::Unreadable(format!(
                    "this folder could not be listed: {e}"
                )));
                return Ok(());
            }
        };
        for summary in list.items.iter() {
            if !is_mail_class(summary.class.as_deref()) {
                continue;
            }
            let flags = summary.properties.int(prop::MESSAGE_FLAGS).unwrap_or(0);
            if flags & MSGFLAG_UNSENT != 0 {
                continue;
            }
            let item = match self.pst.message(&MessageRef::item(summary.id)) {
                Ok(m) => {
                    if m.properties.int(prop::MESSAGE_FLAGS).unwrap_or(0) & MSGFLAG_UNSENT != 0 {
                        continue;
                    }
                    match build_message(&mut self.pst, &m, MAX_MESSAGE_BYTES, 0) {
                        Ok(bytes) => PstItem::Message(bytes),
                        Err(BuildError::TooLarge(size)) => PstItem::Unreadable(format!(
                            "message is {size} bytes, above the import limit"
                        )),
                        Err(BuildError::Failed(why)) => PstItem::Unreadable(why),
                    }
                }
                Err(e) => PstItem::Unreadable(format!("the item could not be read: {e}")),
            };
            if !emit(item) {
                return Ok(());
            }
        }
        Ok(())
    }
}

/// Count importable mail items in a PST file (mail folders, mail classes,
/// excluding unsent drafts). Used for progress reporting before the import.
pub fn count_pst_messages(pst_path: &Path) -> BichonResult<usize> {
    let doc = PstDocument::open(pst_path)?;
    let mut total = 0usize;
    let mut pst = doc.pst;
    for folder in &doc.folders {
        let Ok(list) = pst.items(Nid(folder.nid)) else {
            continue;
        };
        for summary in list.items.iter() {
            if !is_mail_class(summary.class.as_deref()) {
                continue;
            }
            let flags = summary.properties.int(prop::MESSAGE_FLAGS).unwrap_or(0);
            if flags & MSGFLAG_UNSENT != 0 {
                continue;
            }
            // The unsent flag may only be present on the message itself (not in
            // the contents-table summary); pre-read it so the progress total
            // matches what `read_folder` will actually emit.
            let unsent_on_message = match pst.message(&MessageRef::item(summary.id)) {
                Ok(m) => {
                    m.properties.int(prop::MESSAGE_FLAGS).unwrap_or(0) & MSGFLAG_UNSENT != 0
                }
                Err(_) => false,
            };
            if !unsent_on_message {
                total += 1;
            }
        }
    }
    Ok(total)
}

/// Import every mail folder of a PST file into `account_id`, creating a
/// mailbox per folder. Calls `progress_cb(success, duplicates, failed)` every
/// 50 processed items and returns the final counters.
pub fn import_pst<F>(
    pst_path: &Path,
    account_id: u64,
    progress_cb: &F,
) -> BichonResult<(usize, usize, Vec<FailedItemDetail>)>
where
    F: Fn(usize, usize, usize),
{
    let mut doc = PstDocument::open(pst_path)?;
    let mut success_count = 0usize;
    let mut duplicate_count = 0usize;
    let mut failed_details: Vec<FailedItemDetail> = Vec::new();
    let mut index = 0usize;
    let mut batch_size = 0usize;
    let folder_count = doc.folders.len();

    for folder_index in 0..folder_count {
        let folder_name = doc.folders[folder_index].name.clone();
        let mailbox_id = match resolve_mailbox_by_account_id(account_id, &folder_name) {
            Ok(id) => id,
            Err(e) => {
                failed_details.push(FailedItemDetail {
                    index,
                    error_message: format!(
                        "Failed to resolve mailbox for folder '{folder_name}': {e:?}"
                    ),
                });
                index += 1;
                continue;
            }
        };
        let mut items: Vec<PstItem> = Vec::new();
        // Collect one folder at a time so the folder loop and the async
        // envelope extraction do not hold a mutable borrow of `doc`.
        doc.read_folder(folder_index, &mut |item| {
            items.push(item);
            true
        })?;

        for item in items {
            match item {
                PstItem::Message(eml) => {
                    match futures::executor::block_on(extract_envelope_from_eml(
                        &eml, account_id, mailbox_id,
                    )) {
                        Ok(ExtractOutcome::Imported | ExtractOutcome::Filtered) => {
                            success_count += 1;
                        }
                        Ok(ExtractOutcome::Duplicate) => {
                            duplicate_count += 1;
                        }
                        Err(e) => {
                            failed_details.push(FailedItemDetail {
                                index,
                                error_message: format!("{:?}", e),
                            });
                        }
                    }
                }
                PstItem::Unreadable(why) => {
                    failed_details.push(FailedItemDetail {
                        index,
                        error_message: why,
                    });
                }
            }
            index += 1;
            batch_size += 1;
            if batch_size % 50 == 0 {
                progress_cb(success_count, duplicate_count, failed_details.len());
            }
        }
    }

    Ok((success_count, duplicate_count, failed_details))
}

/// Why a message could not be rebuilt as RFC 5322.
enum BuildError {
    TooLarge(u64),
    Failed(String),
}

/// A text property decoded in the item's own code page.
fn text(p: &Properties, id: u16) -> Option<String> {
    match p.get(id)? {
        PropValue::String(s) => Some(s.clone()),
        PropValue::String8(b) => Some(decode8(p, b)),
        _ => None,
    }
}

fn decode8(p: &Properties, b: &[u8]) -> String {
    let label = p
        .int(prop::INTERNET_CODEPAGE)
        .or_else(|| p.int(prop::MESSAGE_CODEPAGE))
        .and_then(craft_mime::charset::code_page_label)
        .unwrap_or("windows-1252");
    craft_mime::charset::decode(b, label)
}

/// A property that may be stored on its own (larger than the reader keeps
/// with the rest of the item).
fn value(
    pst: &mut Reader,
    m: &Message,
    id: u16,
    max: usize,
) -> Result<Option<PropValue>, BuildError> {
    match m.properties.get(id) {
        Some(PropValue::Large { size }) => {
            if *size > max as u64 {
                return Err(BuildError::TooLarge(*size));
            }
            pst.read_property(&m.id, id, max as u64)
                .map_err(|e| BuildError::Failed(format!("a large property could not be read ({e})")))
        }
        Some(v) => Ok(Some(v.clone())),
        None => Ok(None),
    }
}

fn value_text(
    pst: &mut Reader,
    m: &Message,
    id: u16,
    max: usize,
) -> Result<Option<String>, BuildError> {
    Ok(match value(pst, m, id, max)? {
        Some(PropValue::String(s)) => Some(s),
        Some(PropValue::String8(b)) => Some(decode8(&m.properties, &b)),
        Some(PropValue::Binary(b)) => Some(decode8(&m.properties, &b)),
        _ => None,
    })
}

/// An address as a mailbox: the SMTP address when there is one (an Exchange
/// `EX` address is not one).
fn mailbox(name: Option<String>, address: Option<String>) -> Option<Mailbox> {
    let address = address.filter(|a| a.contains('@') && !a.starts_with('/'))?;
    Some(Mailbox {
        name: name.unwrap_or_default(),
        email: address,
    })
}

/// The header fields that the new body replaces.
fn content_field(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("content-") || n == "mime-version"
}

fn filetime(t: u64) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    const EPOCH_DIFF: i64 = 11_644_473_600;
    let secs = (t / 10_000_000) as i64 - EPOCH_DIFF;
    let utc = chrono::DateTime::from_timestamp(secs, 0)?;
    Some(utc.fixed_offset())
}

/// Write one message (or an attached one at `depth` > 0) as RFC 5322 bytes.
fn build_message(
    pst: &mut Reader,
    m: &Message,
    max: usize,
    depth: usize,
) -> Result<Vec<u8>, BuildError> {
    let p = &m.properties;
    let mut headers: Vec<(String, String)> = Vec::new();
    let transport = value_text(pst, m, prop::TRANSPORT_HEADERS, max)?.filter(|h| h.contains(':'));
    if let Some(t) = &transport {
        let (h, _) =
            craft_mime::split_headers(t.as_bytes(), true, &craft_mime::Limits::default());
        for f in h.0 {
            if !content_field(&f.name) {
                headers.push((f.name, f.value));
            }
        }
    } else {
        let from = mailbox(
            text(p, prop::SENT_REPRESENTING_NAME),
            text(p, prop::SENT_REPRESENTING_SMTP)
                .or_else(|| text(p, prop::SENT_REPRESENTING_EMAIL)),
        )
        .or_else(|| {
            mailbox(
                text(p, prop::SENDER_NAME),
                text(p, prop::SENDER_SMTP).or_else(|| text(p, prop::SENDER_EMAIL)),
            )
        });
        if let Some(from) = from {
            headers.push(("From".into(), craft_mime::format_address_list(&[from])));
        }
        let mut lists: [(&str, Vec<Mailbox>); 3] = [
            ("To", Vec::new()),
            ("Cc", Vec::new()),
            ("Bcc", Vec::new()),
        ];
        for r in &m.recipients {
            let slot = match r.kind() {
                RecipientKind::To => 0,
                RecipientKind::Cc => 1,
                RecipientKind::Bcc => 2,
                _ => continue,
            };
            let name = text(&r.properties, 0x3001);
            if let Some(mb) = mailbox(name, r.address()) {
                lists[slot].1.push(mb);
            }
        }
        for (name, list) in &lists {
            if !list.is_empty() {
                headers.push((name.to_string(), craft_mime::format_address_list(list)));
            }
        }
        if let Some(s) = text(p, prop::SUBJECT) {
            // A subject may start with Outlook's normalisation marker (0x01, n).
            let s = match s.as_bytes() {
                [1, _, ..] => s.chars().skip(2).collect(),
                _ => s,
            };
            headers.push((
                "Subject".into(),
                craft_mime::encode_unstructured("Subject", &s),
            ));
        }
        if let Some(date) = p
            .time(prop::CLIENT_SUBMIT_TIME)
            .or_else(|| p.time(prop::DELIVERY_TIME))
            .and_then(filetime)
        {
            headers.push(("Date".into(), date.to_rfc2822()));
        }
        for (id, name) in [
            (prop::MESSAGE_ID, "Message-ID"),
            (prop::IN_REPLY_TO, "In-Reply-To"),
            (prop::REFERENCES, "References"),
        ] {
            // Ids only: no control characters (a CR or LF would start another field).
            if let Some(v) = text(p, id)
                .map(|v| v.chars().filter(|c| !c.is_control()).collect::<String>())
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
            {
                headers.push((name.into(), v));
            }
        }
    }

    // The body: HTML (stored, or kept in the rich text), then plain text.
    let mut html = match value(pst, m, prop::BODY_HTML, max)? {
        Some(PropValue::Binary(b)) => Some(decode8(p, &b)),
        Some(PropValue::String(s)) => Some(s),
        Some(PropValue::String8(b)) => Some(decode8(p, &b)),
        _ => None,
    };
    let plain = value_text(pst, m, prop::BODY, max)?;
    if html.is_none() {
        if let Some(PropValue::Binary(rtf)) = value(pst, m, prop::RTF_COMPRESSED, max)? {
            if let Ok(raw) = craft_rtf::outlook::decompress_rtf(&rtf, max) {
                if let Ok(Some((h, _))) = craft_rtf::outlook::rtf_html(&raw, max) {
                    html = Some(h);
                }
            }
        }
    }
    let mut boundaries = Boundaries::new("=_bichon_");
    let text_part = Entity::text("plain", plain.as_deref().unwrap_or(""));
    let body = match html {
        Some(h) if plain.is_some() => Entity::multipart(
            "alternative",
            &[],
            &[text_part, Entity::text("html", &h)],
            &mut boundaries,
        ),
        Some(h) => Entity::text("html", &h),
        None => text_part,
    };

    // Attachments.
    let mut parts = Vec::new();
    let mut total = body.content.len();
    for a in &m.attachments {
        if a.properties.bool(prop::ATTACHMENT_HIDDEN) == Some(true) && a.content_id.is_none() {
            continue;
        }
        let name = a.file_name.clone().unwrap_or_default();
        let entity = match &a.content {
            AttachmentContent::Data { size } | AttachmentContent::Object { size } => {
                if (*size as usize).saturating_add(total) > max {
                    return Err(BuildError::TooLarge(*size + total as u64));
                }
                let data = pst.attachment_bytes(&a.id).map_err(|e| {
                    BuildError::Failed(format!("an attachment could not be read ({e})"))
                })?;
                let mime = match &a.content {
                    AttachmentContent::Object { .. } => "application/octet-stream".to_string(),
                    _ => a
                        .mime_type
                        .clone()
                        .filter(|t| t.contains('/'))
                        .unwrap_or_else(|| {
                            mime_guess::from_path(&name)
                                .first_or_octet_stream()
                                .to_string()
                        }),
                };
                let cid = a.content_id.clone().unwrap_or_default();
                let cid = cid.trim().trim_start_matches('<').trim_end_matches('>');
                Entity::file(&MimeFile {
                    media_type: &mime,
                    name: &name,
                    inline: !cid.is_empty(),
                    content_id: cid,
                    data: &data,
                })
            }
            AttachmentContent::Message(child) => {
                if depth >= MAX_ATTACHED_MESSAGE_DEPTH {
                    continue;
                }
                let inner = pst.message(child).map_err(|e| {
                    BuildError::Failed(format!("an attached message could not be read ({e})"))
                })?;
                let bytes = build_message(pst, &inner, max.saturating_sub(total), depth + 1)?;
                let name = if name.is_empty() {
                    text(&inner.properties, prop::SUBJECT)
                        .map(|s| format!("{s}.eml"))
                        .unwrap_or_default()
                } else {
                    name
                };
                Entity::file(&MimeFile {
                    media_type: "message/rfc822",
                    name: &name,
                    inline: false,
                    content_id: "",
                    data: &bytes,
                })
            }
            AttachmentContent::None | AttachmentContent::MessageTooDeep => continue,
        };
        total = total.saturating_add(entity.content.len());
        if total > max {
            return Err(BuildError::TooLarge(total as u64));
        }
        parts.push(entity);
    }
    let body = if parts.is_empty() {
        body
    } else {
        let mut all = vec![body];
        all.extend(parts);
        Entity::multipart("mixed", &[], &all, &mut boundaries)
    };
    let refs: Vec<(&str, &str)> = headers
        .iter()
        .map(|(n, v)| (n.as_str(), v.as_str()))
        .collect();
    Ok(craft_mime::write_message(&refs, &body))
}

/// Base64 (URL-safe) encoding of a rebuilt message, for callers (CLI) that
/// send EML batches to the HTTP API.
pub fn encode_eml_base64(eml: &[u8]) -> String {
    crate::base64_encode_url_safe!(eml)
}
